//! Local durable Stage 1 service. The database is never handed to a worker.
#![forbid(unsafe_code)]
use gendesign_artifacts::Store;
use gendesign_contracts::*;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub type Result<T> = std::result::Result<T, String>;
type ClaimedJob = (String, String, u64, u64, Revision);
mod analysis_execution;
mod analysis_preflight;
mod analysis_runs;
mod analysis_supervisor;
mod calibration_records;
mod capture_validation;
mod generation_jobs;
mod research_boundary_replay;
mod research_input_builder;
mod research_jobs;
mod research_planar_transfer;
mod resource_observation;
mod worker_image;
pub use analysis_supervisor::AnalysisScheduler;
pub use gendesign_contracts::analysis_execution::AnalysisLimits;
pub use research_boundary_replay::{inspect_cuboid_boundary_chain, replay_research_boundaries};
pub use research_input_builder::ResearchPreparedCase;
pub use research_jobs::ResearchScheduler;
pub use research_planar_transfer::{
    ResearchCuboidMeshResult, ResearchLoadTransferPolicy, ResearchPlanarRequest,
    ResearchPlanarResult, ResearchPlanarSupportRequest, ResearchPlanarSupportResult,
    ResearchRectilinearFaceResult, ResearchSupportCoveragePolicy,
};
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn check_sqlite_version(version: &str) -> Result<()> {
    let parts: Vec<&str> = version.split('.').collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(format!("SQLITE_VERSION_UNSUPPORTED: {version}"));
    }
    let numbers = parts
        .iter()
        .map(|part| part.parse::<u32>())
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| format!("SQLITE_VERSION_UNSUPPORTED: {version}"))?;
    if numbers.as_slice() < [3, 51, 3].as_slice() {
        return Err(format!("SQLITE_VERSION_UNSUPPORTED: {version}"));
    }
    Ok(())
}
fn require_wal_mode(db: &Connection, configure: bool) -> Result<()> {
    let pragma = if configure {
        "PRAGMA journal_mode=WAL"
    } else {
        "PRAGMA journal_mode"
    };
    let mode: String = db.query_row(pragma, [], |r| r.get(0)).map_err(err)?;
    if !mode.eq_ignore_ascii_case("wal") {
        return Err(format!("SQLITE_WAL_UNAVAILABLE: {mode}"));
    }
    Ok(())
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

#[derive(Clone)]
pub struct Service {
    pub root: PathBuf,
    pub store: Store,
    analysis_execution: Arc<std::sync::atomic::AtomicBool>,
}
impl Service {
    pub fn open(root: &Path) -> Result<Self> {
        Self::open_with_version(root, rusqlite::version())
    }
    fn open_with_version(root: &Path, version: &str) -> Result<Self> {
        // Check the linked runtime before creating or modifying any state directory.
        check_sqlite_version(version)?;
        fs::create_dir_all(root).map_err(err)?;
        fs::set_permissions(root, fs::Permissions::from_mode(0o700)).map_err(err)?;
        let service = Self {
            root: fs::canonicalize(root).map_err(err)?,
            store: Store::open(&root.join("blobs"))?,
            analysis_execution: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        let db = service.open_db_connection()?;
        require_wal_mode(&db, true)?;
        db.execute_batch("PRAGMA synchronous=FULL;
          CREATE TABLE IF NOT EXISTS revisions(id TEXT PRIMARY KEY,project TEXT NOT NULL,study TEXT NOT NULL,data TEXT NOT NULL,digest TEXT NOT NULL,created INTEGER NOT NULL);
          CREATE TABLE IF NOT EXISTS refs(project TEXT NOT NULL,digest TEXT NOT NULL,PRIMARY KEY(project,digest));
          CREATE TABLE IF NOT EXISTS jobs(id TEXT PRIMARY KEY,project TEXT NOT NULL,study TEXT NOT NULL,revision TEXT NOT NULL,key TEXT NOT NULL,input TEXT NOT NULL,state TEXT NOT NULL,generation INTEGER NOT NULL DEFAULT 0,delay_ms INTEGER NOT NULL,error TEXT,created INTEGER NOT NULL,UNIQUE(project,key));
          CREATE TABLE IF NOT EXISTS candidates(id TEXT PRIMARY KEY,project TEXT NOT NULL,job TEXT NOT NULL UNIQUE,data TEXT NOT NULL);
          CREATE TABLE IF NOT EXISTS events(seq INTEGER PRIMARY KEY AUTOINCREMENT,project TEXT NOT NULL,job TEXT NOT NULL,data TEXT NOT NULL);
          CREATE TABLE IF NOT EXISTS research_jobs(id TEXT PRIMARY KEY,project TEXT NOT NULL,revision TEXT NOT NULL,input_digest TEXT NOT NULL,attempt_digest TEXT,state TEXT NOT NULL,generation INTEGER NOT NULL DEFAULT 0,result TEXT,created INTEGER NOT NULL);
          CREATE TABLE IF NOT EXISTS research_submission_keys(project TEXT NOT NULL,key TEXT NOT NULL,job TEXT NOT NULL,revision TEXT NOT NULL,input_digest TEXT NOT NULL,PRIMARY KEY(project,key));
          CREATE TABLE IF NOT EXISTS research_queue_backoff(project TEXT NOT NULL,job TEXT NOT NULL,generation INTEGER NOT NULL,failures INTEGER NOT NULL,not_before_ms INTEGER NOT NULL,PRIMARY KEY(project,job));
          CREATE TABLE IF NOT EXISTS research_queue_failures(project TEXT NOT NULL,job TEXT NOT NULL,generation INTEGER NOT NULL,kind TEXT NOT NULL,PRIMARY KEY(project,job,generation));
          CREATE TABLE IF NOT EXISTS research_multi_queue(seq INTEGER PRIMARY KEY AUTOINCREMENT,project TEXT NOT NULL,job TEXT NOT NULL UNIQUE);
          CREATE TABLE IF NOT EXISTS research_attempt_metadata(project TEXT NOT NULL,job TEXT NOT NULL,generation INTEGER NOT NULL,timeout_ns INTEGER,failure_kind TEXT,PRIMARY KEY(project,job,generation));
          CREATE TABLE IF NOT EXISTS research_attempt_resource_request(project TEXT NOT NULL,job TEXT NOT NULL,generation INTEGER NOT NULL,status TEXT NOT NULL,virtual_bytes INTEGER,PRIMARY KEY(project,job,generation));
          CREATE TABLE IF NOT EXISTS research_attempt_extra_limit_request(project TEXT NOT NULL,job TEXT NOT NULL,generation INTEGER NOT NULL,cpu_status TEXT NOT NULL,cpu_seconds INTEGER,file_status TEXT NOT NULL,file_bytes INTEGER,launcher_configured INTEGER NOT NULL,PRIMARY KEY(project,job,generation));
          CREATE TABLE IF NOT EXISTS research_attempt_limit_observation(project TEXT NOT NULL,job TEXT NOT NULL,generation INTEGER NOT NULL,data TEXT NOT NULL,PRIMARY KEY(project,job,generation));
          CREATE TABLE IF NOT EXISTS research_attempt_worker_observation(project TEXT NOT NULL,job TEXT NOT NULL,generation INTEGER NOT NULL,data TEXT NOT NULL,PRIMARY KEY(project,job,generation));
          CREATE TABLE IF NOT EXISTS calibration_datasets(id TEXT PRIMARY KEY,project TEXT NOT NULL,revision TEXT NOT NULL,data TEXT NOT NULL,digest TEXT NOT NULL,created INTEGER NOT NULL);
          CREATE TABLE IF NOT EXISTS surface_pair_records(project TEXT NOT NULL,revision TEXT NOT NULL,digest TEXT NOT NULL,created INTEGER NOT NULL,PRIMARY KEY(project,revision,digest));
          CREATE TRIGGER IF NOT EXISTS immutable_calibration_dataset BEFORE UPDATE ON calibration_datasets BEGIN SELECT RAISE(ABORT,'immutable calibration dataset'); END;
          CREATE TRIGGER IF NOT EXISTS immutable_surface_pair_record BEFORE UPDATE ON surface_pair_records BEGIN SELECT RAISE(ABORT,'immutable surface pair record'); END;
          CREATE TRIGGER IF NOT EXISTS immutable_revision BEFORE UPDATE ON revisions BEGIN SELECT RAISE(ABORT,'immutable revision'); END;
          CREATE TRIGGER IF NOT EXISTS immutable_candidate BEFORE UPDATE ON candidates BEGIN SELECT RAISE(ABORT,'immutable candidate'); END;") .map_err(err)?;
        analysis_runs::initialize(&db)?;
        generation_jobs::initialize(&db)?;
        Ok(service)
    }
    fn db(&self) -> Result<Connection> {
        let c = self.open_db_connection()?;
        require_wal_mode(&c, false)?;
        Ok(c)
    }
    fn open_db_connection(&self) -> Result<Connection> {
        let c = Connection::open(self.root.join("catalog.sqlite")).map_err(err)?;
        c.busy_timeout(Duration::from_secs(5)).map_err(err)?;
        c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")
            .map_err(err)?;
        Ok(c)
    }
    fn event(db: &Connection, project: &str, job: &str, value: Value) -> Result<()> {
        db.execute(
            "INSERT INTO events(project,job,data) VALUES(?1,?2,?3)",
            params![project, job, value.to_string()],
        )
        .map_err(err)?;
        Ok(())
    }
    fn revision(&self, project: &str, revision: &str) -> Result<Revision> {
        let text: String = self
            .db()?
            .query_row(
                "SELECT data FROM revisions WHERE project=?1 AND id=?2",
                params![project, revision],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?
            .ok_or("REVISION_NOT_FOUND")?;
        serde_json::from_str(&text).map_err(err)
    }
    fn candidate(&self, project: &str, candidate: &str) -> Result<Candidate> {
        let text: String = self
            .db()?
            .query_row(
                "SELECT data FROM candidates WHERE project=?1 AND id=?2",
                params![project, candidate],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?
            .ok_or("CANDIDATE_NOT_FOUND")?;
        serde_json::from_str(&text).map_err(err)
    }
    fn job(&self, project: &str, job: &str) -> Result<Value> {
        self.db()?.query_row("SELECT id,revision,state,generation,delay_ms,error FROM jobs WHERE project=?1 AND id=?2",params![project,job],|r| Ok(json!({"job_id":r.get::<_,String>(0)?,"revision_id":r.get::<_,String>(1)?,"state":r.get::<_,String>(2)?,"generation":r.get::<_,u64>(3)?,"delay_ms":r.get::<_,u64>(4)?,"error":r.get::<_,Option<String>>(5)?}))).optional().map_err(err)?.ok_or("JOB_NOT_FOUND".into())
    }
    fn check_inputs(&self, r: &Revision) -> Result<()> {
        r.study.validate()?;
        for a in [&r.source, &r.surface, &r.face_map] {
            if self.store.read(&a.digest)?.len() as u64 != a.bytes {
                return Err("ARTIFACT_SIZE_MISMATCH".into());
            }
        }
        Ok(())
    }
    /// In-process exact-byte read of one project-referenced artifact, with the same
    /// ownership check as `Request::Artifact` but without its JSON byte-array encoding,
    /// under the analysis artifact cap. Callers must still verify digest and size.
    pub fn analysis_artifact_bytes(&self, project_id: &str, digest: &str) -> Result<Vec<u8>> {
        let exists: bool = self
            .db()?
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM refs WHERE project=?1 AND digest=?2)",
                params![project_id, digest],
                |r| r.get(0),
            )
            .map_err(err)?;
        if !exists {
            return Err("ARTIFACT_NOT_FOUND".into());
        }
        self.store.read_limited(digest, MAX_ANALYSIS_ARTIFACT)
    }
    pub fn handle(&self, req: Request) -> Result<Value> {
        match req {
            Request::Capabilities {} => Ok(
                json!({"protocol_version":VERSION,"service_version":env!("CARGO_PKG_VERSION"),"backend":"stage1-mock-v1","physics":[],"generation_available":true,"generation_backend":gendesign_contracts::generation::GENERATION_BACKEND,"analysis_check_inputs":"read_only_binding_not_admission","analysis_runs":if self.analysis_execution.load(Ordering::Acquire) {"versioned_numerical_verification"} else {"versioned_registration_no_execution"},"calibration_intake":"record_only_unverified","calibration_preflight":"unverified_claim_screen_only","research_rectilinear_faces":"cuboid_only_unqualified","research_cuboid_mesh":"unqualified_captured_tessellation_only","research_cuboid_mesh_fractions":"unqualified_captured_tessellation_only","research_voxel_mesh":"approximate_unqualified_opt_in","research_voxel_mesh_indexed":"heuristic_unqualified_explicit_ack","research_captured_objects":"captured_bindings_unqualified","research_surface_pairs":cfg!(feature="exact-jacobian"),"research_screen_job_mesh":cfg!(feature="exact-jacobian"),"research_surface_pair_history":true,"research_support_node_footprint":"planar_diagnostic_unqualified","research_prepare_multi":"explicit_boundary_research_only","research_multi":"unqualified_queue_requires_opt_in_scheduler","durable_jobs":true,"max_artifact_bytes":MAX_ARTIFACT,"sqlite_version":rusqlite::version()}),
            ),
            Request::Capture { capture } => self.capture(*capture),
            Request::Revisions {
                project_id,
                study_id,
            } => {
                let db = self.db()?;
                let mut q=db.prepare("SELECT data FROM revisions WHERE project=?1 AND study=?2 ORDER BY created,rowid").map_err(err)?;
                let rows = q
                    .query_map(params![project_id, study_id], |r| r.get::<_, String>(0))
                    .map_err(err)?;
                let mut out = Vec::new();
                for r in rows {
                    out.push(serde_json::from_str::<Value>(&r.map_err(err)?).map_err(err)?);
                }
                Ok(json!({"revisions":out}))
            }
            Request::Preflight {
                project_id,
                revision_id,
            } => {
                let r = self.revision(&project_id, &revision_id)?;
                self.check_inputs(&r)?;
                Ok(
                    json!({"admitted":true,"backend":"stage1-mock-v1","evidence":Evidence::default()}),
                )
            }
            Request::AnalysisPreflight {
                project_id,
                revision_id,
                material_to_part,
            } => {
                let r = self.revision(&project_id, &revision_id)?;
                self.check_inputs(&r)?;
                analysis_preflight::inspect(&self.store, &r, material_to_part)
            }
            Request::AnalysisCheckInputs {
                project_id,
                request,
                input,
                material_profile,
            } => {
                if request.project_id != project_id {
                    return Err("ANALYSIS_PROJECT_MISMATCH".into());
                }
                let revision = self.revision(&project_id, &request.revision_id)?;
                self.check_inputs(&revision)?;
                let report = gendesign_analysis::request_binding::inspect(
                    &request,
                    &revision,
                    &input,
                    &material_profile,
                )?;
                serde_json::to_value(report).map_err(err)
            }
            Request::AnalysisRegister {
                project_id,
                request,
                input,
                material_profile,
            } => self.analysis_register(&project_id, *request, &input, &material_profile),
            Request::AnalysisExportDescriptor { project_id, run_id } => {
                self.analysis_export_descriptor(&project_id, &run_id)
            }
            Request::AnalysisStatus { project_id, run_id } => {
                self.analysis_status(&project_id, &run_id)
            }
            Request::AnalysisCancel {
                project_id,
                run_id,
                expected_generation,
            } => self.analysis_cancel(&project_id, &run_id, expected_generation),
            Request::AnalysisRetry {
                project_id,
                run_id,
                expected_generation,
            } => self.analysis_retry(&project_id, &run_id, expected_generation),
            Request::ResearchSurfacePairs {
                project_id,
                revision_id,
                object_id,
                work_budget,
            } => {
                let revision = self.revision(&project_id, &revision_id)?;
                self.check_inputs(&revision)?;
                self.record_surface_pairs(&revision, object_id, work_budget)
            }
            Request::ResearchSurfacePairsHistory {
                project_id,
                revision_id,
            } => self.surface_pair_history(&project_id, &revision_id),
            Request::AnalysisCalibrationPreflight {
                project_id,
                revision_id,
                dataset_id,
                material_to_part,
                claimed_envelope,
            } => self.calibration_preflight(
                &project_id,
                &revision_id,
                &dataset_id,
                material_to_part,
                &claimed_envelope,
            ),
            Request::CalibrationRegister {
                project_id,
                revision_id,
                dataset,
                raw,
            } => self.calibration_register(&project_id, &revision_id, &dataset, &raw),
            Request::CalibrationRecord {
                project_id,
                dataset_id,
            } => self.calibration_record(&project_id, &dataset_id),
            Request::CalibrationExportDescriptor {
                project_id,
                dataset_id,
            } => {
                let record = self.calibration_record(&project_id, &dataset_id)?;
                let revision_id = record["revision_id"]
                    .as_str()
                    .ok_or("CALIBRATION_RECORD_INVALID")?;
                let revision = self.revision(&project_id, revision_id)?;
                self.check_inputs(&revision)?;
                Ok(
                    json!({"schema_version":1,"project_id":project_id,"record":record,"revision":revision,"calibration_ready":false,"status":"unverified_calibration_export_descriptor"}),
                )
            }
            Request::ResearchRectilinearFaces {
                project_id,
                revision_id,
                case_name,
                mesh,
            } => {
                let mesh = gendesign_analysis::fem::HexMesh {
                    nodes_m: mesh.nodes_m,
                    cells: mesh.cells,
                };
                serde_json::to_value(self.research_rectilinear_faces(
                    &project_id,
                    &revision_id,
                    &mesh,
                    &case_name,
                )?)
                .map_err(err)
            }
            Request::ResearchCapturedObjects {
                project_id,
                revision_id,
            } => self.research_captured_objects(&project_id, &revision_id),
            Request::ResearchCuboidMesh {
                project_id,
                revision_id,
                object_id,
                divisions,
            } => serde_json::to_value(self.research_cuboid_mesh(
                &project_id,
                &revision_id,
                object_id,
                divisions,
            )?)
            .map_err(err),
            Request::ResearchCuboidMeshWithFractions {
                project_id,
                revision_id,
                object_id,
                fractions,
            } => {
                let mut value = serde_json::to_value(self.research_cuboid_mesh_with_fractions(
                    &project_id,
                    &revision_id,
                    object_id,
                    &fractions,
                )?)
                .map_err(err)?;
                value["fractions"] = json!(fractions);
                Ok(value)
            }
            Request::ResearchVoxelMesh {
                project_id,
                revision_id,
                object_id,
                max_spacing_m,
                experimental_unqualified,
            } => self.research_voxel_mesh(
                &project_id,
                &revision_id,
                object_id,
                max_spacing_m,
                experimental_unqualified,
            ),
            Request::ResearchVoxelMeshIndexed {
                project_id,
                revision_id,
                object_id,
                max_spacing_m,
                experimental_unqualified,
                heuristic_index_acknowledged,
                grid_dimensions,
            } => self.research_voxel_mesh_indexed(
                &project_id,
                &revision_id,
                object_id,
                (max_spacing_m, grid_dimensions),
                experimental_unqualified,
                heuristic_index_acknowledged,
            ),
            Request::ResearchSupportNodeFootprint {
                project_id,
                revision_id,
                support_request,
            } => {
                let request: ResearchPlanarSupportRequest =
                    serde_json::from_value(serde_json::to_value(support_request).map_err(err)?)
                        .map_err(err)?;
                self.research_support_node_footprint(&project_id, &revision_id, &request)
            }
            Request::ResearchPrepareMulti {
                project_id,
                revision_id,
                preparation,
            } => self.research_prepare_multi(&project_id, &revision_id, *preparation),
            Request::ResearchSubmitMulti {
                project_id,
                revision_id,
                idempotency_key,
                input,
            } => {
                let (job_id, deduplicated) = self.research_submit_multi_idempotent(
                    &project_id,
                    &revision_id,
                    &idempotency_key,
                    &input,
                )?;
                let revision = self.revision(&project_id, &revision_id)?;
                Ok(
                    json!({"job_id":job_id,"project_id":project_id,"study_id":revision.study.study_id,"revision_id":revision_id,"deduplicated":deduplicated,"qualification":"research_only_unqualified","analysis_admitted":false}),
                )
            }
            Request::ResearchExportDescriptor { project_id, job_id } => {
                self.research_export_descriptor(&project_id, &job_id)
            }
            Request::ResearchScreenJobMesh {
                project_id,
                job_id,
                tolerance_m,
            } => self.research_screen_job_mesh(&project_id, &job_id, tolerance_m),
            Request::ResearchStatus { project_id, job_id } => {
                let mut status = self.research_status(&project_id, &job_id)?;
                let revision_id = status["revision_id"]
                    .as_str()
                    .ok_or("RESEARCH_JOB_INVALID")?;
                let revision = self.revision(&project_id, revision_id)?;
                status["project_id"] = json!(project_id);
                status["study_id"] = json!(revision.study.study_id);
                status["analysis_admitted"] = json!(false);
                status["qualification"] = json!("research_only_unqualified");
                Ok(status)
            }
            Request::ResearchCancel { project_id, job_id } => {
                self.research_cancel(&project_id, &job_id)?;
                Ok(
                    json!({"job_id":job_id,"state":"cancelled","qualification":"research_only_unqualified"}),
                )
            }
            Request::ResearchRetry { project_id, job_id } => {
                self.research_retry(&project_id, &job_id)?;
                Ok(
                    json!({"job_id":job_id,"state":"queued","qualification":"research_only_unqualified"}),
                )
            }
            Request::Submit {
                project_id,
                revision_id,
                idempotency_key,
                delay_ms,
            } => {
                if idempotency_key.is_empty() || idempotency_key.len() > 128 || delay_ms > 60_000 {
                    return Err("SUBMISSION_INVALID".into());
                }
                let r = self.revision(&project_id, &revision_id)?;
                self.check_inputs(&r)?;
                let input = digest(&canonical(
                    &json!({"revision_id":revision_id,"backend":"stage1-mock-v1","delay_ms":delay_ms}),
                )?);
                let mut db = self.db()?;
                let tx = db
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .map_err(err)?;
                let old: Option<(String, String)> = tx
                    .query_row(
                        "SELECT id,input FROM jobs WHERE project=?1 AND key=?2",
                        params![project_id, idempotency_key],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .map_err(err)?;
                if let Some((job, original)) = old {
                    if original != input {
                        return Err("IDEMPOTENCY_CONFLICT".into());
                    }
                    return Ok(json!({"job_id":job,"deduplicated":true}));
                }
                let job = id();
                tx.execute("INSERT INTO jobs(id,project,study,revision,key,input,state,delay_ms,created) VALUES(?1,?2,?3,?4,?5,?6,'queued',?7,?8)",params![job,project_id,r.study.study_id,revision_id,idempotency_key,input,delay_ms,now()]).map_err(err)?;
                Self::event(
                    &tx,
                    &project_id,
                    &job,
                    json!({"state":"queued","generation":0}),
                )?;
                tx.commit().map_err(err)?;
                Ok(json!({"job_id":job,"deduplicated":false}))
            }
            Request::GenerationSubmit {
                project_id,
                revision_id,
                idempotency_key,
                request,
                limits,
            } => self.generation_submit(
                &project_id,
                &revision_id,
                &idempotency_key,
                *request,
                limits,
            ),
            Request::GenerationProgress { project_id, job_id } => {
                self.generation_progress(&project_id, &job_id)
            }
            Request::GenerationResume { project_id, job_id } => {
                self.generation_resume(&project_id, &job_id)
            }
            Request::Status { project_id, job_id } => self.job(&project_id, &job_id),
            Request::Jobs {
                project_id,
                study_id,
            } => {
                let db = self.db()?;
                let mut q = db
                    .prepare(
                        "SELECT id FROM jobs WHERE project=?1 AND study=?2 ORDER BY created,rowid",
                    )
                    .map_err(err)?;
                let ids = q
                    .query_map(params![project_id, study_id], |r| r.get::<_, String>(0))
                    .map_err(err)?
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(err)?;
                let jobs = ids
                    .iter()
                    .map(|id| {
                        let mut job = self.job(&project_id, id)?;
                        // Stage 3 generation jobs are marked, so a host can list outcomes.
                        job["generation"] = json!(self.generation_job(&project_id, id)?.is_some());
                        Ok(job)
                    })
                    .collect::<Result<Vec<_>>>()?;
                Ok(json!({"jobs":jobs}))
            }
            Request::Cancel { project_id, job_id } => {
                let mut db = self.db()?;
                let tx = db
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .map_err(err)?;
                let changed=tx.execute("UPDATE jobs SET state=CASE WHEN state IN ('queued','interrupted') THEN 'cancelled' ELSE 'cancelling' END WHERE project=?1 AND id=?2 AND state IN ('queued','running','publishing','interrupted')",params![project_id,job_id]).map_err(err)?;
                if changed > 0 {
                    Self::event(&tx, &project_id, &job_id, json!({"cancel_requested":true}))?;
                }
                tx.commit().map_err(err)?;
                self.job(&project_id, &job_id)
            }
            Request::Retry { project_id, job_id } => {
                let mut db = self.db()?;
                let tx = db
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .map_err(err)?;
                let changed=tx.execute("UPDATE jobs SET state='queued',error=NULL WHERE project=?1 AND id=?2 AND state IN ('interrupted','failed')",params![project_id,job_id]).map_err(err)?;
                if changed == 0 {
                    return Err("JOB_NOT_RETRYABLE".into());
                }
                Self::event(
                    &tx,
                    &project_id,
                    &job_id,
                    json!({"state":"queued","retry":true}),
                )?;
                tx.commit().map_err(err)?;
                self.job(&project_id, &job_id)
            }
            Request::Events {
                project_id,
                job_id,
                after,
            } => {
                self.job(&project_id, &job_id)?;
                let db = self.db()?;
                let mut q=db.prepare("SELECT seq,data FROM events WHERE project=?1 AND job=?2 AND seq>?3 ORDER BY seq LIMIT 1000").map_err(err)?;
                let rows = q
                    .query_map(params![project_id, job_id, after], |r| {
                        Ok((r.get::<_, u64>(0)?, r.get::<_, String>(1)?))
                    })
                    .map_err(err)?;
                let mut out = Vec::new();
                let mut cursor = after;
                for row in rows {
                    let (seq, text) = row.map_err(err)?;
                    cursor = seq;
                    out.push(json!({"cursor":seq,"event":serde_json::from_str::<Value>(&text).map_err(err)?}));
                }
                Ok(json!({"events":out,"cursor":cursor}))
            }
            Request::Results { project_id, job_id } => {
                let job = self.job(&project_id, &job_id)?;
                let revision = self.revision(
                    &project_id,
                    job["revision_id"].as_str().ok_or("JOB_REVISION_INVALID")?,
                )?;
                let db = self.db()?;
                let text: Option<String> = db
                    .query_row(
                        "SELECT data FROM candidates WHERE project=?1 AND job=?2",
                        params![project_id, job_id],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(err)?;
                Ok(
                    json!({"job":job,"revision":revision,"candidate":text.map(|t|serde_json::from_str::<Value>(&t)).transpose().map_err(err)?}),
                )
            }
            Request::Export {
                project_id,
                candidate_id,
            } => {
                let candidate = self.candidate(&project_id, &candidate_id)?;
                let revision = self.revision(&project_id, &candidate.revision_id)?;
                self.check_inputs(&revision)?;
                let mut blobs = serde_json::Map::new();
                let generated = candidate.generation.as_ref().map(|g| [&g.stl, &g.report]);
                for a in [
                    &candidate.geometry,
                    &revision.source,
                    &revision.surface,
                    &revision.face_map,
                ]
                .into_iter()
                .chain(generated.into_iter().flatten())
                {
                    blobs.insert(a.digest.clone(), json!(self.store.read(&a.digest)?));
                }
                Ok(
                    json!({"schema_version":VERSION,"candidate":candidate,"revision":revision,"blobs":blobs}),
                )
            }
            Request::Artifact { project_id, digest } => {
                // JSON byte-array download; keeps the general cap (see `analysis_artifact_bytes`).
                let exists: bool = self
                    .db()?
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM refs WHERE project=?1 AND digest=?2)",
                        params![project_id, digest],
                        |r| r.get(0),
                    )
                    .map_err(err)?;
                if !exists {
                    return Err("ARTIFACT_NOT_FOUND".into());
                }
                Ok(json!({"digest":digest,"bytes":self.store.read(&digest)?}))
            }
        }
    }
    fn capture(&self, c: Capture) -> Result<Value> {
        c.study.validate_for_capture()?;
        if c.host_commit != HOST_COMMIT
            || c.source_units != "millimeter"
            || c.source_to_analysis_scale != 0.001
            || !valid_digest(&c.geometry_fingerprint)
        {
            return Err("CAPTURE_PROVENANCE_INVALID".into());
        }
        if c.source.media_type != "application/vnd.solidcraft+json"
            || c.surface.media_type != "model/3mf"
        {
            return Err("MEDIA_TYPE_UNSUPPORTED".into());
        }
        let native: Value = serde_json::from_slice(&c.source.bytes).map_err(err)?;
        if !native
            .get("format")
            .and_then(Value::as_str)
            .is_some_and(|s| s.starts_with("solidcraft/"))
            || !c.surface.bytes.starts_with(b"PK")
        {
            return Err("SOURCE_FORMAT_INVALID".into());
        }
        let bindings = c
            .face_map
            .get("bindings")
            .and_then(Value::as_array)
            .ok_or("FACE_MAP_INVALID")?;
        if bindings.is_empty() || bindings.len() > 100_000 {
            return Err("FACE_MAP_INVALID".into());
        }
        for r in &c.study.regions {
            let matches: Vec<_> = bindings
                .iter()
                .filter(|b| {
                    b.get("body").and_then(Value::as_str) == Some(&r.body)
                        && b.get("face").and_then(Value::as_str) == Some(&r.face)
                })
                .collect();
            if matches.len() != 1
                || matches
                    .first()
                    .and_then(|b| b.get("exact"))
                    .and_then(Value::as_bool)
                    != Some(true)
            {
                return Err(format!("REGION_AMBIGUOUS: {}", r.name));
            }
        }
        capture_validation::validate(&c)?;
        let source = self
            .store
            .put("source_cad", &c.source.media_type, &c.source.bytes)?;
        let surface = self.store.put(
            "engineering_surface",
            &c.surface.media_type,
            &c.surface.bytes,
        )?;
        let face_map =
            self.store
                .put("region_map", "application/json", &canonical(&c.face_map)?)?;
        let revision = Revision {
            schema_version: VERSION,
            revision_id: id(),
            study: c.study,
            host_commit: c.host_commit,
            source,
            surface,
            face_map,
            geometry_fingerprint: c.geometry_fingerprint,
            source_units: c.source_units,
            source_to_analysis_scale: c.source_to_analysis_scale,
            analysis_units: "m,kg,s,N,Pa,K; right-handed Z-up".into(),
        };
        let bytes = canonical(&revision)?;
        let text = String::from_utf8(bytes.clone()).map_err(err)?;
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        tx.execute(
            "INSERT INTO revisions VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                revision.revision_id,
                revision.study.project_id,
                revision.study.study_id,
                text,
                digest(&bytes),
                now()
            ],
        )
        .map_err(err)?;
        for a in [&revision.source, &revision.surface, &revision.face_map] {
            tx.execute(
                "INSERT OR IGNORE INTO refs VALUES(?1,?2)",
                params![revision.study.project_id, a.digest],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)?;
        Ok(json!(revision))
    }
    /// Startup invalidates old attempts before accepting any new publication.
    pub fn recover(&self) -> Result<()> {
        self.recover_analysis_runs()?;
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let rows = {
            let mut q=tx.prepare("SELECT project,id,state FROM jobs WHERE state IN ('running','publishing','cancelling')").map_err(err)?;
            q.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(err)?
        };
        for (p, j, state) in rows {
            let next = if state == "cancelling" {
                "cancelled"
            } else {
                "interrupted"
            };
            tx.execute("UPDATE jobs SET state=?1,generation=generation+1,error='Service restarted; attempt invalidated' WHERE id=?2",params![next,j]).map_err(err)?;
            Self::event(
                &tx,
                &p,
                &j,
                json!({"state":next,"reason":"service_restart"}),
            )?;
        }
        tx.execute("UPDATE research_attempt_metadata SET failure_kind='service_restart' WHERE EXISTS (SELECT 1 FROM research_jobs j WHERE j.project=research_attempt_metadata.project AND j.id=research_attempt_metadata.job AND j.generation=research_attempt_metadata.generation AND j.state='running')", []).map_err(err)?;
        tx.execute("UPDATE research_jobs SET state='interrupted', generation=generation+1 WHERE state='running'", []).map_err(err)?;
        tx.commit().map_err(err)
    }
    fn claim(&self) -> Result<Option<ClaimedJob>> {
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let row:Option<(String,String,String,u64,u64)>=tx.query_row("SELECT id,project,revision,generation+1,delay_ms FROM jobs WHERE state='queued' ORDER BY created,rowid LIMIT 1",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).optional().map_err(err)?;
        let Some((job, p, revision, generation, delay)) = row else {
            return Ok(None);
        };
        tx.execute(
            "UPDATE jobs SET state='running',generation=?1 WHERE id=?2",
            params![generation, job],
        )
        .map_err(err)?;
        let generate: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM generation_jobs WHERE job=?1)",
                params![job],
                |r| r.get(0),
            )
            .map_err(err)?;
        Self::event(
            &tx,
            &p,
            &job,
            json!({"state":"running","generation":generation,"phase":if generate {"generate"} else {"mock_copy"}}),
        )?;
        tx.commit().map_err(err)?;
        Ok(Some((
            job,
            p.clone(),
            generation,
            delay,
            self.revision(&p, &revision)?,
        )))
    }
    fn finish(&self, project: &str, job: &str, generation: u64, result: Result<()>) -> Result<()> {
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let state: Option<String> = tx
            .query_row(
                "SELECT state FROM jobs WHERE project=?1 AND id=?2 AND generation=?3",
                params![project, job, generation],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        if !matches!(
            state.as_deref(),
            Some("running" | "publishing" | "cancelling")
        ) {
            return Err("LEASE_STALE".into());
        }
        let (next, error) = if state.as_deref() == Some("cancelling") {
            ("cancelled", None)
        } else {
            match result {
                Ok(()) => ("completed", None),
                Err(e) => ("failed", Some(e)),
            }
        };
        tx.execute(
            "UPDATE jobs SET state=?1,error=?2 WHERE id=?3 AND generation=?4",
            params![next, error, job, generation],
        )
        .map_err(err)?;
        Self::event(
            &tx,
            project,
            job,
            json!({"state":next,"generation":generation,"error":error}),
        )?;
        tx.commit().map_err(err)
    }
    pub fn publish(
        &self,
        project: &str,
        job: &str,
        generation: u64,
        revision: &Revision,
        bytes: &[u8],
    ) -> Result<Candidate> {
        let authoritative = self.revision(project, &revision.revision_id)?;
        if canonical(revision)? != canonical(&authoritative)? {
            return Err("REVISION_MISMATCH".into());
        }
        if bytes != self.store.read(&revision.surface.digest)? {
            return Err("MOCK_OUTPUT_MISMATCH".into());
        }
        let artifact = self.store.put("print_mesh", "model/3mf", bytes)?;
        let candidate = Candidate {
            schema_version: VERSION,
            candidate_id: id(),
            job_id: job.into(),
            revision_id: revision.revision_id.clone(),
            attempt_generation: generation,
            geometry: artifact,
            profile_digest: digest(&canonical(&revision.study.process_profile)?),
            build_rotation: revision.study.build_rotation,
            evidence: Evidence::default(),
            generation: None,
        };
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let changed=tx.execute("UPDATE jobs SET state='completed',error=NULL WHERE id=?1 AND project=?2 AND generation=?3 AND state='running' AND revision=?4",params![job,project,generation,revision.revision_id]).map_err(err)?;
        if changed != 1 {
            return Err("LEASE_STALE_OR_CANCELLED".into());
        }
        tx.execute(
            "INSERT INTO candidates VALUES(?1,?2,?3,?4)",
            params![
                candidate.candidate_id,
                project,
                job,
                String::from_utf8(canonical(&candidate)?).map_err(err)?
            ],
        )
        .map_err(err)?;
        tx.execute(
            "INSERT OR IGNORE INTO refs VALUES(?1,?2)",
            params![project, candidate.geometry.digest],
        )
        .map_err(err)?;
        Self::event(
            &tx,
            project,
            job,
            json!({"state":"completed","generation":generation,"candidate_id":candidate.candidate_id}),
        )?;
        #[cfg(feature = "test-hooks")]
        if let Some(marker) = std::env::var_os("GENDESIGN_TEST_PUBLICATION_READY") {
            let mut file = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(marker)
                .map_err(err)?;
            file.write_all(&canonical(&json!({"job_id":job,"generation":generation,"boundary":"candidate_inserted_before_commit"}))?).and_then(|_|file.sync_all()).map_err(err)?;
            thread::sleep(Duration::from_secs(30));
        }
        tx.commit().map_err(err)?;
        Ok(candidate)
    }
    fn run_next(&self, executable: &Path) -> Result<bool> {
        let Some((job, p, generation, delay, revision)) = self.claim()? else {
            return Ok(false);
        };
        if let Some(spec) = self.generation_job(&p, &job)? {
            let result = self.run_generation(executable, &p, &job, generation, &revision, spec);
            if let Err(error) = result {
                let _ = self.finish(&p, &job, generation, Err(error));
            }
            return Ok(true);
        }
        let result = (|| {
            self.check_inputs(&revision)?;
            let dir = self
                .root
                .join("attempts")
                .join(&job)
                .join(generation.to_string());
            fs::create_dir_all(&dir).map_err(err)?;
            let input = dir.join("input.3mf");
            let output = dir.join("output.3mf");
            fs::write(&input, self.store.read(&revision.surface.digest)?).map_err(err)?;
            let stderr = fs::File::create(dir.join("worker.stderr")).map_err(err)?;
            let mut child = Command::new(executable)
                .arg("mock-worker")
                .arg(&input)
                .arg(&output)
                .arg(delay.to_string())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(stderr)
                .spawn()
                .map_err(err)?;
            self.db()?
                .execute(
                    "INSERT INTO events(project,job,data) VALUES(?1,?2,?3)",
                    params![
                        p,
                        job,
                        json!({"worker_pid":child.id(),"generation":generation}).to_string()
                    ],
                )
                .map_err(err)?;
            loop {
                let status = self.job(&p, &job)?;
                if status["generation"].as_u64() != Some(generation)
                    || status["state"] == "cancelling"
                {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("CANCELLED_OR_STALE".into());
                }
                if let Some(exit) = child.try_wait().map_err(err)? {
                    if !exit.success() {
                        return Err(format!("WORKER_EXIT: {exit}"));
                    }
                    break;
                }
                thread::sleep(Duration::from_millis(25));
            }
            let meta = fs::symlink_metadata(&output).map_err(err)?;
            if !meta.is_file() || meta.len() > MAX_ARTIFACT as u64 {
                return Err("WORKER_OUTPUT_INVALID".into());
            }
            self.publish(
                &p,
                &job,
                generation,
                &revision,
                &fs::read(&output).map_err(err)?,
            )?;
            Ok(())
        })();
        if let Err(error) = result {
            let _ = self.finish(&p, &job, generation, Err(error));
        }
        Ok(true)
    }
}

pub fn request(socket: &Path, req: &Request) -> Result<Value> {
    let mut stream = UnixStream::connect(socket).map_err(err)?;
    stream
        .set_read_timeout(Some(
            gendesign_artifacts::research_prepare_client::response_timeout(req),
        ))
        .map_err(err)?;
    stream
        .set_write_timeout(Some(Duration::from_secs(30)))
        .map_err(err)?;
    let mut bytes = canonical(req)?;
    if bytes.len() > MAX_REQUEST {
        return Err("REQUEST_LIMIT".into());
    }
    bytes.push(b'\n');
    stream.write_all(&bytes).map_err(err)?;
    let mut data = Vec::new();
    BufReader::new(stream)
        .take(MAX_REQUEST as u64 + 1)
        .read_until(b'\n', &mut data)
        .map_err(err)?;
    if data.len() > MAX_REQUEST {
        return Err("REPLY_LIMIT".into());
    }
    serde_json::from_slice::<Reply>(&data)
        .map_err(err)?
        .into_result()
}

pub fn serve(root: &Path, executable: &Path) -> Result<()> {
    serve_inner(root, executable, None, None)
}

/// Explicitly opt in to an unqualified research queue with a trusted worker.
pub fn serve_research(root: &Path, executable: &Path, research_worker: &Path) -> Result<()> {
    serve_inner(root, executable, Some(research_worker), None)
}

fn acquire_service_lock(root: &Path) -> Result<fs::File> {
    // Check compatibility before creating state, including the lock file.
    check_sqlite_version(rusqlite::version())?;
    fs::create_dir_all(root).map_err(err)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join("service.lock"))
        .map_err(err)?;
    lock.try_lock()
        .map_err(|_| "SERVICE_ALREADY_RUNNING".to_string())?;
    Ok(lock)
}

pub fn serve_analysis(
    root: &Path,
    executable: &Path,
    worker: &Path,
    launcher: &Path,
) -> Result<()> {
    serve_inner(root, executable, None, Some((worker, launcher)))
}
fn serve_inner(
    root: &Path,
    executable: &Path,
    research_worker: Option<&Path>,
    analysis: Option<(&Path, &Path)>,
) -> Result<()> {
    let _lock = acquire_service_lock(root)?;
    let service = Service::open(root)?;
    let socket = service.root.join("service.sock");
    if socket.exists() {
        fs::remove_file(&socket).map_err(err)?;
    }
    let listener = UnixListener::bind(&socket).map_err(err)?;
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).map_err(err)?;
    service.recover()?;
    let _research_scheduler = research_worker
        .map(|path| service.start_research_scheduler(path))
        .transpose()?;
    let _analysis_scheduler = analysis
        .map(|(worker, launcher)| {
            service.start_analysis_scheduler(worker, launcher, AnalysisLimits::default())
        })
        .transpose()?;
    let worker = service.clone();
    let executable = executable.to_owned();
    thread::Builder::new()
        .name("queue".into())
        .spawn(move || {
            loop {
                match worker.run_next(&executable) {
                    Ok(true) => {}
                    Ok(false) => thread::sleep(Duration::from_millis(25)),
                    Err(e) => {
                        eprintln!("queue: {e}");
                        thread::sleep(Duration::from_millis(100));
                    }
                }
            }
        })
        .map_err(err)?;
    eprintln!("gendesign listening on {}", socket.display());
    let active = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        if active.fetch_add(1, Ordering::SeqCst) >= 8 {
            active.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let service = service.clone();
        let active = active.clone();
        thread::spawn(move || {
            let outcome = (|| {
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .map_err(err)?;
                let mut bytes = Vec::new();
                BufReader::new(&stream)
                    .take(MAX_REQUEST as u64 + 1)
                    .read_until(b'\n', &mut bytes)
                    .map_err(err)?;
                if bytes.len() > MAX_REQUEST {
                    return Err("REQUEST_LIMIT".into());
                }
                let req: Request = serde_json::from_slice(&bytes).map_err(err)?;
                service.handle(req)
            })();
            if let Ok(mut data) = canonical(&Reply::from_result(outcome)) {
                data.push(b'\n');
                let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
                let _ = stream.write_all(&data);
            }
            active.fetch_sub(1, Ordering::SeqCst);
        });
    }
    Ok(())
}

