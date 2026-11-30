//! Immutable versioned requests/run history, with execution supervised separately.
use super::{Result, Service, err, now};
use gendesign_contracts::{
    Artifact, MAX_ANALYSIS_ARTIFACT,
    analysis_contract::{
        AnalysisPurpose, AnalysisRequest, AnalysisRun, RunState, parse_artifact, parse_request,
    },
    canonical, digest, id,
};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::{Value, json};

const MAX_RUNS_PER_PROJECT: u64 = 128;
const MAX_RECORDS: u64 = 512;

#[cfg(test)]
#[path = "analysis_runs_tests.rs"]
pub(super) mod tests;

pub(super) fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS analysis_requests(project TEXT NOT NULL,request_id TEXT NOT NULL,request_digest TEXT NOT NULL,run_id TEXT NOT NULL,PRIMARY KEY(project,request_id),UNIQUE(project,run_id));
    CREATE TABLE IF NOT EXISTS analysis_run_heads(project TEXT NOT NULL,run_id TEXT NOT NULL,sequence INTEGER NOT NULL CHECK(sequence>0),record_digest TEXT NOT NULL,PRIMARY KEY(project,run_id),FOREIGN KEY(project,run_id) REFERENCES analysis_requests(project,run_id));
    CREATE TABLE IF NOT EXISTS analysis_run_records(project TEXT NOT NULL,run_id TEXT NOT NULL,sequence INTEGER NOT NULL CHECK(sequence>0 AND sequence<=512),record_digest TEXT NOT NULL,PRIMARY KEY(project,run_id,sequence),FOREIGN KEY(project,run_id) REFERENCES analysis_requests(project,run_id));
    CREATE TABLE IF NOT EXISTS analysis_queue(sequence INTEGER PRIMARY KEY AUTOINCREMENT,project TEXT NOT NULL,run_id TEXT NOT NULL,generation INTEGER NOT NULL,UNIQUE(project,run_id),FOREIGN KEY(project,run_id) REFERENCES analysis_requests(project,run_id));
    CREATE TRIGGER IF NOT EXISTS immutable_analysis_request_update BEFORE UPDATE ON analysis_requests BEGIN SELECT RAISE(ABORT,'immutable analysis request'); END;
    CREATE TRIGGER IF NOT EXISTS immutable_analysis_request_delete BEFORE DELETE ON analysis_requests BEGIN SELECT RAISE(ABORT,'immutable analysis request'); END;
    CREATE TRIGGER IF NOT EXISTS immutable_analysis_record_update BEFORE UPDATE ON analysis_run_records BEGIN SELECT RAISE(ABORT,'immutable analysis record'); END;
    CREATE TRIGGER IF NOT EXISTS immutable_analysis_record_delete BEFORE DELETE ON analysis_run_records BEGIN SELECT RAISE(ABORT,'immutable analysis record'); END;").map_err(err)
}

pub(super) struct Loaded {
    pub(super) request: AnalysisRequest,
    pub(super) request_artifact: Artifact,
    pub(super) run: AnalysisRun,
    pub(super) sequence: u64,
    pub(super) record_digest: String,
    pub(super) history: Vec<Artifact>,
}

