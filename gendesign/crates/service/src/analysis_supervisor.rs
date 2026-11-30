//! Explicit Linux versioned numerical queue and generation-fenced publication.
use super::{
    Result, Service,
    analysis_execution::{AnalysisLimits, ExecutionRecord, SupervisedCase, SupervisionReceipt},
    analysis_runs::Loaded,
    err, now,
};
use gendesign_contracts::{
    Artifact,
    analysis_contract::{AnalysisEvidence, AnalysisWorkOrder, RunState},
    canonical, digest,
};
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

struct Runtime {
    _lock: std::fs::File,
    worker: crate::worker_image::WorkerImage,
    launcher: crate::worker_image::WorkerImage,
    limits: AnalysisLimits,
}
pub struct AnalysisScheduler {
    stop: Arc<AtomicBool>,
    enabled: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}
impl AnalysisScheduler {
    pub fn stop(mut self) -> Result<()> {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.thread.take() {
            handle.join().map_err(|_| "ANALYSIS_SCHEDULER_PANICKED")?;
        }
        Ok(())
    }
}
impl Drop for AnalysisScheduler {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.enabled.store(false, Ordering::Release);
    }
}
struct Enabled(Arc<AtomicBool>);
impl Drop for Enabled {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
struct Claimed {
    loaded: Loaded,
    plan: ExecutionRecord,
    execution: Artifact,
}
#[cfg(test)]
#[path = "analysis_supervisor_tests.rs"]
mod tests;
impl Service {
    pub fn start_analysis_scheduler(
        &self,
        worker: &Path,
        launcher: &Path,
        limits: AnalysisLimits,
    ) -> Result<AnalysisScheduler> {
        limits.validate()?;
        if !worker.is_absolute() || !launcher.is_absolute() {
            return Err("ANALYSIS_EXECUTABLE_PATH_INVALID".into());
        }
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.root.join("analysis-scheduler.lock"))
            .map_err(err)?;
        lock.try_lock()
            .map_err(|_| "ANALYSIS_SCHEDULER_ALREADY_STARTED")?;
        let runtime = Runtime {
            _lock: lock,
            worker: crate::worker_image::WorkerImage::prepare(worker)?,
            launcher: crate::worker_image::WorkerImage::prepare(launcher)?,
            limits,
        };
        let observation = runtime.worker.observation(Some(&runtime.launcher));
        if observation["status"] != "sealed_elf_snapshot" || !observation["launcher"].is_object() {
            return Err("ANALYSIS_SEALED_LAUNCH_REQUIRED".into());
        }
        self.recover_analysis_runs()?;
        self.analysis_execution
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "ANALYSIS_SCHEDULER_ALREADY_STARTED")?;
        let enabled = Enabled(self.analysis_execution.clone());
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let service = self.clone();
        let handle = thread::Builder::new()
            .name("versioned-analysis".into())
            .spawn(move || {
                let _enabled = enabled;
                while !flag.load(Ordering::Acquire) {
                    match service.analysis_execute_next(&runtime, &flag) {
                        Ok(true) => {}
                        Ok(false) => thread::sleep(Duration::from_millis(25)),
                        Err(error) => {
                            eprintln!("analysis queue stopped: {error}");
                            break;
                        }
                    }
                }
            })
            .map_err(err)?;
        Ok(AnalysisScheduler {
            stop,
            enabled: self.analysis_execution.clone(),
            thread: Some(handle),
        })
    }
    fn analysis_claim(&self, runtime: &Runtime) -> Result<Option<Claimed>> {
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let row: Option<(String, String, u64)> = tx
            .query_row(
                "SELECT project,run_id,generation FROM analysis_queue ORDER BY sequence LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(err)?;
        let Some((project, run_id, generation)) = row else {
            return Ok(None);
        };
        let prior = self.analysis_load(&tx, &project, &run_id)?;
        if prior.run.generation != generation || !matches!(prior.run.state, RunState::Queued) {
            return Err("ANALYSIS_QUEUE_PROJECTION_INVALID".into());
        }
        let order = AnalysisWorkOrder {
            schema_version: 1,
            run_id: run_id.clone(),
            generation,
            request_sha256: prior.run.request_sha256.clone(),
        };
        order.bind_request(&prior.request)?;
        let work_order = self.store.put(
            "analysis_work_order",
            "application/json",
            &canonical(&order)?,
        )?;
        let plan = ExecutionRecord {
            schema_version: 1,
            project_id: project.clone(),
            run_id: run_id.clone(),
            generation,
            request_sha256: prior.run.request_sha256.clone(),
            work_order: work_order.clone(),
            worker_observation: runtime.worker.observation(Some(&runtime.launcher)),
            limits: runtime.limits.clone(),
        };
        let execution = self.store.put(
            "analysis_execution_record",
            "application/json",
            &canonical(&plan)?,
        )?;
        for a in [&work_order, &execution] {
            tx.execute(
                "INSERT OR IGNORE INTO refs(project,digest) VALUES(?1,?2)",
                params![project, a.digest],
            )
            .map_err(err)?;
        }
        let mut next = prior.run.clone();
        next.state = RunState::Running {
            execution: execution.clone(),
        };
        next.recorded_at_ms = now().max(next.recorded_at_ms);
        self.analysis_append(&tx, &prior, &next)?;
        let loaded = self.analysis_load(&tx, &project, &run_id)?;
        tx.commit().map_err(err)?;
        Ok(Some(Claimed {
            loaded,
            plan,
            execution,
        }))
    }
    fn analysis_current(&self, claimed: &Claimed) -> Result<bool> {
        let head: Option<String> = self
            .db()?
            .query_row(
                "SELECT record_digest FROM analysis_run_heads WHERE project=?1 AND run_id=?2",
                params![claimed.loaded.run.project_id, claimed.loaded.run.run_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        Ok(head.as_ref() == Some(&claimed.loaded.record_digest))
    }
    fn analysis_stage(&self, claimed: &Claimed) -> Result<PathBuf> {
        let run = &claimed.loaded.run;
        let parent = self.root.join("analysis-attempts").join(&run.run_id);
        std::fs::create_dir_all(&parent).map_err(err)?;
        let root = parent.join(run.generation.to_string());
        std::fs::create_dir(&root).map_err(err)?;
        let input = root.join("input");
        std::fs::create_dir(&input).map_err(err)?;
        let revision = self.revision(&run.project_id, &claimed.loaded.request.revision_id)?;
        for (name, bytes) in [
            (
                "work-order.json",
                self.store.read(&claimed.plan.work_order.digest)?,
            ),
            (
                "request.json",
                self.store.read(&claimed.loaded.request_artifact.digest)?,
            ),
            ("revision.json", canonical(&revision)?),
            (
                "input.json",
                self.store.read_limited(
                    &claimed.loaded.request.input.digest,
                    gendesign_contracts::MAX_ANALYSIS_ARTIFACT,
                )?,
            ),
            (
                "material-profile.json",
                self.store.read_limited(
                    &claimed.loaded.request.material_profile.digest,
                    gendesign_contracts::MAX_ANALYSIS_ARTIFACT,
                )?,
            ),
        ] {
            gendesign_analysis::analysis_worker::write_new(&input.join(name), &bytes)?;
        }
        if gendesign_analysis::request_binding::needs_native_evidence(&claimed.loaded.request) {
            let request = &claimed.loaded.request;
            // Captured revision artifacts keep the general cap; evidence uses the analysis cap.
            let analysis = gendesign_contracts::MAX_ANALYSIS_ARTIFACT;
            let capture = gendesign_contracts::MAX_ARTIFACT;
            for (name, artifact, limit) in [
                ("source-cad.json", Some(&revision.source), capture),
                ("face-map.json", Some(&revision.face_map), capture),
                (
                    "geometry-evidence.json",
                    request.geometry_evidence.as_ref(),
                    analysis,
                ),
                (
                    "boundary-evidence.json",
                    request.boundary_evidence.as_ref(),
                    analysis,
                ),
            ] {
                let artifact = artifact.ok_or("ANALYSIS_NATIVE_EVIDENCE_PAIR_REQUIRED")?;
                gendesign_analysis::analysis_worker::write_new(
                    &input.join(name),
                    &self.store.read_limited(&artifact.digest, limit)?,
                )?;
            }
        }
        Ok(root)
    }
    fn analysis_execute_next(&self, runtime: &Runtime, stop: &AtomicBool) -> Result<bool> {
        let Some(claimed) = self.analysis_claim(runtime)? else {
            return Ok(false);
        };
        let outcome = self.analysis_execute(&claimed, runtime, stop);
        if let Err(error) = outcome {
            let mut db = self.db()?;
            let tx = db
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(err)?;
            let prior = self.analysis_load(
                &tx,
                &claimed.loaded.run.project_id,
                &claimed.loaded.run.run_id,
            )?;
            if prior.record_digest == claimed.loaded.record_digest {
                let mut next = prior.run.clone();
                let detail: String = error
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(2048)
                    .collect();
                let detail = detail.trim().to_owned();
                next.state = RunState::Failed {
                    code: if stop.load(Ordering::Acquire) {
                        "SCHEDULER_STOP"
                    } else if error == "ANALYSIS_WORKER_TIMEOUT" {
                        "WORKER_TIMEOUT"
                    } else {
                        "SUPERVISOR_OR_VERIFIER"
                    }
                    .into(),
                    detail: if detail.trim().is_empty() {
                        "analysis attempt failed".into()
                    } else {
                        detail
                    },
                };
                next.recorded_at_ms = now().max(next.recorded_at_ms);
                self.analysis_append(&tx, &prior, &next)?;
            }
            tx.commit().map_err(err)?;
        }
        Ok(true)
    }
    fn analysis_execute(
        &self,
        claimed: &Claimed,
        runtime: &Runtime,
        stop: &AtomicBool,
    ) -> Result<()> {
        use std::os::unix::process::CommandExt;
        let root = self.analysis_stage(claimed)?;
        let input = root.join("input");
        let output = root.join("output");
        let stderr = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(root.join("worker.stderr"))
            .map_err(err)?;
        let mut command = Command::new(runtime.launcher.path());
        command
            .arg(runtime.worker.path())
            .arg(&input)
            .arg(&output)
            .env("GENDESIGN_SUPERVISOR_PID", std::process::id().to_string())
            .env("GENDESIGN_ANALYSIS_STARTUP_HANDSHAKE", "1")
            .env(
                "GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES",
                runtime.limits.virtual_bytes.to_string(),
            )
            .env(
                "GENDESIGN_RESEARCH_MAX_CPU_SECONDS",
                runtime.limits.cpu_seconds.to_string(),
            )
            .env(
                "GENDESIGN_RESEARCH_MAX_FILE_BYTES",
                runtime.limits.file_bytes.to_string(),
            )
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .process_group(0);
        let mut child = crate::research_jobs::ChildGuard {
            child: command.spawn().map_err(err)?,
            stderr_thread: None,
            reaped: false,
            stop_stderr: Arc::new(AtomicBool::new(false)),
        };
        let pid = child.child.id();
        gendesign_analysis::analysis_worker::write_new(
            &root.join("worker.pid"),
            pid.to_string().as_bytes(),
        )?;
        let pipe = child
            .child
            .stderr
            .take()
            .ok_or("ANALYSIS_STDERR_UNAVAILABLE")?;
        #[cfg(target_os = "linux")]
        {
            let flags = rustix::fs::fcntl_getfl(&pipe).map_err(err)?;
            rustix::fs::fcntl_setfl(&pipe, flags | rustix::fs::OFlags::NONBLOCK).map_err(err)?;
        }
        let drain_stop = child.stop_stderr.clone();
        child.stderr_thread = Some(thread::spawn(move || {
            crate::research_jobs::drain_worker_stderr(pipe, stderr, 1024 * 1024, Some(&drain_stop))
        }));
        let started = Instant::now();
        let started_at_ms = now();
        let mut observed = None;
        loop {
            if stop.load(Ordering::Acquire) {
                return Err("ANALYSIS_SCHEDULER_STOPPED".into());
            }
            if !self.analysis_current(claimed)? {
                return Err("ANALYSIS_CANCELLED_OR_STALE".into());
            }
            if started.elapsed() >= Duration::from_millis(runtime.limits.wall_ms) {
                return Err("ANALYSIS_WORKER_TIMEOUT".into());
            }
            if observed.is_none() && root.join("worker.ready").exists() {
                let bytes = gendesign_analysis::worker_input::read_file_no_symlink(
                    &root.join("worker.ready"),
                    1024,
                    "ANALYSIS_READY_INVALID",
                )?;
                let ready: serde_json::Value = gendesign_analysis::analysis_worker::parse_document(
                    &bytes,
                    "analysis_worker_ready",
                )?;
                if ready["schema_version"] != 1
                    || ready["pid"] != pid
                    || ready.as_object().is_none_or(|v| v.len() != 2)
                {
                    return Err("ANALYSIS_READY_INVALID".into());
                }
                let image = gendesign_analysis::worker_input::read_file(
                    Path::new(&format!("/proc/{pid}/exe")),
                    64 * 1024 * 1024,
                    "ANALYSIS_EXECUTED_IMAGE_UNAVAILABLE",
                )?;
                if digest(&image)
                    != claimed.plan.worker_observation["sha256"]
                        .as_str()
                        .ok_or("ANALYSIS_EXECUTED_IMAGE_UNAVAILABLE")?
                {
                    return Err("ANALYSIS_EXECUTED_IMAGE_MISMATCH".into());
                }
                let limits = crate::resource_observation::parse(
                    &std::fs::read_to_string(format!("/proc/{pid}/limits")).map_err(err)?,
                    now(),
                )?;
                if !limits.meets(
                    Some(runtime.limits.cpu_seconds),
                    Some(runtime.limits.file_bytes),
                    Some(runtime.limits.virtual_bytes),
                ) {
                    return Err("ANALYSIS_INHERITED_LIMITS_MISMATCH".into());
                }
                observed = Some(limits);
                gendesign_analysis::analysis_worker::write_new(
                    &root.join("worker.ack"),
                    b"continue\n",
                )?;
            }
            if let Some(exit) = child.poll()? {
                if !exit.success() {
                    return Err(format!("ANALYSIS_WORKER_EXIT: {exit}"));
                }
                break;
            }
            if observed.is_none() && started.elapsed() > Duration::from_secs(10) {
                return Err("ANALYSIS_HANDSHAKE_TIMEOUT".into());
            }
            thread::sleep(Duration::from_millis(10));
        }
        child.stop_stderr.store(true, Ordering::Release);
        child
            .stderr_thread
            .take()
            .ok_or("ANALYSIS_STDERR_UNAVAILABLE")?
            .join()
            .map_err(|_| "ANALYSIS_STDERR_THREAD_FAILED")?
            .map_err(err)?;
        let observed = observed.ok_or("ANALYSIS_STARTUP_NOT_OBSERVED")?;
        if stop.load(Ordering::Acquire) || !self.analysis_current(claimed)? {
            return Err("ANALYSIS_CANCELLED_OR_STALE".into());
        }
        let verified =
            gendesign_artifacts::analysis_output::verify_and_import(&self.store, &input, &output)?;
        if started.elapsed() >= Duration::from_millis(runtime.limits.wall_ms) {
            return Err("ANALYSIS_WORKER_TIMEOUT".into());
        }
        let receipt = SupervisionReceipt {
            schema_version: 1,
            run_id: claimed.loaded.run.run_id.clone(),
            generation: claimed.loaded.run.generation,
            execution: claimed.execution.clone(),
            output: verified.output.clone(),
            pid,
            observed_worker_sha256: claimed.plan.worker_observation["sha256"]
                .as_str()
                .ok_or("ANALYSIS_EXECUTED_IMAGE_UNAVAILABLE")?
                .into(),
            observed_limits: serde_json::to_value(observed).map_err(err)?,
            exit_code: 0,
            started_at_ms,
            finished_at_ms: now().max(started_at_ms),
        };
        self.analysis_publish_verified(claimed, verified, receipt, stop)
    }
    fn analysis_publish_verified(
        &self,
        claimed: &Claimed,
        verified: gendesign_artifacts::analysis_output::VerifiedWorkerOutput,
        supervision: SupervisionReceipt,
        stop: &AtomicBool,
    ) -> Result<()> {
        if stop.load(Ordering::Acquire) {
            return Err("ANALYSIS_SCHEDULER_STOPPED".into());
        }
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let prior = self.analysis_load(
            &tx,
            &claimed.loaded.run.project_id,
            &claimed.loaded.run.run_id,
        )?;
        if prior.record_digest != claimed.loaded.record_digest {
            return Err("ANALYSIS_RUN_FENCE_INVALID".into());
        }
        let mut artifacts = verified.artifacts;
        let supervision = self.store.put(
            "analysis_supervision_receipt",
            "application/json",
            &canonical(&supervision)?,
        )?;
        artifacts.push(supervision.clone());
        let mut cases = verified.cases;
        for case in &mut cases {
            let wrapper = SupervisedCase {
                schema_version: 2,
                run_id: prior.run.run_id.clone(),
                generation: prior.run.generation,
                request_sha256: prior.run.request_sha256.clone(),
                case_name: case.case_name.clone(),
                mesh_sha256: case.mesh_sha256.clone(),
                verification: case.numerical_receipt.clone(),
                supervision: supervision.clone(),
            };
            case.numerical_receipt = self.store.put(
                "analysis_numerical_receipt",
                "application/json",
                &canonical(&wrapper)?,
            )?;
            artifacts.push(case.numerical_receipt.clone());
        }
        let evidence = AnalysisEvidence {
            schema_version: 1,
            run_id: prior.run.run_id.clone(),
            generation: prior.run.generation,
            request: prior.request_artifact.clone(),
            execution: claimed.execution.clone(),
            cases,
        };
        let artifact = self.store.put(
            "analysis_result_evidence",
            "application/json",
            &canonical(&evidence)?,
        )?;
        artifacts.push(artifact.clone());
        for artifact in artifacts {
            tx.execute(
                "INSERT OR IGNORE INTO refs(project,digest) VALUES(?1,?2)",
                params![prior.run.project_id, artifact.digest],
            )
            .map_err(err)?;
        }
        let mut next = prior.run.clone();
        next.state = RunState::Completed {
            execution: claimed.execution.clone(),
            evidence: artifact,
        };
        next.recorded_at_ms = now().max(next.recorded_at_ms);
        evidence.bind_completed(&prior.request, &next)?;
        self.analysis_append(&tx, &prior, &next)?;
        #[cfg(feature = "test-hooks")]
        {
            let hold = self.root.join(format!(
                "analysis-test-hold-publish-{}",
                prior.request.request_id
            ));
            if hold.exists() {
                let marker = self.root.join(format!(
                    "analysis-test-publish-entered-{}",
                    prior.request.request_id
                ));
                let RunState::Completed { evidence, .. } = &next.state else {
                    return Err("ANALYSIS_TEST_STATE_INVALID".into());
                };
                gendesign_analysis::analysis_worker::write_new(
                    &marker,
                    &canonical(
                        &serde_json::json!({"schema_version":1,"phase":"after_head_update_before_commit","run_id":prior.run.run_id,"generation":prior.run.generation,"evidence":evidence}),
                    )?,
                )?;
                let started = Instant::now();
                while hold.exists() {
                    if stop.load(Ordering::Acquire) || started.elapsed() > Duration::from_secs(30) {
                        return Err("ANALYSIS_TEST_PUBLISH_HOLD_INTERRUPTED".into());
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            }
        }
        if stop.load(Ordering::Acquire) {
            return Err("ANALYSIS_SCHEDULER_STOPPED".into());
        }
        tx.commit().map_err(err)
    }
}
