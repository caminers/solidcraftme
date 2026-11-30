//! Stage 3 generation jobs (M4). A generation job is an ordinary `jobs` row
//! plus its request; the queue runs it with the one-shot worker
//! (`gendesign generation-worker`), which runs the whole optimization in one
//! process. Cancel asks the worker to stop at the next iteration (it keeps a
//! checkpoint); `GenerationResume` requeues it to continue from there.
use super::*;
use gendesign_contracts::generation::{
    BodySource, GENERATION_BACKEND, GenerationGoverning, GenerationLimits, GenerationOutcome,
    GenerationRequest,
};

/// Worker exit code for a run stopped with a checkpoint (`worker::EXIT_STOPPED`).
const EXIT_STOPPED: i32 = 3;
/// How long a stop request may take before the worker is killed.
const STOP_GRACE: Duration = Duration::from_secs(120);

pub(crate) fn initialize(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS generation_jobs(job TEXT PRIMARY KEY,project TEXT NOT NULL,request TEXT NOT NULL,limits TEXT NOT NULL,resume INTEGER NOT NULL DEFAULT 0);",
    )
    .map_err(err)
}

pub(crate) struct GenerationJob {
    pub request: GenerationRequest,
    pub limits: GenerationLimits,
    pub resume: bool,
}