impl Service {
    pub(super) fn analysis_owned_bytes(
        &self,
        db: &Connection,
        project: &str,
        descriptor: &Artifact,
    ) -> Result<Vec<u8>> {
        let owned: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM refs WHERE project=?1 AND digest=?2)",
                params![project, descriptor.digest],
                |r| r.get(0),
            )
            .map_err(err)?;
        if !owned {
            return Err("ANALYSIS_ARTIFACT_NOT_REFERENCED".into());
        }
        let bytes = self
            .store
            .read_limited(&descriptor.digest, MAX_ANALYSIS_ARTIFACT)?;
        if bytes.len() as u64 != descriptor.bytes {
            return Err("ANALYSIS_ARTIFACT_SIZE_MISMATCH".into());
        }
        Ok(bytes)
    }

    pub(super) fn analysis_load(
        &self,
        db: &Connection,
        project: &str,
        run_id: &str,
    ) -> Result<Loaded> {
        let row:Option<(String,String,u64,String)>=db.query_row("SELECT r.request_id,r.request_digest,h.sequence,h.record_digest FROM analysis_requests r JOIN analysis_run_heads h ON h.project=r.project AND h.run_id=r.run_id WHERE r.project=?1 AND r.run_id=?2",params![project,run_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional().map_err(err)?;
        let (request_id, request_digest, sequence, record_digest) =
            row.ok_or("ANALYSIS_RUN_NOT_FOUND")?;
        if sequence == 0 || sequence > MAX_RECORDS {
            return Err("ANALYSIS_HISTORY_INVALID".into());
        }
        let bytes = self.store.read(&request_digest)?;
        let request = parse_request(&bytes)?;
        if canonical(&request)? != bytes
            || request.project_id != project
            || request.request_id != request_id
            || request.purpose != AnalysisPurpose::NumericalVerification
        {
            return Err("ANALYSIS_REGISTERED_REQUEST_INVALID".into());
        }
        let request_artifact = Artifact {
            digest: request_digest.clone(),
            bytes: bytes.len() as u64,
            role: "analysis_request".into(),
            media_type: "application/json".into(),
        };
        self.analysis_owned_bytes(db, project, &request_artifact)?;
        // Registration validated semantics; exact immutable bytes can be checked
        // on polling without repeating the expensive numerical mesh screen.
        for artifact in [&request.input, &request.material_profile] {
            self.analysis_owned_bytes(db, project, artifact)?;
        }
        let revision = self.revision(project, &request.revision_id)?;
        self.check_inputs(&revision)?;
        request.bind_revision(&revision)?;
        let rows = {
            let mut q=db.prepare("SELECT sequence,record_digest FROM analysis_run_records WHERE project=?1 AND run_id=?2 ORDER BY sequence LIMIT 513").map_err(err)?;
            q.query_map(params![project, run_id], |r| {
                Ok((r.get::<_, u64>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(err)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(err)?
        };
        if rows.len() as u64 != sequence {
            return Err("ANALYSIS_HISTORY_INVALID".into());
        }
        let mut history = Vec::new();
        let mut previous: Option<AnalysisRun> = None;
        for (index, (seq, hash)) in rows.into_iter().enumerate() {
            if seq != index as u64 + 1 {
                return Err("ANALYSIS_HISTORY_INVALID".into());
            }
            let bytes = self.store.read(&hash)?;
            let artifact = Artifact {
                digest: hash,
                bytes: bytes.len() as u64,
                role: "analysis_run_record".into(),
                media_type: "application/json".into(),
            };
            self.analysis_owned_bytes(db, project, &artifact)?;
            let run: AnalysisRun = parse_artifact(&artifact, &bytes, "analysis_run_record")?;
            run.validate()?;
            if canonical(&run)? != bytes
                || run.project_id != project
                || run.run_id != run_id
                || run.study_id != request.study_id
                || run.request_sha256 != request_digest
            {
                return Err("ANALYSIS_RUN_BINDING_INVALID".into());
            }
            match &run.state {
                RunState::Running { execution } => {
                    self.analysis_check_execution(db, &request, &run, execution)?;
                }
                RunState::Completed { .. } => {
                    self.analysis_check_completed(db, &request, &run)?;
                }
                _ => {}
            }
            if let Some(prior) = previous {
                prior.validate_successor(&run)?;
            } else if run.generation != 1 || !matches!(run.state, RunState::Queued) {
                return Err("ANALYSIS_INITIAL_RECORD_INVALID".into());
            }
            previous = Some(run);
            history.push(artifact);
        }
        let run = previous.ok_or("ANALYSIS_HISTORY_INVALID")?;
        if history.last().is_none_or(|a| a.digest != record_digest) {
            return Err("ANALYSIS_HEAD_MISMATCH".into());
        }
        Ok(Loaded {
            request,
            request_artifact,
            run,
            sequence,
            record_digest,
            history,
        })
    }

    fn analysis_response(&self, loaded: Loaded) -> Value {
        json!({"schema_version":1,"request":loaded.request_artifact,"purpose":loaded.request.purpose,"solver":loaded.request.solver,"run":loaded.run,"run_record":loaded.history.last(),"history":loaded.history,"analysis_admitted":false,"execution_available":self.analysis_execution.load(std::sync::atomic::Ordering::Acquire),"qualification":"not_evaluated","lifecycle_scope":if self.analysis_execution.load(std::sync::atomic::Ordering::Acquire) {"versioned_numerical_verification"} else {"versioned_registration_no_execution"}})
    }

    pub(super) fn analysis_append(
        &self,
        tx: &Transaction<'_>,
        prior: &Loaded,
        next: &AnalysisRun,
    ) -> Result<()> {
        let current:Option<(u64,String)>=tx.query_row("SELECT sequence,record_digest FROM analysis_run_heads WHERE project=?1 AND run_id=?2",params![prior.run.project_id,prior.run.run_id],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(err)?;
        if current != Some((prior.sequence, prior.record_digest.clone())) {
            return Err("ANALYSIS_RUN_FENCE_INVALID".into());
        }
        prior.run.validate_successor(next)?;
        if canonical(&prior.run)? == canonical(next)? {
            return Ok(());
        }
        if matches!(next.state, RunState::Completed { .. }) {
            self.analysis_check_completed(tx, &prior.request, next)?;
        }
        let sequence = prior
            .sequence
            .checked_add(1)
            .ok_or("ANALYSIS_HISTORY_LIMIT")?;
        // Reserve enough space to terminate a running attempt and recover it.
        if sequence > MAX_RECORDS
            || (matches!(next.state, RunState::Running { .. }) && sequence >= MAX_RECORDS)
            || (matches!(next.state, RunState::Queued) && sequence >= MAX_RECORDS - 1)
        {
            return Err("ANALYSIS_HISTORY_LIMIT".into());
        }
        if let RunState::Running { execution } = &next.state {
            self.analysis_check_execution(tx, &prior.request, next, execution)?;
        }
        let artifact =
            self.store
                .put("analysis_run_record", "application/json", &canonical(next)?)?;
        tx.execute("INSERT INTO analysis_run_records(project,run_id,sequence,record_digest) VALUES(?1,?2,?3,?4)",params![next.project_id,next.run_id,sequence,artifact.digest]).map_err(err)?;
        let changed=tx.execute("UPDATE analysis_run_heads SET sequence=?1,record_digest=?2 WHERE project=?3 AND run_id=?4 AND sequence=?5 AND record_digest=?6",params![sequence,artifact.digest,next.project_id,next.run_id,prior.sequence,prior.record_digest]).map_err(err)?;
        if changed != 1 {
            return Err("ANALYSIS_RUN_FENCE_INVALID".into());
        }
        if matches!(next.state, RunState::Queued) {
            tx.execute("INSERT INTO analysis_queue(project,run_id,generation) VALUES(?1,?2,?3) ON CONFLICT(project,run_id) DO UPDATE SET generation=excluded.generation",params![next.project_id,next.run_id,next.generation]).map_err(err)?;
        } else {
            tx.execute(
                "DELETE FROM analysis_queue WHERE project=?1 AND run_id=?2",
                params![next.project_id, next.run_id],
            )
            .map_err(err)?;
        }
        tx.execute(
            "INSERT OR IGNORE INTO refs(project,digest) VALUES(?1,?2)",
            params![next.project_id, artifact.digest],
        )
        .map_err(err)?;
        Ok(())
    }

    pub(crate) fn analysis_register(
        &self,
        project: &str,
        request: AnalysisRequest,
        input: &[u8],
        profile: &[u8],
    ) -> Result<Value> {
        if request.project_id != project {
            return Err("ANALYSIS_PROJECT_MISMATCH".into());
        }
        request.validate()?;
        if request.purpose != AnalysisPurpose::NumericalVerification {
            return Err("ANALYSIS_ENGINEERING_ADMISSION_UNAVAILABLE".into());
        }
        let revision = self.revision(project, &request.revision_id)?;
        self.check_inputs(&revision)?;
        gendesign_analysis::request_binding::inspect(&request, &revision, input, profile)?;
        let native = if gendesign_analysis::request_binding::needs_native_evidence(&request) {
            gendesign_analysis::request_binding::native_evidence(
                &request,
                &revision,
                input,
                &self.store.read(&revision.source.digest)?,
                &self.store.read(&revision.face_map.digest)?,
            )?
        } else {
            None
        };
        let request_bytes = canonical(&request)?;
        let request_digest = digest(&request_bytes);
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let existing:Option<(String,String)>=tx.query_row("SELECT request_digest,run_id FROM analysis_requests WHERE project=?1 AND request_id=?2",params![project,request.request_id],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(err)?;
        if let Some((hash, run_id)) = existing {
            if hash != request_digest {
                return Err("ANALYSIS_REQUEST_ID_CONFLICT".into());
            }
            let loaded = self.analysis_load(&tx, project, &run_id)?;
            tx.commit().map_err(err)?;
            let mut value = self.analysis_response(loaded);
            value["deduplicated"] = json!(true);
            return Ok(value);
        }
        let count: u64 = tx
            .query_row(
                "SELECT COUNT(*) FROM analysis_requests WHERE project=?1",
                params![project],
                |r| r.get(0),
            )
            .map_err(err)?;
        if count >= MAX_RUNS_PER_PROJECT {
            return Err("ANALYSIS_REGISTRATION_LIMIT".into());
        }
        let run = AnalysisRun {
            schema_version: 1,
            run_id: id(),
            project_id: project.into(),
            study_id: request.study_id.clone(),
            request_sha256: request_digest.clone(),
            generation: 1,
            recorded_at_ms: now(),
            state: RunState::Queued,
        };
        run.validate()?;
        let mut artifacts = vec![
            self.store
                .put("analysis_request", "application/json", &request_bytes)?,
            self.store.put_limited(
                "analysis_input",
                "application/json",
                input,
                MAX_ANALYSIS_ARTIFACT,
            )?,
            self.store.put_limited(
                "analysis_material_profile",
                "application/json",
                profile,
                MAX_ANALYSIS_ARTIFACT,
            )?,
        ];
        if let Some(native) = native {
            artifacts.push(self.store.put_limited(
                "analysis_geometry_evidence",
                "application/json",
                &native.geometry_bytes,
                MAX_ANALYSIS_ARTIFACT,
            )?);
            artifacts.push(self.store.put_limited(
                "analysis_boundary_evidence",
                "application/json",
                &native.boundary_bytes,
                MAX_ANALYSIS_ARTIFACT,
            )?);
        }
        let record =
            self.store
                .put("analysis_run_record", "application/json", &canonical(&run)?)?;
        artifacts.push(record.clone());
        tx.execute("INSERT INTO analysis_requests(project,request_id,request_digest,run_id) VALUES(?1,?2,?3,?4)",params![project,request.request_id,request_digest,run.run_id]).map_err(err)?;
        tx.execute("INSERT INTO analysis_run_records(project,run_id,sequence,record_digest) VALUES(?1,?2,1,?3)",params![project,run.run_id,record.digest]).map_err(err)?;
        tx.execute("INSERT INTO analysis_run_heads(project,run_id,sequence,record_digest) VALUES(?1,?2,1,?3)",params![project,run.run_id,record.digest]).map_err(err)?;
        for artifact in artifacts {
            tx.execute(
                "INSERT OR IGNORE INTO refs(project,digest) VALUES(?1,?2)",
                params![project, artifact.digest],
            )
            .map_err(err)?;
        }
        tx.execute(
            "INSERT INTO analysis_queue(project,run_id,generation) VALUES(?1,?2,?3)",
            params![project, run.run_id, run.generation],
        )
        .map_err(err)?;
        let loaded = self.analysis_load(&tx, project, &run.run_id)?;
        tx.commit().map_err(err)?;
        let mut value = self.analysis_response(loaded);
        value["deduplicated"] = json!(false);
        Ok(value)
    }

    pub(crate) fn analysis_export_descriptor(&self, project: &str, run_id: &str) -> Result<Value> {
        let mut db = self.db()?;
        let tx = db.transaction().map_err(err)?;
        let loaded = self.analysis_load(&tx, project, run_id)?;
        if !matches!(loaded.run.state, RunState::Completed { .. }) {
            return Err("ANALYSIS_RUN_NOT_COMPLETED".into());
        }
        let revision = self.revision(project, &loaded.request.revision_id)?;
        let bundle = gendesign_contracts::analysis_bundle::AnalysisBundle {
            schema_version: 1,
            kind: gendesign_contracts::analysis_bundle::BundleKind::NumericalVerificationBundle,
            project_id: project.into(),
            run_id: run_id.into(),
            request: loaded.request_artifact,
            revision,
            history: loaded.history,
            blobs: std::collections::BTreeMap::new(),
        };
        let bundle = gendesign_artifacts::analysis_bundle::describe(bundle, |hash| {
            let owned: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM refs WHERE project=?1 AND digest=?2)",
                    params![project, hash],
                    |row| row.get(0),
                )
                .map_err(err)?;
            if !owned {
                return Err("ANALYSIS_ARTIFACT_NOT_REFERENCED".into());
            }
            self.store.read_limited(hash, MAX_ANALYSIS_ARTIFACT)
        })?;
        tx.commit().map_err(err)?;
        serde_json::to_value(bundle).map_err(err)
    }

    pub(crate) fn analysis_status(&self, project: &str, run_id: &str) -> Result<Value> {
        let mut db = self.db()?;
        let tx = db.transaction().map_err(err)?;
        let loaded = self.analysis_load(&tx, project, run_id)?;
        tx.commit().map_err(err)?;
        Ok(self.analysis_response(loaded))
    }

    pub(crate) fn analysis_cancel(
        &self,
        project: &str,
        run_id: &str,
        generation: u64,
    ) -> Result<Value> {
        self.analysis_control(project, run_id, generation, false)
    }
    pub(crate) fn analysis_retry(
        &self,
        project: &str,
        run_id: &str,
        generation: u64,
    ) -> Result<Value> {
        self.analysis_control(project, run_id, generation, true)
    }
    fn analysis_control(
        &self,
        project: &str,
        run_id: &str,
        generation: u64,
        retry: bool,
    ) -> Result<Value> {
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let prior = self.analysis_load(&tx, project, run_id)?;
        if prior.run.generation != generation {
            return Err("ANALYSIS_EXPECTED_GENERATION_MISMATCH".into());
        }
        let mut next = prior.run.clone();
        if retry {
            next.generation = generation
                .checked_add(1)
                .filter(|v| *v <= i64::MAX as u64)
                .ok_or("ANALYSIS_GENERATION_LIMIT")?;
            next.state = RunState::Queued;
        } else if !matches!(next.state, RunState::Cancelled { .. }) {
            next.state = RunState::Cancelled {
                reason: "cancelled_by_request".into(),
            };
        }
        if canonical(&next)? != canonical(&prior.run)? {
            next.recorded_at_ms = now().max(prior.run.recorded_at_ms);
        }
        self.analysis_append(&tx, &prior, &next)?;
        let loaded = self.analysis_load(&tx, project, run_id)?;
        tx.commit().map_err(err)?;
        Ok(self.analysis_response(loaded))
    }

    pub(super) fn recover_analysis_runs(&self) -> Result<()> {
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let runs = {
            let mut q = tx
                .prepare("SELECT project,run_id FROM analysis_run_heads ORDER BY project,run_id")
                .map_err(err)?;
            q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
                .map_err(err)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(err)?
        };
        for (project, run_id) in runs {
            let prior = self.analysis_load(&tx, &project, &run_id)?;
            if matches!(prior.run.state, RunState::Queued) {
                tx.execute("INSERT INTO analysis_queue(project,run_id,generation) VALUES(?1,?2,?3) ON CONFLICT(project,run_id) DO UPDATE SET generation=excluded.generation",params![project,run_id,prior.run.generation]).map_err(err)?;
            } else {
                tx.execute(
                    "DELETE FROM analysis_queue WHERE project=?1 AND run_id=?2",
                    params![project, run_id],
                )
                .map_err(err)?;
            }
            if matches!(prior.run.state, RunState::Running { .. }) {
                let mut next = prior.run.clone();
                next.recorded_at_ms = now().max(next.recorded_at_ms);
                next.state = RunState::Failed {
                    code: "SERVICE_RESTART".into(),
                    detail: "running attempt interrupted before a verified completion record"
                        .into(),
                };
                self.analysis_append(&tx, &prior, &next)?;
            }
        }
        tx.commit().map_err(err)
    }
}