pub fn mock_worker(input: &Path, output: &Path, delay_ms: u64) -> Result<()> {
    if delay_ms > 60_000 {
        return Err("DELAY_LIMIT".into());
    }
    let bytes = fs::read(input).map_err(err)?;
    if bytes.len() > MAX_ARTIFACT {
        return Err("INPUT_LIMIT".into());
    }
    let steps = delay_ms.div_ceil(25);
    for _ in 0..steps {
        thread::sleep(Duration::from_millis(25));
    }
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(output)
        .map_err(err)?;
    f.write_all(&bytes).and_then(|_| f.sync_all()).map_err(err)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    #[cfg(not(feature = "exact-jacobian"))]
    #[test]
    fn job_mesh_screen_reports_disabled_without_feature() {
        let dir = tempfile::tempdir().unwrap();
        let service = Service::open(dir.path()).unwrap();
        assert_eq!(
            service.handle(Request::Capabilities {}).unwrap()["research_screen_job_mesh"],
            false
        );
        assert_eq!(
            service
                .handle(Request::ResearchScreenJobMesh {
                    project_id: id(),
                    job_id: id(),
                    tolerance_m: 1e-9
                })
                .unwrap_err(),
            "RESEARCH_MESH_SCREEN_FEATURE_DISABLED"
        );
    }
    #[cfg(not(feature = "exact-jacobian"))]
    #[test]
    fn required_mesh_policy_fails_closed_without_feature() {
        let dir = tempfile::tempdir().unwrap();
        let service = Service::open(dir.path()).unwrap();
        let revision = capture(&service, fixture());
        let input = canonical(&json!({"schema_version":1,"revision_id":revision.revision_id,"source_surface_sha256":revision.surface.digest,
            "process_sha256":digest(&canonical(&revision.study.process_profile).unwrap()),"experimental_unqualified":true,
            "mesh_screen_policy":{"schema_version":1,"near_node_tolerance_m":1e-9},
            "study":{"schema_version":1,"mesh":{"nodes_m":[[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[0.,0.,1.],[1.,0.,1.],[1.,1.,1.],[0.,1.,1.]],"cells":[[0,1,2,3,4,5,6,7]]},
            "material":{"young_moduli_pa":[1e9,1e9,1e9],"shear_moduli_pa":[4e8,4e8,4e8],"poisson_ratios":[0.2,0.2,0.2],"material_to_part":[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]},"cases":[{"name":"case","constraints":[],"forces":[]}]}})).unwrap();
        assert_eq!(
            service
                .research_submit_multi(&revision.study.project_id, &revision.revision_id, &input)
                .unwrap_err(),
            "RESEARCH_MESH_POLICY_FEATURE_DISABLED"
        );
        let mut cell_policy: Value = serde_json::from_slice(&input).unwrap();
        cell_policy["mesh_screen_policy"]["require_cell_injectivity"] = json!(true);
        assert_eq!(
            service
                .research_submit_multi(
                    &revision.study.project_id,
                    &revision.revision_id,
                    &canonical(&cell_policy).unwrap()
                )
                .unwrap_err(),
            "RESEARCH_MESH_POLICY_FEATURE_DISABLED"
        );
        let input_value: Value = serde_json::from_slice(&input).unwrap();
        let preparation: ResearchPreparation = serde_json::from_value(json!({"schema_version":1,"mesh":input_value["study"]["mesh"],"material":input_value["study"]["material"],"mesh_screen_policy":input_value["mesh_screen_policy"],"cases":[{"name":"case","load":{},"support":{}}]})).unwrap();
        assert_eq!(
            service
                .research_prepare_multi(
                    &revision.study.project_id,
                    &revision.revision_id,
                    preparation
                )
                .unwrap_err(),
            "RESEARCH_MESH_POLICY_FEATURE_DISABLED"
        );
        assert_eq!(
            gendesign_artifacts::research_multicase::verify(dir.path(), &input, &digest(&input))
                .unwrap_err(),
            "RESEARCH_MESH_POLICY_FEATURE_DISABLED"
        );
    }
    #[test]
    fn service_lock_child() {
        let Ok(root) = std::env::var("GENDESIGN_LOCK_CHILD_ROOT") else {
            return;
        };
        let lock = acquire_service_lock(Path::new(&root)).unwrap();
        fs::write(Path::new(&root).join("child-ready"), b"ready").unwrap();
        // The parent kills this process to test release on abnormal termination.
        thread::sleep(Duration::from_secs(15));
        drop(lock);
    }

    #[test]
    fn service_lock_excludes_other_processes_and_releases_after_crash() {
        let temp = tempfile::tempdir().unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::service_lock_child", "--nocapture"])
            .env("GENDESIGN_LOCK_CHILD_ROOT", temp.path())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let ready = temp.path().join("child-ready");
        for _ in 0..500 {
            if ready.exists() || child.try_wait().unwrap().is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let observed_ready = ready.exists();
        let contention = if observed_ready {
            acquire_service_lock(temp.path()).err()
        } else {
            None
        };
        let _ = child.kill();
        child.wait().unwrap();
        assert!(observed_ready, "child did not acquire the service lock");
        assert_eq!(contention.as_deref(), Some("SERVICE_ALREADY_RUNNING"));
        let lock = acquire_service_lock(temp.path()).unwrap();
        assert!(temp.path().join("service.lock").exists());
        drop(lock);
    }

    #[test]
    fn competing_server_does_not_initialize_state() {
        let temp = tempfile::tempdir().unwrap();
        let _lock = acquire_service_lock(temp.path()).unwrap();
        assert_eq!(
            serve(temp.path(), Path::new("unused-worker")).unwrap_err(),
            "SERVICE_ALREADY_RUNNING"
        );
        assert!(!temp.path().join("catalog.sqlite").exists());
        assert!(!temp.path().join("service.sock").exists());
    }

    #[test]
    fn wal_is_required_at_initialization_and_on_each_service_connection() {
        let memory = Connection::open_in_memory().unwrap();
        assert_eq!(
            require_wal_mode(&memory, true).unwrap_err(),
            "SQLITE_WAL_UNAVAILABLE: memory"
        );
        let temp = tempfile::tempdir().unwrap();
        let service = Service::open(temp.path()).unwrap();
        let db = service.db().unwrap();
        let mode: String = db
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        let sync: u32 = db
            .query_row("PRAGMA synchronous", [], |row| row.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        assert_eq!(sync, 2); // FULL
        drop(db);
        let raw = Connection::open(temp.path().join("catalog.sqlite")).unwrap();
        let mode: String = raw
            .query_row("PRAGMA journal_mode=DELETE", [], |row| row.get(0))
            .unwrap();
        assert_eq!(mode, "delete");
        drop(raw);
        assert_eq!(service.db().unwrap_err(), "SQLITE_WAL_UNAVAILABLE: delete");
        let reopened = Service::open(temp.path()).unwrap();
        assert!(reopened.db().is_ok());
    }
    #[test]
    fn sqlite_version_check_precedes_any_state_creation_or_mutation() {
        for invalid in [
            "",
            "3.50.9",
            "3.51.2",
            "3.52.bad",
            "3.53",
            "3.53.2.extra",
            "3..53.2",
            "3.-1.0",
            " 3.53.2",
            "999999999999.0.0",
        ] {
            assert!(check_sqlite_version(invalid).is_err(), "accepted {invalid}");
        }
        for valid in ["3.51.3", "3.53.2", "4.0.0"] {
            assert!(check_sqlite_version(valid).is_ok(), "refused {valid}");
        }
        let temp = tempfile::tempdir().unwrap();
        let missing = temp.path().join("not-created");
        assert!(Service::open_with_version(&missing, "3.50.9").is_err());
        assert!(!missing.exists());
        let existing = temp.path().join("existing");
        fs::create_dir(&existing).unwrap();
        let sentinel = existing.join("catalog.sqlite");
        fs::write(&sentinel, b"unchanged sentinel").unwrap();
        assert!(Service::open_with_version(&existing, "3.52.bad").is_err());
        assert_eq!(fs::read(&sentinel).unwrap(), b"unchanged sentinel");
        assert_eq!(fs::read_dir(&existing).unwrap().count(), 1);
        assert!(Service::open(&temp.path().join("supported")).is_ok());
    }
    fn fixture() -> Capture {
        let mut c = Capture {
            study: Study {
                schema_version: VERSION,
                project_id: id(),
                study_id: id(),
                title: "Original synthetic fixture".into(),
                regions: vec![Region {
                    name: "mount".into(),
                    body: "Body1".into(),
                    face: "F1:+x".into(),
                    role: RegionRole::Support,
                }],
                load_cases: vec![LoadCase {
                    name: "fixed".into(),
                    region: "mount".into(),
                    force_n: [0.; 3],
                    fixed_dofs: [true; 3],
                }],
                process_profile: json!({"schema_version":1,"provisional":true,"custom_printer":"Test only"}),
                material_card: None,
                objective: Objective {
                    kind: "minimum_compliance".into(),
                    material_fraction: 0.5,
                },
                service_temperature_k: 293.15,
                load_duration_s: 1.,
                build_rotation: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                generation: None,
            },
            host_commit: HOST_COMMIT.into(),
            source: Upload {
                media_type: "application/vnd.solidcraft+json".into(),
                bytes: br#"{"format":"solidcraft/38"}"#.to_vec(),
            },
            surface: Upload {
                media_type: "model/3mf".into(),
                bytes: b"PK synthetic unit-test surface; not CAD evidence".to_vec(),
            },
            face_map: json!({"bindings":[{"body":"Body1","face":"F1:+x","object_id":2,"face_index":0,"exact":true,"area_mm2":0.5}]}),
            geometry_fingerprint: digest(b"fixture"),
            source_units: "millimeter".into(),
            source_to_analysis_scale: 0.001,
        };
        let native = json!({"format":"solidcraft/38","gendesign_study":c.study});
        c.source.bytes = canonical(&native).unwrap();
        let mut geometry = native;
        geometry.as_object_mut().unwrap().remove("gendesign_study");
        c.geometry_fingerprint = digest(&canonical(&geometry).unwrap());
        let xml=br#"<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:ft="https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10"><resources><object id="2" ft:faces="1"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices><triangles><triangle v1="0" v2="1" v3="2" ft:face="0"/></triangles></mesh></object></resources><build><item objectid="2"/></build></model>"#;
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        writer
            .start_file("3D/3dmodel.model", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(xml).unwrap();
        c.surface.bytes = writer.finish().unwrap().into_inner();
        c
    }
    fn capture(s: &Service, c: Capture) -> Revision {
        serde_json::from_value(
            s.handle(Request::Capture {
                capture: Box::new(c),
            })
            .unwrap(),
        )
        .unwrap()
    }
    fn generation_request(object_id: u64) -> gendesign_contracts::generation::GenerationRequest {
        serde_json::from_value(json!({"schema_version":1,"name":"g",
            "bodies":[{"name":"d","role":"design_space","source":{"box":{"min":[0,0,0],"max":[1,1,1]}}},
                      {"name":"p","role":"preserve","source":{"captured":{"object_id":object_id}}}],
            "regions":{"r":{"min":[0,0,0],"max":[0,1,1]}},
            "load_cases":[{"name":"c","loads":[{"region":"r","force_n":[1,0,0]}],"supports":[{"region":"r","dofs":"xyz"}]}],
            "orientation":{"up":"+Z"},"material":{"preset":"pla-nominal-v1"},
            "voxel_mm":0.5,"volume_fraction":0.3}))
        .unwrap()
    }
    #[test]
    fn generation_submit_checks_bodies_limits_and_idempotency() {
        let dir = tempfile::tempdir().unwrap();
        let service = Service::open(dir.path()).unwrap();
        let revision = capture(&service, fixture());
        let project = revision.study.project_id.clone();
        let submit =
            |object_id: u64,
             key: &str,
             limits: Option<gendesign_contracts::generation::GenerationLimits>| {
                service.handle(Request::GenerationSubmit {
                    project_id: project.clone(),
                    revision_id: revision.revision_id.clone(),
                    idempotency_key: key.into(),
                    request: Box::new(generation_request(object_id)),
                    limits,
                })
            };
        assert!(
            submit(7, "a", None)
                .unwrap_err()
                .starts_with("GENERATION_BODY_NOT_CAPTURED")
        );
        let bad = gendesign_contracts::generation::GenerationLimits {
            threads: 0,
            ..Default::default()
        };
        assert_eq!(
            submit(2, "a", Some(bad)).unwrap_err(),
            "GENERATION_LIMIT_INVALID"
        );
        let first = submit(2, "a", None).unwrap();
        assert_eq!(first["deduplicated"], false);
        assert_eq!(first["cpu_seconds"], 8 * 7200);
        let job = first["job_id"].as_str().unwrap().to_string();
        assert_eq!(submit(2, "a", None).unwrap()["job_id"], job.as_str());
        let mut other = generation_request(2);
        other.volume_fraction = 0.4;
        assert_eq!(
            service
                .handle(Request::GenerationSubmit {
                    project_id: project.clone(),
                    revision_id: revision.revision_id.clone(),
                    idempotency_key: "a".into(),
                    request: Box::new(other),
                    limits: None,
                })
                .unwrap_err(),
            "IDEMPOTENCY_CONFLICT"
        );
        assert_eq!(
            service
                .handle(Request::GenerationResume {
                    project_id: project.clone(),
                    job_id: job.clone()
                })
                .unwrap_err(),
            "GENERATION_RESUME_UNAVAILABLE: no checkpoint"
        );
        let progress = service
            .handle(Request::GenerationProgress {
                project_id: project.clone(),
                job_id: job,
            })
            .unwrap();
        assert_eq!(progress["job"]["state"], "queued");
        assert_eq!(
            service.handle(Request::Capabilities {}).unwrap()["generation_available"],
            true
        );
    }
    #[test]
    fn ambiguous_load_case_names_are_refused_before_new_capture() {
        let dir = tempfile::tempdir().unwrap();
        let service = Service::open(dir.path()).unwrap();
        let mut capture = fixture();
        let duplicate = capture.study.load_cases[0].clone();
        capture.study.load_cases.push(duplicate);
        // Historical schema validation remains compatible; new capture is stricter.
        assert!(capture.study.validate().is_ok());
        assert_eq!(
            service
                .handle(Request::Capture {
                    capture: Box::new(capture)
                })
                .unwrap_err(),
            "LOAD_CASE_NAME_AMBIGUOUS"
        );
        let db = service.db().unwrap();
        let count: u64 = db
            .query_row("SELECT count(*) FROM revisions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn legacy_ambiguous_revision_is_listable_but_cannot_start_new_research() {
        let dir = tempfile::tempdir().unwrap();
        let service = Service::open(dir.path()).unwrap();
        let mut revision = capture(&service, fixture());
        revision
            .study
            .load_cases
            .push(revision.study.load_cases[0].clone());
        let mut native: Value =
            serde_json::from_slice(&service.store.read(&revision.source.digest).unwrap()).unwrap();
        native["gendesign_study"] = json!(revision.study);
        revision.source = service
            .store
            .put(
                "source_cad",
                "application/vnd.solidcraft+json",
                &canonical(&native).unwrap(),
            )
            .unwrap();
        revision.revision_id = id();
        let bytes = canonical(&revision).unwrap();
        let db = service.db().unwrap();
        db.execute(
            "INSERT INTO revisions VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                revision.revision_id,
                revision.study.project_id,
                revision.study.study_id,
                std::str::from_utf8(&bytes).unwrap(),
                digest(&bytes),
                now()
            ],
        )
        .unwrap();
        db.execute(
            "INSERT OR IGNORE INTO refs VALUES(?1,?2)",
            params![revision.study.project_id, revision.source.digest],
        )
        .unwrap();
        drop(db);
        let listed = service
            .handle(Request::Revisions {
                project_id: revision.study.project_id.clone(),
                study_id: revision.study.study_id.clone(),
            })
            .unwrap();
        assert!(
            listed["revisions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["revision_id"] == revision.revision_id)
        );
        assert_eq!(
            service
                .research_submit_multi(&revision.study.project_id, &revision.revision_id, b"{}")
                .unwrap_err(),
            "LOAD_CASE_NAME_AMBIGUOUS"
        );
    }

    #[test]
    fn captured_objects_are_project_scoped_and_nonadmitting() {
        let t = tempfile::tempdir().unwrap();
        let service = Service::open(t.path()).unwrap();
        let revision = capture(&service, fixture());
        let request = |project_id: String| Request::ResearchCapturedObjects {
            project_id,
            revision_id: revision.revision_id.clone(),
        };
        let bytes = serde_json::to_vec(&request(revision.study.project_id.clone())).unwrap();
        let result = service
            .handle(serde_json::from_slice(&bytes).unwrap())
            .unwrap();
        assert_eq!(result["project_id"], revision.study.project_id);
        assert_eq!(result["revision_id"], revision.revision_id);
        assert_eq!(result["analysis_admitted"], false);
        assert_eq!(result["objects"][0]["object_id"], 2);
        assert!(service.handle(request(id())).is_err());
        let mut wire: Value = serde_json::from_slice(&bytes).unwrap();
        wire["extra"] = json!(true);
        assert!(serde_json::from_value::<Request>(wire).is_err());
    }
    #[test]
    fn duplicate_zip_names_are_refused_before_capture_or_inspection() {
        let mut c = fixture();
        let mut input = zip::ZipArchive::new(std::io::Cursor::new(&c.surface.bytes)).unwrap();
        let mut xml = Vec::new();
        input
            .by_name("3D/3dmodel.model")
            .unwrap()
            .read_to_end(&mut xml)
            .unwrap();
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for name in ["3D/3dmodel.model", "3D/3dmodel.modem"] {
            writer
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(&xml).unwrap();
        }
        let mut bytes = writer.finish().unwrap().into_inner();
        let alternate = b"3D/3dmodel.modem";
        let offsets = bytes
            .windows(alternate.len())
            .enumerate()
            .filter_map(|(i, x)| (x == alternate).then_some(i))
            .collect::<Vec<_>>();
        assert_eq!(offsets.len(), 2);
        for i in offsets {
            bytes[i + alternate.len() - 1] = b'l';
        }
        c.surface.bytes = bytes;
        assert_eq!(
            capture_validation::validate(&c).unwrap_err(),
            "SURFACE_ZIP_ENTRY_IDENTITY_AMBIGUOUS"
        );
        assert_eq!(
            gendesign_analysis::geometry::inspect_3mf(&c.surface.bytes, 2, 1e-9).unwrap_err(),
            "SURFACE_ZIP_ENTRY_IDENTITY_AMBIGUOUS"
        );
    }
    #[test]
    fn capture_refuses_ambiguous_tagged_surface_structure() {
        let base = fixture();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&base.surface.bytes)).unwrap();
        let mut xml = String::new();
        archive
            .by_name("3D/3dmodel.model")
            .unwrap()
            .read_to_string(&mut xml)
            .unwrap();
        for (old, new) in [
            ("<build><item objectid=\"2\"/></build>", ""),
            (
                "<item objectid=\"2\"/>",
                "<item objectid=\"2\"/><item objectid=\"2\"/>",
            ),
            (
                "<item objectid=\"2\"/>",
                "<item objectid=\"2\" transform=\"1 0 0 0 1 0 0 0 1 1 0 0\"/>",
            ),
            ("<vertices>", "<vertices xmlns:ft=\"urn:other\">"),
            ("<vertices>", "<vertices xmlns=\"urn:other\">"),
            ("<mesh><vertices>", "<mesh><extra><vertices>"),
            ("<vertices>", "<vertices></vertices><vertices>"),
            ("</model>", ""),
        ] {
            assert!(xml.contains(old));
            let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
            writer
                .start_file("3D/3dmodel.model", zip::write::SimpleFileOptions::default())
                .unwrap();
            writer
                .write_all(xml.replacen(old, new, 1).as_bytes())
                .unwrap();
            let mut c = base.clone();
            c.surface.bytes = writer.finish().unwrap().into_inner();
            assert!(
                capture_validation::validate(&c).is_err(),
                "accepted {old} -> {new}"
            );
        }
        assert!(capture_validation::validate(&base).is_ok());
    }
    #[test]
    fn research_status_refuses_corrupt_completed_results() {
        let dir = tempfile::tempdir().unwrap();
        let service = Service::open(dir.path()).unwrap();
        let db = service.db().unwrap();
        db.execute("INSERT INTO research_jobs(id,project,revision,input_digest,attempt_digest,state,generation,result,created) VALUES('job','project','revision','input','attempt','completed',2,?1,0)", params!["{"]).unwrap();
        assert_eq!(
            service.research_status("project", "job").unwrap_err(),
            "RESEARCH_RESULT_CORRUPT"
        );
        let single_export = dir.path().join("corrupt-single-export");
        let multi_export = dir.path().join("corrupt-multi-export");
        assert_eq!(
            service
                .research_export("project", "job", &single_export)
                .unwrap_err(),
            "RESEARCH_RESULT_CORRUPT"
        );
        assert_eq!(
            service
                .research_export_multi("project", "job", &multi_export)
                .unwrap_err(),
            "RESEARCH_RESULT_CORRUPT"
        );
        assert!(!single_export.exists() && !multi_export.exists());
        assert_eq!(
            service.research_status("other-project", "job").unwrap_err(),
            "RESEARCH_JOB_NOT_FOUND"
        );
        db.execute("UPDATE research_jobs SET result=NULL", [])
            .unwrap();
        assert_eq!(
            service.research_status("project", "job").unwrap_err(),
            "RESEARCH_RESULT_CORRUPT"
        );
        let valid = json!({"schema_version":1,"job_id":"job","revision_id":"revision","generation":2,"qualification":"research_only_unqualified","receipt":{}});
        db.execute(
            "UPDATE research_jobs SET result=?1",
            params![valid.to_string()],
        )
        .unwrap();
        assert_eq!(
            service.research_status("project", "job").unwrap()["result"],
            valid
        );
        let mut scoped = valid.clone();
        scoped["evidence_scope"] = gendesign_artifacts::research_input_scope();
        db.execute(
            "UPDATE research_jobs SET result=?1",
            params![scoped.to_string()],
        )
        .unwrap();
        assert_eq!(
            service.research_status("project", "job").unwrap()["result"],
            scoped
        );
        scoped["evidence_scope"] = json!({"mesh_to_capture":"verified"});
        db.execute(
            "UPDATE research_jobs SET result=?1",
            params![scoped.to_string()],
        )
        .unwrap();
        assert_eq!(
            service.research_status("project", "job").unwrap_err(),
            "RESEARCH_RESULT_CORRUPT"
        );
        scoped["evidence_scope"] = Value::Null;
        db.execute(
            "UPDATE research_jobs SET result=?1",
            params![scoped.to_string()],
        )
        .unwrap();
        assert_eq!(
            service.research_status("project", "job").unwrap_err(),
            "RESEARCH_RESULT_CORRUPT"
        );
        let mut wrong = valid.clone();
        wrong["generation"] = json!(1);
        db.execute(
            "UPDATE research_jobs SET result=?1",
            params![wrong.to_string()],
        )
        .unwrap();
        assert_eq!(
            service.research_status("project", "job").unwrap_err(),
            "RESEARCH_RESULT_CORRUPT"
        );
        db.execute(
            "UPDATE research_jobs SET state='running',result=?1",
            params![valid.to_string()],
        )
        .unwrap();
        assert_eq!(
            service.research_status("project", "job").unwrap_err(),
            "RESEARCH_RESULT_CORRUPT"
        );
    }
    #[test]
    fn research_attempt_history_is_bounded_and_project_scoped() {
        let dir = tempfile::tempdir().unwrap();
        let service = Service::open(dir.path()).unwrap();
        let db = service.db().unwrap();
        db.execute("INSERT INTO research_jobs(id,project,revision,input_digest,state,created) VALUES('job','project','revision','input','queued',0)", []).unwrap();
        for generation in 1..=130 {
            db.execute("INSERT INTO research_attempt_metadata(project,job,generation,timeout_ns) VALUES('project','job',?1,100)", params![generation]).unwrap();
        }
        // Simulate a catalog created before resource-request metadata existed.
        db.execute("DROP TABLE research_attempt_resource_request", [])
            .unwrap();
        db.execute("DROP TABLE research_attempt_extra_limit_request", [])
            .unwrap();
        db.execute("DROP TABLE research_attempt_limit_observation", [])
            .unwrap();
        db.execute("DROP TABLE surface_pair_records", []).unwrap();
        drop(db);
        let reopened = Service::open(dir.path()).unwrap();
        let table_exists: bool = reopened.db().unwrap().query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='surface_pair_records')",[],|r|r.get(0)).unwrap();
        assert!(table_exists);
        let history = reopened.research_attempt_history("project", "job").unwrap();
        assert_eq!(history["truncated"], true);
        assert_eq!(history["attempts"].as_array().unwrap().len(), 128);
        assert_eq!(history["attempts"][0]["generation"], 130);
        assert!(history["attempts"][0]["virtual_limit_request_status"].is_null());
        assert!(history["attempts"][0]["cpu_limit_request_status"].is_null());
        assert!(history["attempts"][0]["file_limit_request_status"].is_null());
        assert!(history["attempts"][0]["launcher_configured"].is_null());
        assert!(history["attempts"][0]["limit_observation"].is_null());
        assert_eq!(history["attempts"][127]["generation"], 3);
        assert!(service.research_attempt_history("other", "job").is_err());
    }
    #[test]
    fn surface_pair_catalog_records_reject_updates() {
        let dir = tempfile::tempdir().unwrap();
        let service = Service::open(dir.path()).unwrap();
        let db = service.db().unwrap();
        db.execute("INSERT INTO surface_pair_records(project,revision,digest,created) VALUES('p','r','d',1)",[]).unwrap();
        assert!(
            db.execute(
                "UPDATE surface_pair_records SET digest='other' WHERE project='p'",
                []
            )
            .is_err()
        );
    }
    #[cfg(feature = "exact-jacobian")]
    #[test]
    fn stored_exact_jacobian_checks_identity_and_refuses_tetra() {
        let dir = tempfile::tempdir().unwrap();
        let service = Service::open(dir.path()).unwrap();
        let revision = capture(&service, fixture());
        let project = &revision.study.project_id;
        let material = json!({"young_moduli_pa":[1e9,1e9,1e9],"shear_moduli_pa":[4e8,4e8,4e8],
            "poisson_ratios":[0.2,0.2,0.2],"material_to_part":[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]});
        let envelope = |case: Value| {
            canonical(&json!({"schema_version":1,"revision_id":revision.revision_id,
            "source_surface_sha256":revision.surface.digest,"process_sha256":digest(&canonical(&revision.study.process_profile).unwrap()),
            "experimental_unqualified":true,"case":case})).unwrap()
        };
        let hex = json!({"mesh":{"nodes_m":[[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[0.,0.,1.],[1.,0.,1.],[1.,1.,1.],[0.,1.,1.]],
            "cells":[[0,1,2,3,4,5,6,7]]},"material":material,"constraints":[],"forces":[]});
        let job = service
            .research_submit(project, &revision.revision_id, &envelope(hex.clone()))
            .unwrap();
        let report = service.research_exact_jacobian(project, &job).unwrap();
        assert_eq!(report["result"]["strictly_positive_cells"], 1);
        assert_eq!(report["analysis_admitted"], false);
        let request = |project_id: String, tolerance_m: f64| Request::ResearchScreenJobMesh {
            project_id,
            job_id: job.clone(),
            tolerance_m,
        };
        let screened = service.handle(request(project.clone(), 1e-9)).unwrap();
        assert_eq!(screened["screen_passed"], true);
        assert_eq!(screened["analysis_admitted"], false);
        assert_eq!(screened["job_state_observed"], "queued");
        assert_eq!(screened["job_id"], job);
        assert_eq!(screened["revision_id"], revision.revision_id);
        assert_eq!(
            screened["input_sha256"],
            service.research_status(project, &job).unwrap()["input_sha256"]
        );
        assert_eq!(screened["mesh_sha256"], report["mesh_sha256"]);
        assert_eq!(screened["mesh_bytes_sha256"], report["mesh_sha256"]);
        assert_eq!(
            service.handle(request(project.clone(), 1.01)).unwrap()["screen_passed"],
            false
        );
        assert!(service.handle(request(project.clone(), 0.)).is_err());
        assert!(service.handle(request(id(), 1e-9)).is_err());
        let multi=canonical(&json!({"schema_version":1,"revision_id":revision.revision_id,"source_surface_sha256":revision.surface.digest,
            "process_sha256":digest(&canonical(&revision.study.process_profile).unwrap()),"experimental_unqualified":true,
            "study":{"schema_version":1,"mesh":hex["mesh"],"material":hex["material"],"cases":[{"name":"case","constraints":[],"forces":[]}]}})).unwrap();
        let mut policy_input: Value = serde_json::from_slice(&multi).unwrap();
        policy_input["mesh_screen_policy"] =
            json!({"schema_version":1,"near_node_tolerance_m":1e-9});
        let policy_bytes = canonical(&policy_input).unwrap();
        let (policy_job, _) = service
            .research_submit_multi_idempotent(
                project,
                &revision.revision_id,
                "mesh-policy",
                &policy_bytes,
            )
            .unwrap();
        assert_eq!(
            service
                .research_submit_multi_idempotent(
                    project,
                    &revision.revision_id,
                    "mesh-policy",
                    &policy_bytes
                )
                .unwrap()
                .0,
            policy_job
        );
        policy_input["mesh_screen_policy"]["near_node_tolerance_m"] = json!(1e-8);
        assert_eq!(
            service
                .research_submit_multi_idempotent(
                    project,
                    &revision.revision_id,
                    "mesh-policy",
                    &canonical(&policy_input).unwrap()
                )
                .unwrap_err(),
            "RESEARCH_IDEMPOTENCY_CONFLICT"
        );
        policy_input["mesh_screen_policy"]["near_node_tolerance_m"] = json!(1.01);
        let rejected = canonical(&policy_input).unwrap();
        assert_eq!(
            service
                .research_submit_multi(project, &revision.revision_id, &rejected)
                .unwrap_err(),
            "RESEARCH_MESH_POLICY_NEAR_NODES_FOUND"
        );
        assert_eq!(
            gendesign_artifacts::research_multicase::verify(
                dir.path(),
                &rejected,
                &digest(&rejected)
            )
            .unwrap_err(),
            "RESEARCH_MESH_POLICY_NEAR_NODES_FOUND"
        );
        policy_input["mesh_screen_policy"] = json!({"schema_version":1,"near_node_tolerance_m":1e-9,"require_cell_injectivity":true});
        let injectivity_policy = canonical(&policy_input).unwrap();
        assert!(
            service
                .research_submit_multi(project, &revision.revision_id, &injectivity_policy)
                .is_ok()
        );
        let mut folded = policy_input.clone();
        for point in folded["study"]["mesh"]["nodes_m"].as_array_mut().unwrap() {
            point[2] = json!(point[2].as_f64().unwrap() * (2.0 - 3.0 * point[0].as_f64().unwrap()));
        }
        let folded = canonical(&folded).unwrap();
        assert_eq!(
            service
                .research_submit_multi(project, &revision.revision_id, &folded)
                .unwrap_err(),
            "RESEARCH_MESH_POLICY_CELL_INJECTIVITY_INCONCLUSIVE"
        );
        assert_eq!(
            gendesign_artifacts::research_multicase::verify(dir.path(), &folded, &digest(&folded))
                .unwrap_err(),
            "RESEARCH_MESH_POLICY_CELL_INJECTIVITY_INCONCLUSIVE"
        );
        policy_input["mesh_screen_policy"] = json!({"schema_version":1,"near_node_tolerance_m":1e-9,"require_rectilinear_partition":true});
        let strict = canonical(&policy_input).unwrap();
        assert!(
            service
                .research_submit_multi(project, &revision.revision_id, &strict)
                .is_ok()
        );
        for point in policy_input["study"]["mesh"]["nodes_m"]
            .as_array_mut()
            .unwrap()
        {
            point[0] = json!(point[0].as_f64().unwrap() + 0.25 * point[2].as_f64().unwrap());
        }
        let sheared = canonical(&policy_input).unwrap();
        assert_eq!(
            service
                .research_submit_multi(project, &revision.revision_id, &sheared)
                .unwrap_err(),
            "RESEARCH_MESH_POLICY_RECTILINEAR_FAILED"
        );
        assert_eq!(
            gendesign_artifacts::research_multicase::verify(
                dir.path(),
                &sheared,
                &digest(&sheared)
            )
            .unwrap_err(),
            "RESEARCH_MESH_POLICY_RECTILINEAR_FAILED"
        );
        for invalid in [
            json!(null),
            json!({"schema_version":1,"near_node_tolerance_m":0}),
            json!({"schema_version":2,"near_node_tolerance_m":1e-9}),
            json!({"schema_version":1,"near_node_tolerance_m":1e-9,"extra":true}),
        ] {
            policy_input["mesh_screen_policy"] = invalid;
            assert!(
                service
                    .research_submit_multi(
                        project,
                        &revision.revision_id,
                        &canonical(&policy_input).unwrap()
                    )
                    .is_err()
            );
        }
        let multi_job = service
            .research_submit_multi(project, &revision.revision_id, &multi)
            .unwrap();
        let multi_screen = service
            .handle(Request::ResearchScreenJobMesh {
                project_id: project.clone(),
                job_id: multi_job.clone(),
                tolerance_m: 1e-9,
            })
            .unwrap();
        assert_eq!(multi_screen["screen_passed"], true);
        assert_eq!(multi_screen["job_id"], multi_job);
        assert_eq!(multi_screen["mesh_sha256"], report["mesh_sha256"]);
        assert!(service.research_exact_jacobian(&id(), &job).is_err());
        let tetra = json!({"mesh":{"nodes_m":[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]],"cells":[[0,1,2,3]]},
            "material":material,"constraints":[],"forces":[]});
        let tetra_job = service
            .research_submit(project, &revision.revision_id, &envelope(tetra))
            .unwrap();
        assert_eq!(
            service
                .research_exact_jacobian(project, &tetra_job)
                .unwrap_err(),
            "EXACT_JACOBIAN_HEX_REQUIRED"
        );
        assert!(
            service
                .handle(Request::ResearchScreenJobMesh {
                    project_id: project.clone(),
                    job_id: tetra_job,
                    tolerance_m: 1e-9
                })
                .is_err()
        );
        let status = service.research_status(project, &job).unwrap();
        let hash = status["input_sha256"].as_str().unwrap();
        std::fs::write(service.store.path(hash).unwrap(), b"corrupt").unwrap();
        assert!(service.research_exact_jacobian(project, &job).is_err());
        assert!(service.handle(request(project.clone(), 1e-9)).is_err());
    }

    fn submit(s: &Service, r: &Revision, key: &str) -> String {
        s.handle(Request::Submit {
            project_id: r.study.project_id.clone(),
            revision_id: r.revision_id.clone(),
            idempotency_key: key.into(),
            delay_ms: 100,
        })
        .unwrap()["job_id"]
            .as_str()
            .unwrap()
            .into()
    }
    #[test]
    fn calibration_records_are_project_scoped_immutable_and_checked() {
        use gendesign_contracts::calibration::{
            CalibrationDataset, CalibrationSpecimen, MeasurementOrigin,
        };
        let dir = tempfile::tempdir().unwrap();
        let service = Service::open(dir.path()).unwrap();
        let mut capture_input = fixture();
        capture_input.study.material_card = Some(
            json!({"schema_version":1,"family":"polymer","sources":[{"id":"synthetic"}],"properties":[{"source_id":"synthetic","data":{"kind":"elasticity","model":{"symmetry":"isotropic","young_modulus_pa":2000000000.0,"poisson_ratio":0.25}}}]}),
        );
        capture_input.source.bytes =
            canonical(&json!({"format":"solidcraft/38","gendesign_study":capture_input.study}))
                .unwrap();
        let revision = capture(&service, capture_input);
        let project = revision.study.project_id.clone();
        let process = canonical(&revision.study.process_profile).unwrap();
        let raw = b"synthetic test raw, not measurements\n";
        let metadata = b"specimen_id,test_status\nfixture,measured\n";
        let mapping = br#"{"fixture":"synthetic"}"#;
        let specimen = CalibrationSpecimen {
            schema_version: 1,
            specimen_id: id(),
            process_sha256: digest(&process),
            measurement: Artifact {
                digest: digest(raw),
                role: "raw_measurements".into(),
                media_type: "text/csv".into(),
                bytes: raw.len() as u64,
            },
            origin: MeasurementOrigin::ConvertedMeasurementFile,
            original_sha256: None,
            source_title: "synthetic test".into(),
            source_reference: None,
            source_license: None,
            test_method: "test only".into(),
            dimensions_m: None,
            mass_kg: None,
            specimen_to_material: None,
            specimen_age_s: None,
            test_temperature_k: Some(293.15),
            relative_humidity_fraction: None,
            strain_rate_per_s: None,
            force_uncertainty_n: None,
            displacement_uncertainty_m: None,
            instrument_description: None,
            conditioning_description: None,
            known_issues: vec![],
        };
        let dataset = CalibrationDataset {
            schema_version: 1,
            dataset_id: id(),
            process: Artifact {
                digest: digest(&process),
                role: "process_profile".into(),
                media_type: "application/json".into(),
                bytes: process.len() as u64,
            },
            mapping_scheme: None,
            additional_streams: vec![],
            supporting_documents: vec![
                Artifact {
                    digest: digest(metadata),
                    role: "specimen_metadata_csv".into(),
                    media_type: "text/csv".into(),
                    bytes: metadata.len() as u64,
                },
                Artifact {
                    digest: digest(mapping),
                    role: "specimen_label_mapping".into(),
                    media_type: "application/json".into(),
                    bytes: mapping.len() as u64,
                },
            ],
            specimens: vec![specimen],
        };
        let invalid = std::collections::BTreeMap::from([(digest(raw), b"bad bytes".to_vec())]);
        assert!(
            service
                .calibration_register(&project, &revision.revision_id, &dataset, &invalid)
                .is_err()
        );
        assert!(
            service
                .handle(Request::Artifact {
                    project_id: project.clone(),
                    digest: digest(raw)
                })
                .is_err()
        );
        let input = std::collections::BTreeMap::from([
            (digest(raw), raw.to_vec()),
            (digest(metadata), metadata.to_vec()),
            (digest(mapping), mapping.to_vec()),
        ]);
        let mut missing = input.clone();
        missing.remove(&digest(mapping));
        assert!(
            service
                .calibration_register(&project, &revision.revision_id, &dataset, &missing)
                .is_err()
        );
        let request = Request::CalibrationRegister {
            project_id: project.clone(),
            revision_id: revision.revision_id.clone(),
            dataset: Box::new(dataset.clone()),
            raw: input.clone(),
        };
        let bytes = serde_json::to_vec(&request).unwrap();
        let decoded: Request = serde_json::from_slice(&bytes).unwrap();
        let result = service.handle(decoded).unwrap();
        assert_eq!(result["calibration_ready"], false);
        assert_eq!(result["status"], "recorded_unverified");
        let claim = gendesign_contracts::calibration::ClaimedCalibrationEnvelope {
            raw_sha256: digest(raw),
            temperature_min_k: 290.0,
            temperature_max_k: 300.0,
            max_load_duration_s: 2.0,
            inferred_constants: vec![],
        };
        let screen = |project_id: String, revision_id: String, claim| {
            Request::AnalysisCalibrationPreflight {
                project_id,
                revision_id,
                dataset_id: dataset.dataset_id.clone(),
                material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                claimed_envelope: claim,
            }
        };
        let encoded = serde_json::to_vec(&screen(
            project.clone(),
            revision.revision_id.clone(),
            claim.clone(),
        ))
        .unwrap();
        let report = service
            .handle(serde_json::from_slice(&encoded).unwrap())
            .unwrap();
        assert_eq!(
            report["assessment"]["calibration_applicability"],
            "provisional"
        );
        assert_eq!(report["admitted"], false);
        assert_eq!(
            report["measurement_context"]["temperature_counts"]["inside_caller_claim"],
            1
        );
        assert_eq!(
            report["measurement_context"]["specimens"][0]["reported_test_temperature_k"],
            293.15
        );
        assert!(
            report["measurement_context"]["specimens"][0]["missing_evidence"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "specimen_axes_unknown")
        );
        let mut ambiguous_constants = claim.clone();
        ambiguous_constants.inferred_constants = vec!["G12".into(), "G12".into()];
        assert_eq!(
            service
                .handle(screen(
                    project.clone(),
                    revision.revision_id.clone(),
                    ambiguous_constants
                ))
                .unwrap_err(),
            "CALIBRATION_RECORD_INVALID"
        );
        let mut outside_duration = claim.clone();
        outside_duration.max_load_duration_s = 0.5;
        let duration_report = service
            .handle(screen(
                project.clone(),
                revision.revision_id.clone(),
                outside_duration,
            ))
            .unwrap();
        assert_eq!(
            duration_report["assessment"]["calibration_applicability"],
            "outside_envelope"
        );
        assert_eq!(duration_report["admitted"], false);
        assert!(
            duration_report["assessment"]["reasons"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "conditions_outside_caller_claimed_envelope")
        );
        assert_eq!(report["project_id"], project);
        assert_eq!(
            report["dataset_sha256"],
            result["receipt"]["dataset"]["digest"]
        );
        assert_eq!(
            report["material_card_sha256"],
            digest(&canonical(revision.study.material_card.as_ref().unwrap()).unwrap())
        );
        assert_eq!(
            report["claimed_envelope"],
            serde_json::to_value(&claim).unwrap()
        );
        assert_eq!(
            report["service_conditions"]["temperature_k"],
            revision.study.service_temperature_k
        );
        assert_eq!(
            report["service_conditions"]["load_duration_s"],
            revision.study.load_duration_s
        );
        assert_eq!(
            report["envelope_basis"],
            "caller_claim_not_verified_or_derived"
        );
        let mut outside = claim.clone();
        outside.temperature_min_k = 310.;
        outside.temperature_max_k = 320.;
        let report = service
            .handle(screen(
                project.clone(),
                revision.revision_id.clone(),
                outside,
            ))
            .unwrap();
        assert_eq!(
            report["assessment"]["calibration_applicability"],
            "outside_envelope"
        );
        assert_eq!(report["admitted"], false);
        assert_eq!(
            report["measurement_context"]["temperature_counts"]["outside_caller_claim"],
            1
        );
        assert!(
            report["assessment"]["reasons"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "caller_claim_excludes_reported_test_temperature")
        );
        let mut absent = claim.clone();
        absent.raw_sha256 = "0".repeat(64);
        assert!(
            service
                .handle(screen(
                    project.clone(),
                    revision.revision_id.clone(),
                    absent
                ))
                .unwrap_err()
                .contains("CALIBRATION_RAW_NOT_IN_DATASET")
        );
        let mut invalid_claim = claim.clone();
        invalid_claim.temperature_min_k = 400.;
        assert!(
            service
                .handle(screen(
                    project.clone(),
                    revision.revision_id.clone(),
                    invalid_claim
                ))
                .is_err()
        );
        assert!(
            service
                .handle(screen(id(), revision.revision_id.clone(), claim.clone()))
                .is_err()
        );
        let mut other_capture = fixture();
        other_capture.study.project_id = project.clone();
        other_capture.source.bytes =
            canonical(&json!({"format":"solidcraft/38","gendesign_study":other_capture.study}))
                .unwrap();
        let other_revision = capture(&service, other_capture);
        assert!(
            service
                .handle(screen(
                    project.clone(),
                    other_revision.revision_id,
                    claim.clone()
                ))
                .unwrap_err()
                .contains("CALIBRATION_REVISION_MISMATCH")
        );
        assert!(
            service
                .calibration_register(&project, &revision.revision_id, &dataset, &input)
                .is_err()
        );
        let other = id();
        assert!(
            service
                .handle(Request::CalibrationRecord {
                    project_id: other.clone(),
                    dataset_id: dataset.dataset_id.clone()
                })
                .is_err()
        );
        assert!(
            service
                .handle(Request::CalibrationRegister {
                    project_id: other.clone(),
                    revision_id: revision.revision_id.clone(),
                    dataset: Box::new(dataset.clone()),
                    raw: input.clone()
                })
                .is_err()
        );
        assert!(
            service
                .handle(Request::Artifact {
                    project_id: other,
                    digest: digest(raw)
                })
                .is_err()
        );
        assert!(
            service
                .db()
                .unwrap()
                .execute(
                    "UPDATE calibration_datasets SET data='changed' WHERE id=?1",
                    params![dataset.dataset_id]
                )
                .is_err()
        );
        drop(service);
        let reopened = Service::open(dir.path()).unwrap();
        assert_eq!(
            reopened
                .handle(Request::CalibrationRecord {
                    project_id: project.clone(),
                    dataset_id: dataset.dataset_id.clone()
                })
                .unwrap()["calibration_ready"],
            false
        );
        let artifact = reopened
            .handle(Request::Artifact {
                project_id: project.clone(),
                digest: digest(raw),
            })
            .unwrap();
        assert_eq!(
            serde_json::from_value::<Vec<u8>>(artifact["bytes"].clone()).unwrap(),
            raw
        );
        let document = reopened
            .handle(Request::Artifact {
                project_id: project.clone(),
                digest: digest(metadata),
            })
            .unwrap();
        assert_eq!(
            serde_json::from_value::<Vec<u8>>(document["bytes"].clone()).unwrap(),
            metadata
        );
        std::fs::write(reopened.store.path(&digest(mapping)).unwrap(), b"corrupt").unwrap();
        assert!(
            reopened
                .calibration_record(&project, &dataset.dataset_id)
                .is_err()
        );
        std::fs::write(reopened.store.path(&digest(mapping)).unwrap(), mapping).unwrap();
        assert!(
            reopened
                .calibration_record(&project, &dataset.dataset_id)
                .is_ok()
        );
        std::fs::write(reopened.store.path(&digest(raw)).unwrap(), b"corrupted").unwrap();
        assert!(
            reopened
                .handle(screen(project.clone(), revision.revision_id.clone(), claim))
                .is_err()
        );
        assert!(
            reopened
                .calibration_record(&project, &dataset.dataset_id)
                .is_err()
        );
    }

    #[test]
    fn rectilinear_wire_request_is_strict_and_project_scoped() {
        let t = tempfile::tempdir().unwrap();
        let service = Service::open(t.path()).unwrap();
        let revision = capture(&service, fixture());
        let request = Request::ResearchRectilinearFaces {
            project_id: id(),
            revision_id: revision.revision_id.clone(),
            case_name: "fixed".into(),
            mesh: Box::new(gendesign_contracts::ResearchHexMesh {
                nodes_m: vec![],
                cells: vec![],
            }),
        };
        let bytes = serde_json::to_vec(&request).unwrap();
        let decoded: Request = serde_json::from_slice(&bytes).unwrap();
        assert!(service.handle(decoded).is_err());
        let mut wire: Value = serde_json::from_slice(&bytes).unwrap();
        wire["mesh"]["unexpected"] = json!(true);
        assert!(serde_json::from_value::<Request>(wire).is_err());
        assert_eq!(
            service.handle(Request::Capabilities {}).unwrap()["research_rectilinear_faces"],
            "cuboid_only_unqualified"
        );
        let generate = Request::ResearchCuboidMesh {
            project_id: id(),
            revision_id: revision.revision_id.clone(),
            object_id: 2,
            divisions: [1, 1, 1],
        };
        let bytes = serde_json::to_vec(&generate).unwrap();
        assert!(
            service
                .handle(serde_json::from_slice(&bytes).unwrap())
                .is_err()
        );
        let mut wire: Value = serde_json::from_slice(&bytes).unwrap();
        wire["extra"] = json!(true);
        assert!(serde_json::from_value::<Request>(wire).is_err());
        assert_eq!(
            service.handle(Request::Capabilities {}).unwrap()["research_cuboid_mesh"],
            "unqualified_captured_tessellation_only"
        );
        let graded = Request::ResearchCuboidMeshWithFractions {
            project_id: id(),
            revision_id: revision.revision_id.clone(),
            object_id: 2,
            fractions: [vec![0., 0.25, 1.], vec![0., 1.], vec![0., 1.]],
        };
        let encoded = serde_json::to_vec(&graded).unwrap();
        assert!(
            service
                .handle(serde_json::from_slice(&encoded).unwrap())
                .is_err()
        );
        let mut wire: Value = serde_json::from_slice(&encoded).unwrap();
        wire["extra"] = json!(true);
        assert!(serde_json::from_value::<Request>(wire).is_err());
        assert_eq!(
            service.handle(Request::Capabilities {}).unwrap()["research_cuboid_mesh_fractions"],
            "unqualified_captured_tessellation_only"
        );
        let wire = json!({"op":"research_voxel_mesh_indexed","project_id":id(),"revision_id":revision.revision_id,"object_id":2,"max_spacing_m":0.01,"experimental_unqualified":true,"heuristic_index_acknowledged":true});
        let decoded: Request = serde_json::from_value(wire).unwrap();
        assert!(matches!(
            decoded,
            Request::ResearchVoxelMeshIndexed {
                grid_dimensions: None,
                ..
            }
        ));
        assert!(service.handle(decoded).is_err());
    }
    #[test]
    fn analysis_preflight_never_admits_unqualified_inputs() {
        let t = tempfile::tempdir().unwrap();
        let s = Service::open(t.path()).unwrap();
        let r = capture(&s, fixture());
        let request =
            |project_id: String, material_to_part: [[f64; 3]; 3]| Request::AnalysisPreflight {
                project_id,
                revision_id: r.revision_id.clone(),
                material_to_part,
            };
        let frame = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
        let report = s
            .handle(request(r.study.project_id.clone(), frame))
            .unwrap();
        assert_eq!(
            s.handle(Request::Capabilities {}).unwrap()["research_surface_pairs"],
            cfg!(feature = "exact-jacobian")
        );
        assert_eq!(report["admitted"], false);
        assert_eq!(report["analysis_available"], false);
        assert_eq!(
            report["surface_pair_diagnostic_available"],
            cfg!(feature = "exact-jacobian")
        );
        assert_eq!(report["face_map_area_status"], "approximate_unqualified");
        let blockers = report["blockers"].as_array().unwrap();
        assert!(blockers.iter().any(|b| b == "MATERIAL_MISSING"));
        assert!(blockers.iter().any(|b| b == "SURFACE_INSPECTION_FAILED"));
        assert!(blockers.iter().any(|b| b == "BACKEND_NOT_QUALIFIED"));
        assert!(s.handle(request(id(), frame)).is_err());
        assert!(
            s.handle(request(
                r.study.project_id.clone(),
                [[-1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]
            ))
            .is_err()
        );
    }
    #[cfg(not(feature = "exact-jacobian"))]
    #[test]
    fn surface_pair_protocol_refuses_when_feature_disabled() {
        let t = tempfile::tempdir().unwrap();
        let s = Service::open(t.path()).unwrap();
        let r = capture(&s, fixture());
        let request = Request::ResearchSurfacePairs {
            project_id: r.study.project_id,
            revision_id: r.revision_id,
            object_id: 2,
            work_budget: 100,
        };
        assert_eq!(
            s.handle(request).unwrap_err(),
            "SURFACE_PAIR_FEATURE_DISABLED"
        );
    }
    #[test]
    fn idempotency_and_project_isolation() {
        let t = tempfile::tempdir().unwrap();
        let s = Service::open(t.path()).unwrap();
        let r = capture(&s, fixture());
        let j = submit(&s, &r, "one");
        assert_eq!(submit(&s, &r, "one"), j);
        assert!(
            s.handle(Request::Submit {
                project_id: r.study.project_id.clone(),
                revision_id: r.revision_id.clone(),
                idempotency_key: "one".into(),
                delay_ms: 200
            })
            .unwrap_err()
            .contains("CONFLICT")
        );
        let other = capture(&s, fixture());
        assert_ne!(submit(&s, &other, "one"), j);
        assert!(s.job(&other.study.project_id, &j).is_err());
        assert!(s.revision(&other.study.project_id, &r.revision_id).is_err());
        assert!(
            s.handle(Request::Artifact {
                project_id: other.study.project_id,
                digest: r.face_map.digest
            })
            .is_ok(),
            "identical shared bytes are accessible only after their own project captures them"
        );
        assert!(
            s.handle(Request::Artifact {
                project_id: id(),
                digest: r.source.digest
            })
            .is_err()
        );
    }
    #[test]
    fn cancel_and_expired_generations_cannot_publish() {
        let t = tempfile::tempdir().unwrap();
        let s = Service::open(t.path()).unwrap();
        let r = capture(&s, fixture());
        let p = &r.study.project_id;
        let j = submit(&s, &r, "one");
        let (_, _, generation, _, _) = s.claim().unwrap().unwrap();
        s.handle(Request::Cancel {
            project_id: p.clone(),
            job_id: j.clone(),
        })
        .unwrap();
        assert!(
            s.publish(
                p,
                &j,
                generation,
                &r,
                &s.store.read(&r.surface.digest).unwrap()
            )
            .is_err()
        );
        s.finish(p, &j, generation, Err("stopped".into())).unwrap();
        assert_eq!(s.job(p, &j).unwrap()["state"], "cancelled");
        let j = submit(&s, &r, "two");
        let (_, _, old, _, _) = s.claim().unwrap().unwrap();
        s.recover().unwrap();
        assert_eq!(s.job(p, &j).unwrap()["state"], "interrupted");
        assert!(
            s.publish(p, &j, old, &r, &s.store.read(&r.surface.digest).unwrap())
                .is_err()
        );
        s.handle(Request::Retry {
            project_id: p.clone(),
            job_id: j.clone(),
        })
        .unwrap();
        let (_, _, new, _, _) = s.claim().unwrap().unwrap();
        assert!(new > old);
        assert!(
            s.publish(p, &j, old, &r, &s.store.read(&r.surface.digest).unwrap())
                .is_err()
        );
        let c = s
            .publish(p, &j, new, &r, &s.store.read(&r.surface.digest).unwrap())
            .unwrap();
        assert_eq!(c.evidence.numerical, "not_run");
        assert_eq!(s.job(p, &j).unwrap()["state"], "completed");
        assert!(
            s.publish(p, &j, new, &r, &s.store.read(&r.surface.digest).unwrap())
                .is_err()
        );
        assert_eq!(
            s.handle(Request::Cancel {
                project_id: p.clone(),
                job_id: j
            })
            .unwrap()["state"],
            "completed"
        );
    }
    #[test]
    fn capture_export_and_corruption_are_exact() {
        let t = tempfile::tempdir().unwrap();
        let s = Service::open(t.path()).unwrap();
        let original = fixture();
        let r = capture(&s, original.clone());
        let j = submit(&s, &r, "one");
        let (_, _, generation, _, _) = s.claim().unwrap().unwrap();
        assert!(
            s.publish(&r.study.project_id, &j, generation, &r, b"different output")
                .is_err()
        );
        let mut forged = r.clone();
        forged.study.title = "changed".into();
        assert!(
            s.publish(
                &r.study.project_id,
                &j,
                generation,
                &forged,
                &s.store.read(&r.surface.digest).unwrap()
            )
            .is_err()
        );
        let candidate = s
            .publish(
                &r.study.project_id,
                &j,
                generation,
                &r,
                &s.store.read(&r.surface.digest).unwrap(),
            )
            .unwrap();
        let mut later = original;
        later.study.title = "Later edited study".into();
        let mut native: Value = serde_json::from_slice(&later.source.bytes).unwrap();
        native["gendesign_study"] = json!(later.study);
        later.source.bytes = canonical(&native).unwrap();
        let later = capture(&s, later);
        assert_ne!(later.revision_id, r.revision_id);
        let bundle = s
            .handle(Request::Export {
                project_id: r.study.project_id.clone(),
                candidate_id: candidate.candidate_id.clone(),
            })
            .unwrap();
        assert_eq!(
            bundle["revision"]["study"]["title"],
            "Original synthetic fixture"
        );
        assert_eq!(bundle["candidate"]["candidate_id"], candidate.candidate_id);
        assert_eq!(bundle["candidate"]["geometry"]["digest"], r.surface.digest);
        let events = s
            .handle(Request::Events {
                project_id: r.study.project_id.clone(),
                job_id: j.clone(),
                after: 0,
            })
            .unwrap();
        let cursor = events["cursor"].as_u64().unwrap();
        assert!(cursor > 0);
        assert_eq!(
            s.handle(Request::Events {
                project_id: r.study.project_id.clone(),
                job_id: j,
                after: cursor
            })
            .unwrap()["events"],
            json!([])
        );
        fs::write(s.store.path(&r.surface.digest).unwrap(), b"corrupt").unwrap();
        assert!(
            s.handle(Request::Preflight {
                project_id: r.study.project_id,
                revision_id: r.revision_id
            })
            .is_err()
        );
    }
    #[test]
    fn capture_rejects_unverified_regions_and_future_schema() {
        let t = tempfile::tempdir().unwrap();
        let s = Service::open(t.path()).unwrap();
        let mut c = fixture();
        c.face_map["bindings"][0]["exact"] = json!(false);
        assert!(s.capture(c).is_err());
        let mut c = fixture();
        c.study.schema_version = 2;
        assert!(s.capture(c).is_err());
        let mut c = fixture();
        c.source_to_analysis_scale = 1.;
        assert!(s.capture(c).is_err());
    }
    #[test]
    fn saved_analysis_selection_is_metadata_and_cannot_hide_geometry_or_cross_study() {
        let dir = tempfile::tempdir().unwrap();
        let service = Service::open(dir.path()).unwrap();
        let mut c = fixture();
        let selected = gendesign_contracts::analysis_selection::AnalysisSelection {
            schema_version: 1,
            project_id: c.study.project_id.clone(),
            study_id: c.study.study_id.clone(),
            run_id: id(),
            request_sha256: "a".repeat(64),
        };
        let mut source: Value = serde_json::from_slice(&c.source.bytes).unwrap();
        source["gendesign_analysis"] = serde_json::to_value(&selected).unwrap();
        c.source.bytes = canonical(&source).unwrap();
        let revision = capture(&service, c.clone());
        assert_eq!(revision.geometry_fingerprint, c.geometry_fingerprint);
        source["gendesign_analysis"]["study_id"] = json!(id());
        c.source.bytes = canonical(&source).unwrap();
        assert_eq!(
            service.capture(c.clone()).unwrap_err(),
            "SOURCE_ANALYSIS_SELECTION_SCOPE_INVALID"
        );
        source["gendesign_analysis"] = serde_json::to_value(&selected).unwrap();
        source["gendesign_analysis"]["hidden_geometry"] = json!({"vertices":[1,2,3]});
        c.source.bytes = canonical(&source).unwrap();
        assert!(service.capture(c.clone()).is_err());
        source.as_object_mut().unwrap().remove("gendesign_analysis");
        source["nested"] = json!({"gendesign_analysis":selected});
        c.source.bytes = canonical(&source).unwrap();
        assert_eq!(
            service.capture(c).unwrap_err(),
            "SOURCE_FINGERPRINT_MISMATCH"
        );
    }
}