impl Service {
    pub(crate) fn generation_job(&self, project: &str, job: &str) -> Result<Option<GenerationJob>> {
        let row: Option<(String, String, bool)> = self
            .db()?
            .query_row(
                "SELECT request,limits,resume FROM generation_jobs WHERE project=?1 AND job=?2",
                params![project, job],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(err)?;
        row.map(|(request, limits, resume)| {
            Ok(GenerationJob {
                request: serde_json::from_str(&request).map_err(err)?,
                limits: serde_json::from_str(&limits).map_err(err)?,
                resume,
            })
        })
        .transpose()
    }

    pub(crate) fn generation_dir(&self, job: &str) -> PathBuf {
        self.root.join("generations").join(job)
    }

    pub(crate) fn generation_submit(
        &self,
        project: &str,
        revision_id: &str,
        key: &str,
        request: GenerationRequest,
        limits: Option<GenerationLimits>,
    ) -> Result<Value> {
        if key.is_empty() || key.len() > 128 {
            return Err("SUBMISSION_INVALID".into());
        }
        request.validate()?;
        let limits = limits.unwrap_or_default();
        limits.validate()?;
        let r = self.revision(project, revision_id)?;
        self.check_inputs(&r)?;
        // Captured bodies must name objects of this capture.
        let face_map: Value =
            serde_json::from_slice(&self.store.read(&r.face_map.digest)?).map_err(err)?;
        let objects: std::collections::BTreeSet<u64> = face_map["bindings"]
            .as_array()
            .map(|b| b.iter().filter_map(|b| b["object_id"].as_u64()).collect())
            .unwrap_or_default();
        for b in &request.bodies {
            if let BodySource::Captured { object_id } = b.source
                && !objects.contains(&object_id)
            {
                return Err(format!(
                    "GENERATION_BODY_NOT_CAPTURED: {} (object {object_id})",
                    b.name
                ));
            }
        }
        let input = digest(&canonical(
            &json!({"revision_id":revision_id,"backend":GENERATION_BACKEND,"request":request,"limits":limits}),
        )?);
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let old: Option<(String, String)> = tx
            .query_row(
                "SELECT id,input FROM jobs WHERE project=?1 AND key=?2",
                params![project, key],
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
        tx.execute("INSERT INTO jobs(id,project,study,revision,key,input,state,delay_ms,created) VALUES(?1,?2,?3,?4,?5,?6,'queued',0,?7)",params![job,project,r.study.study_id,revision_id,key,input,now()]).map_err(err)?;
        tx.execute(
            "INSERT INTO generation_jobs(job,project,request,limits,resume) VALUES(?1,?2,?3,?4,0)",
            params![
                job,
                project,
                String::from_utf8(canonical(&request)?).map_err(err)?,
                String::from_utf8(canonical(&limits)?).map_err(err)?
            ],
        )
        .map_err(err)?;
        Self::event(
            &tx,
            project,
            &job,
            json!({"state":"queued","generation":0,"backend":GENERATION_BACKEND}),
        )?;
        tx.commit().map_err(err)?;
        Ok(
            json!({"job_id":job,"deduplicated":false,"backend":GENERATION_BACKEND,"limits":limits,"cpu_seconds":limits.cpu_seconds()}),
        )
    }

    pub(crate) fn generation_resume(&self, project: &str, job: &str) -> Result<Value> {
        if self.generation_job(project, job)?.is_none() {
            return Err("GENERATION_JOB_NOT_FOUND".into());
        }
        if !self
            .generation_dir(job)
            .join("work/resume/resume.json")
            .is_file()
        {
            return Err("GENERATION_RESUME_UNAVAILABLE: no checkpoint".into());
        }
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let changed = tx.execute("UPDATE jobs SET state='queued',error=NULL WHERE project=?1 AND id=?2 AND state IN ('cancelled','interrupted','failed')",params![project,job]).map_err(err)?;
        if changed == 0 {
            return Err("JOB_NOT_RESUMABLE".into());
        }
        tx.execute(
            "UPDATE generation_jobs SET resume=1 WHERE project=?1 AND job=?2",
            params![project, job],
        )
        .map_err(err)?;
        Self::event(&tx, project, job, json!({"state":"queued","resume":true}))?;
        tx.commit().map_err(err)?;
        self.job(project, job)
    }

    pub(crate) fn generation_progress(&self, project: &str, job: &str) -> Result<Value> {
        let status = self.job(project, job)?;
        if self.generation_job(project, job)?.is_none() {
            return Err("GENERATION_JOB_NOT_FOUND".into());
        }
        let work = self.generation_dir(job).join("work");
        let read = |name: &str| -> Value {
            fs::read(work.join(name))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or(Value::Null)
        };
        let mut previews: Vec<String> = fs::read_dir(work.join("previews"))
            .map(|d| {
                d.flatten()
                    .filter_map(|e| e.file_name().into_string().ok())
                    .filter(|n| n.starts_with("preview-") && n.ends_with(".3mf"))
                    .collect()
            })
            .unwrap_or_default();
        previews.sort();
        Ok(
            json!({"job":status,"progress":read("progress.json"),"worker_status":read("status.json"),
            "checkpoint":read("resume/resume.json"),"previews":previews,"work_dir":work,
            "objective_history":objective_history(&work.join("history.jsonl"))}),
        )
    }

    fn set_resume_flag(&self, job: &str, value: bool) -> Result<()> {
        self.db()?
            .execute(
                "UPDATE generation_jobs SET resume=?1 WHERE job=?2",
                params![value, job],
            )
            .map(|_| ())
            .map_err(err)
    }

    /// Run one claimed generation job to a terminal state.
    pub(crate) fn run_generation(
        &self,
        executable: &Path,
        project: &str,
        job: &str,
        generation: u64,
        revision: &Revision,
        spec: GenerationJob,
    ) -> Result<()> {
        self.check_inputs(revision)?;
        let work = self.generation_dir(job).join("work");
        fs::create_dir_all(&work).map_err(err)?;
        let _ = fs::remove_file(work.join("cancel"));
        fs::write(
            work.join("capture.3mf"),
            self.store.read(&revision.surface.digest)?,
        )
        .map_err(err)?;
        fs::write(
            work.join("job.json"),
            canonical(
                &json!({"request":spec.request,"threads":spec.limits.threads,"resume":spec.resume}),
            )?,
        )
        .map_err(err)?;
        // A resume is used once; a later retry starts clean unless resumed again.
        self.set_resume_flag(job, false)?;
        let stderr =
            fs::File::create(work.join(format!("worker-{generation}.stderr"))).map_err(err)?;
        let mut child = Command::new(executable)
            .arg("generation-worker")
            .arg(&work)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr)
            .spawn()
            .map_err(err)?;
        let limits = match apply_child_limits(child.id(), &spec.limits) {
            Ok(v) => v,
            Err(e) => {
                // Never run a worker without its limits.
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("GENERATION_LIMITS_NOT_APPLIED: {e}"));
            }
        };
        Self::event(
            &self.db()?,
            project,
            job,
            json!({"worker_pid":child.id(),"generation":generation,"phase":"generate","resume":spec.resume,"limits":limits}),
        )?;
        let started = std::time::Instant::now();
        let wall = Duration::from_secs(spec.limits.wall_s);
        let mut stop_requested: Option<(std::time::Instant, &str)> = None;
        let exit = loop {
            if let Some(exit) = child.try_wait().map_err(err)? {
                break exit;
            }
            let status = self.job(project, job)?;
            let reason = if status["generation"].as_u64() != Some(generation) {
                Some("stale")
            } else if status["state"] == "cancelling" {
                Some("cancelled")
            } else if started.elapsed() > wall {
                Some("wall_limit")
            } else {
                None
            };
            match (reason, stop_requested) {
                (Some(r), None) => {
                    fs::write(work.join("cancel"), r).map_err(err)?;
                    stop_requested = Some((std::time::Instant::now(), r));
                }
                (_, Some((at, _))) if at.elapsed() > STOP_GRACE => {
                    let _ = child.kill();
                    break child.wait().map_err(err)?;
                }
                _ => {}
            }
            thread::sleep(Duration::from_millis(100));
        };
        let worker_status: Value = fs::read(work.join("status.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(Value::Null);
        match (stop_requested.map(|s| s.1), exit.code()) {
            (Some("stale"), _) => return Err("CANCELLED_OR_STALE".into()),
            (Some("cancelled"), _) => {
                return Err(
                    "GENERATION_CANCELLED: checkpoint kept; GenerationResume continues".into(),
                );
            }
            (Some(_), _) => {
                return Err(format!(
                    "GENERATION_WALL_LIMIT: stopped after {} s; checkpoint kept, GenerationResume continues",
                    spec.limits.wall_s
                ));
            }
            (None, Some(0)) => {}
            (None, Some(EXIT_STOPPED)) => return Err("GENERATION_STOPPED".into()),
            (None, _) => {
                return Err(format!(
                    "GENERATION_WORKER_FAILED ({exit}): {}",
                    worker_status["error"]
                        .as_str()
                        .unwrap_or("see worker stderr")
                ));
            }
        }
        let out = work.join("out");
        let report_bytes = read_output(&out.join("report.json"))?;
        let report: Value = serde_json::from_slice(&report_bytes).map_err(err)?;
        if !report["part"]["written"].as_bool().unwrap_or(false) || !out.join("part.3mf").is_file()
        {
            let why = report["strength"]["message"]
                .as_str()
                .or_else(|| report["summary"].as_str())
                .unwrap_or("no part written");
            return Err(format!("GENERATION_NO_PART: {why}"));
        }
        // The candidate geometry is imported into the design, so it is the part
        // in the design frame when the worker wrote it; part.stl stays the
        // print file, oriented and placed on the bed.
        let design = work.join("part-design.3mf");
        let source = if design.is_file() {
            design
        } else {
            out.join("part.3mf")
        };
        let geometry = read_output(&source)?;
        let stl = read_output(&out.join("part.stl"))?;
        self.publish_generation(
            project,
            job,
            generation,
            revision,
            &spec.request,
            &geometry,
            &stl,
            &report_bytes,
            &report,
        )?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn publish_generation(
        &self,
        project: &str,
        job: &str,
        generation: u64,
        revision: &Revision,
        request: &GenerationRequest,
        geometry: &[u8],
        stl: &[u8],
        report_bytes: &[u8],
        report: &Value,
    ) -> Result<Candidate> {
        let authoritative = self.revision(project, &revision.revision_id)?;
        if canonical(revision)? != canonical(&authoritative)? {
            return Err("REVISION_MISMATCH".into());
        }
        // A binary STL is 84 + 50 n bytes.
        if stl.len() < 84 || !(stl.len() - 84).is_multiple_of(50) {
            return Err("GENERATION_OUTPUT_INVALID: part.stl".into());
        }
        if !geometry.starts_with(b"PK") {
            return Err("GENERATION_OUTPUT_INVALID: part.3mf".into());
        }
        let artifact = self.store.put("print_mesh", "model/3mf", geometry)?;
        let stl_artifact = self.store.put("print_mesh_stl", "model/stl", stl)?;
        let report_artifact =
            self.store
                .put("generation_report", "application/json", report_bytes)?;
        let strength = &report["strength"];
        let outcome = GenerationOutcome {
            backend: GENERATION_BACKEND.into(),
            request_sha256: digest(&canonical(request)?),
            stl: stl_artifact,
            report: report_artifact,
            strength_verdict: strength["verdict"].as_str().unwrap_or("not_run").into(),
            sf_achieved: strength["sf_achieved"].as_f64(),
            target_sf: strength["target_sf"].as_f64().unwrap_or(f64::NAN),
            mass_g: report["part"]["mass_g"].as_f64(),
            max_displacement_mm: report["cases"]
                .as_array()
                .map(|c| {
                    c.iter()
                        .filter_map(|c| c["max_displacement_mm"].as_f64())
                        .collect()
                })
                .unwrap_or_default(),
            volume_fraction: report["volume_fraction"].as_f64().unwrap_or(f64::NAN),
            iterations: report["iterations"].as_u64().unwrap_or(0),
            qualification: "F0/F1-nominal".into(),
            summary: report["summary"].as_str().unwrap_or_default().into(),
            governing: governing(&strength["analysis"]["governing"]),
            strength_message: strength["message"].as_str().map(str::to_owned),
            warnings: report["warnings"]
                .as_array()
                .map(|w| {
                    w.iter()
                        .filter_map(|w| w.as_str().map(str::to_owned))
                        .take(64)
                        .collect()
                })
                .unwrap_or_default(),
            case_names: report["cases"]
                .as_array()
                .map(|c| {
                    c.iter()
                        .filter(|c| c["max_displacement_mm"].as_f64().is_some())
                        .map(|c| c["name"].as_str().unwrap_or_default().to_owned())
                        .collect()
                })
                .unwrap_or_default(),
            print_time_h: report["part"]["print_time_estimate_h"].as_f64(),
        };
        if !outcome.target_sf.is_finite() || !outcome.volume_fraction.is_finite() {
            return Err("GENERATION_REPORT_INVALID".into());
        }
        let candidate = Candidate {
            schema_version: VERSION,
            candidate_id: id(),
            job_id: job.into(),
            revision_id: revision.revision_id.clone(),
            attempt_generation: generation,
            geometry: artifact,
            profile_digest: digest(&canonical(&revision.study.process_profile)?),
            build_rotation: revision.study.build_rotation,
            evidence: Evidence {
                numerical: "nominal_f0_f1".into(),
                manufacturing: "not_run".into(),
                calibration: "provisional".into(),
                physical: "not_run".into(),
                description: "Stage 3 topology optimization (gendesign-topopt-v1): exact \
                              preserved interfaces, rough nominal strength screen on published \
                              PLA data; not printed or load tested"
                    .into(),
            },
            generation: Some(outcome),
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
        for d in [
            &candidate.geometry.digest,
            &stl_digest(&candidate),
            &report_digest(&candidate),
        ] {
            tx.execute(
                "INSERT OR IGNORE INTO refs VALUES(?1,?2)",
                params![project, d],
            )
            .map_err(err)?;
        }
        Self::event(
            &tx,
            project,
            job,
            json!({"state":"completed","generation":generation,"candidate_id":candidate.candidate_id}),
        )?;
        tx.commit().map_err(err)?;
        Ok(candidate)
    }
}

/// The objective of every history row, at most 200 evenly spaced points, as
/// `[attempt, iteration, objective]`, for a progress graph.
fn objective_history(path: &Path) -> Value {
    let Ok(text) = fs::read_to_string(path) else {
        return json!([]);
    };
    let rows: Vec<Value> = text
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| {
            Some(json!([
                v["attempt"].as_u64()?,
                v["iteration"].as_u64()?,
                v["objective"].as_f64()?
            ]))
        })
        .collect();
    let n = rows.len();
    if n <= 200 {
        return Value::Array(rows);
    }
    Value::Array(
        (0..200)
            .filter_map(|i| rows.get(i * (n - 1) / 199).cloned())
            .collect(),
    )
}

/// The strength check's governing point, when it ran.
fn governing(g: &Value) -> Option<GenerationGoverning> {
    Some(GenerationGoverning {
        case: g["case"].as_str()?.to_owned(),
        supports: g["supports"].as_str().map(str::to_owned),
        mode: g["mode"].as_str().unwrap_or_default().to_owned(),
        sf: g["sf"].as_f64(),
        part_mm: serde_json::from_value(g["location"]["part_mm"].clone()).ok(),
    })
}

fn stl_digest(c: &Candidate) -> String {
    c.generation
        .as_ref()
        .map(|g| g.stl.digest.clone())
        .unwrap_or_default()
}
fn report_digest(c: &Candidate) -> String {
    c.generation
        .as_ref()
        .map(|g| g.report.digest.clone())
        .unwrap_or_default()
}

fn read_output(path: &Path) -> Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("GENERATION_OUTPUT_MISSING {}: {e}", path.display()))?;
    if !meta.is_file() || meta.len() > MAX_ARTIFACT as u64 {
        return Err(format!("GENERATION_OUTPUT_INVALID: {}", path.display()));
    }
    fs::read(path).map_err(err)
}

/// Per-process CPU (threads x wall budget), address-space and file-size
/// limits on the worker, set from the parent right after spawn (the worker
/// runs unlimited for that instant). Not a sandbox; the wall budget is enforced
/// by the queue loop, per worker run. Any limit that cannot be set is an error,
/// and the caller kills the worker.
fn apply_child_limits(pid: u32, limits: &GenerationLimits) -> std::result::Result<Value, String> {
    #[cfg(target_os = "linux")]
    {
        use rustix::process::{Pid, Resource, Rlimit, prlimit};
        let Some(pid) = i32::try_from(pid).ok().and_then(Pid::from_raw) else {
            return Err("PID_INVALID".into());
        };
        let mut applied = serde_json::Map::new();
        for (name, resource, value) in [
            ("cpu_seconds", Resource::Cpu, limits.cpu_seconds()),
            ("virtual_bytes", Resource::As, limits.virtual_bytes),
            ("file_bytes", Resource::Fsize, limits.file_bytes),
        ] {
            let r = prlimit(
                Some(pid),
                resource,
                Rlimit {
                    current: Some(value),
                    maximum: Some(value),
                },
            );
            r.map_err(|e| format!("{name}: {e}"))?;
            applied.insert(name.into(), json!(value));
        }
        applied.insert("wall_s".into(), json!(limits.wall_s));
        Ok(Value::Object(applied))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (pid, limits);
        Err("UNSUPPORTED_PLATFORM: worker limits need Linux".into())
    }
}
