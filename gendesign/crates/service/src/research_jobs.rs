//! Internal research lifecycle only. Not exposed through the service protocol.
use super::{Result, Service, err, now};
use gendesign_artifacts::research_field_import;
use gendesign_contracts::{Artifact, MAX_ARTIFACT, canonical, digest, id};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;

fn classify_limit(
    value: Option<&std::ffi::OsStr>,
    min: u64,
    max: u64,
) -> (&'static str, Option<u64>) {
    let number = value
        .and_then(|v| v.to_str())
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|n| (min..=max).contains(n));
    if value.is_none() {
        ("unset", None)
    } else if number.is_some() {
        ("requested", number)
    } else {
        ("invalid", None)
    }
}
fn classify_virtual_limit(value: Option<&std::ffi::OsStr>) -> (&'static str, Option<u64>) {
    classify_limit(value, 64 * 1024 * 1024, 64 * 1024 * 1024 * 1024)
}
#[derive(Clone, Copy)]
struct ResourceRequest {
    virtual_limit: (&'static str, Option<u64>),
    cpu_limit: (&'static str, Option<u64>),
    file_limit: (&'static str, Option<u64>),
    launcher_configured: bool,
}
impl ResourceRequest {
    fn validate(&self) -> Result<()> {
        for (name, (status, _)) in [
            ("virtual_memory", self.virtual_limit),
            ("cpu", self.cpu_limit),
            ("file", self.file_limit),
        ] {
            if status == "invalid" {
                return Err(format!("RESEARCH_RESOURCE_LIMIT_INVALID: {name}"));
            }
        }
        Ok(())
    }
}

fn attempt_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let raw: Option<String> = row.get(10)?;
    let observation = raw
        .map(|s| {
            serde_json::from_str::<crate::resource_observation::LimitObservation>(&s).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    10,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })
        })
        .transpose()?;
    Ok(
        json!({"generation":row.get::<_,u64>(0)?,"timeout_ns":row.get::<_,Option<u64>>(1)?,"failure_kind":row.get::<_,Option<String>>(2)?,"virtual_limit_request_status":row.get::<_,Option<String>>(3)?,"requested_virtual_limit_bytes":row.get::<_,Option<u64>>(4)?,"cpu_limit_request_status":row.get::<_,Option<String>>(5)?,"requested_cpu_limit_seconds":row.get::<_,Option<u64>>(6)?,"file_limit_request_status":row.get::<_,Option<String>>(7)?,"requested_file_limit_bytes":row.get::<_,Option<u64>>(8)?,"launcher_configured":row.get::<_,Option<bool>>(9)?,"limit_observation":observation,"worker_path_observation":row.get::<_,Option<String>>(11)?.map(|s| serde_json::from_str::<Value>(&s)).transpose().map_err(|e| rusqlite::Error::FromSqlConversionFailure(11,rusqlite::types::Type::Text,Box::new(e)))?}),
    )
}

/// Contract validation has already bound the compact reference to this study.
fn expand_boundary_mesh(
    mut value: Value,
    mesh: &gendesign_analysis::fem::HexMesh,
) -> Result<Value> {
    let object = value
        .as_object_mut()
        .ok_or("BOUNDARY_EVIDENCE_REQUEST_MISMATCH")?;
    if object.contains_key("mesh_ref_sha256") {
        if object.contains_key("mesh") {
            return Err("BOUNDARY_EVIDENCE_REQUEST_MISMATCH".into());
        }
        object.remove("mesh_ref_sha256");
        object.insert("mesh".into(), serde_json::to_value(mesh).map_err(err)?);
    }
    Ok(value)
}

// Drain all stderr to keep the worker moving, but retain only a bounded prefix.
const RESEARCH_STDERR_LIMIT: u64 = 1024 * 1024;
pub(super) fn drain_worker_stderr(
    mut input: impl std::io::Read,
    mut output: impl std::io::Write,
    limit: u64,
    stop: Option<&std::sync::atomic::AtomicBool>,
) -> std::io::Result<()> {
    let mut buffer = [0_u8; 8192];
    let mut retained = 0_u64;
    let mut failure = None;
    let mut deadline = None;
    loop {
        if stop.is_some_and(|v| v.load(std::sync::atomic::Ordering::Acquire)) {
            let until = *deadline.get_or_insert_with(|| {
                std::time::Instant::now() + std::time::Duration::from_millis(250)
            });
            if std::time::Instant::now() >= until {
                return Err(std::io::Error::other("RESEARCH_STDERR_NOT_CLOSED"));
            }
        }
        let n = match input.read(&mut buffer) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(5));
                continue;
            }
            Err(e) => return Err(e),
        };
        if n == 0 {
            break;
        }
        let keep = (limit - retained).min(n as u64) as usize;
        if keep != 0
            && failure.is_none()
            && let Err(e) = output.write_all(&buffer[..keep])
        {
            failure = Some(e);
        }
        retained += keep as u64;
    }
    if let Some(e) = failure {
        return Err(e);
    }
    output.flush()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod stderr_tests {
    use super::drain_worker_stderr;

    #[test]
    fn worker_path_observation_is_bounded_and_survives_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let worker = dir.path().join("worker");
        std::fs::write(&worker, b"test executable bytes").unwrap();
        let observed = crate::worker_image::WorkerImage::prepare(&worker)
            .unwrap()
            .observation(None);
        assert_eq!(observed["status"], "observed_prelaunch_path");
        assert_eq!(
            observed["sha256"],
            gendesign_contracts::digest(b"test executable bytes")
        );
        assert_eq!(observed["bytes"], 21);
        assert_eq!(observed["authenticated"], false);
        assert!(crate::worker_image::WorkerImage::prepare(dir.path()).is_err());
        assert!(crate::worker_image::WorkerImage::prepare(&dir.path().join("missing")).is_err());
        let oversized = dir.path().join("oversized");
        std::fs::File::create(&oversized)
            .unwrap()
            .set_len(64 * 1024 * 1024 + 1)
            .unwrap();
        assert!(crate::worker_image::WorkerImage::prepare(&oversized).is_err());
        let service = super::Service::open(&dir.path().join("service")).unwrap();
        let input = service
            .store
            .put(
                "research_input",
                "application/json",
                br#"{"schema_version":1}"#,
            )
            .unwrap();
        service.db().unwrap().execute("INSERT INTO research_jobs(id,project,revision,input_digest,state,created) VALUES('job','project','revision',?1,'queued',0)",rusqlite::params![input.digest]).unwrap();
        service.research_start("project", "job").unwrap();
        service.db().unwrap().execute("INSERT INTO research_attempt_worker_observation(project,job,generation,data) VALUES('project','job',1,?1)",rusqlite::params![observed.to_string()]).unwrap();
        drop(service);
        let reopened = super::Service::open(&dir.path().join("service")).unwrap();
        assert_eq!(
            reopened.research_status("project", "job").unwrap()["last_attempt"]["worker_path_observation"],
            observed
        );
        assert_eq!(
            reopened.research_attempt_history("project", "job").unwrap()["attempts"][0]["worker_path_observation"],
            observed
        );
        assert!(reopened.research_status("other", "job").is_err());
    }
    #[test]
    fn resource_request_classification_does_not_claim_enforcement() {
        use std::ffi::OsStr;
        assert_eq!(super::classify_virtual_limit(None), ("unset", None));
        assert_eq!(
            super::classify_virtual_limit(Some(OsStr::new("134217728"))),
            ("requested", Some(134_217_728))
        );
        assert_eq!(
            super::classify_virtual_limit(Some(OsStr::new("invalid"))),
            ("invalid", None)
        );
        assert_eq!(
            super::classify_virtual_limit(Some(OsStr::new("0"))),
            ("invalid", None)
        );
        let mut request = super::ResourceRequest {
            virtual_limit: ("unset", None),
            cpu_limit: ("requested", Some(30)),
            file_limit: ("unset", None),
            launcher_configured: false,
        };
        assert!(request.validate().is_ok());
        for name in ["virtual_memory", "cpu", "file"] {
            let mut invalid = request;
            match name {
                "virtual_memory" => invalid.virtual_limit = ("invalid", None),
                "cpu" => invalid.cpu_limit = ("invalid", None),
                _ => invalid.file_limit = ("invalid", None),
            }
            assert_eq!(
                invalid.validate().unwrap_err(),
                format!("RESEARCH_RESOURCE_LIMIT_INVALID: {name}")
            );
        }
        request.launcher_configured = true;
        assert!(request.validate().is_ok());
    }
    #[test]
    fn requested_extra_limits_are_persisted_without_claiming_enforcement() {
        use super::{ResourceRequest, classify_limit};
        use std::ffi::OsStr;
        assert_eq!(classify_limit(None, 1, 86400), ("unset", None));
        assert_eq!(
            classify_limit(Some(OsStr::new("30")), 1, 86400),
            ("requested", Some(30))
        );
        assert_eq!(
            classify_limit(Some(OsStr::new("0")), 1, 86400),
            ("invalid", None)
        );
        assert_eq!(
            classify_limit(
                Some(OsStr::new("1048576")),
                1048576,
                64 * 1024 * 1024 * 1024
            ),
            ("requested", Some(1048576))
        );
        let dir = tempfile::tempdir().unwrap();
        let service = super::Service::open(dir.path()).unwrap();
        let input = service
            .store
            .put(
                "research_input",
                "application/json",
                br#"{"schema_version":1}"#,
            )
            .unwrap();
        service.db().unwrap().execute("INSERT INTO research_jobs(id,project,revision,input_digest,state,created) VALUES('job','project','revision',?1,'queued',0)",rusqlite::params![input.digest]).unwrap();
        let request = ResourceRequest {
            virtual_limit: ("requested", Some(134_217_728)),
            cpu_limit: ("requested", Some(30)),
            file_limit: ("invalid", None),
            launcher_configured: true,
        };
        service
            .research_start_internal("project", "job", Some(1000), Some(request))
            .unwrap();
        let status = service.research_status("project", "job").unwrap();
        let attempt = &status["last_attempt"];
        assert_eq!(attempt["cpu_limit_request_status"], "requested");
        assert_eq!(attempt["requested_cpu_limit_seconds"], 30);
        assert_eq!(attempt["file_limit_request_status"], "invalid");
        assert!(attempt["requested_file_limit_bytes"].is_null());
        assert_eq!(attempt["launcher_configured"], true);
        assert!(attempt.get("effective_cpu_limit_seconds").is_none());
        drop(service);
        let reopened = super::Service::open(dir.path()).unwrap();
        assert_eq!(
            reopened.research_status("project", "job").unwrap()["last_attempt"],
            *attempt
        );
        assert_eq!(
            reopened.research_attempt_history("project", "job").unwrap()["attempts"][0],
            *attempt
        );
        assert!(reopened.research_status("other", "job").is_err());
        reopened.db().unwrap().execute("INSERT INTO research_attempt_limit_observation(project,job,generation,data) VALUES('project','job',1,'invalid-json')",[]).unwrap();
        assert!(reopened.research_status("project", "job").is_err());
    }
    use std::io::{Cursor, Write};

    #[test]
    fn restart_records_reason_for_only_the_interrupted_generation() {
        let dir = tempfile::tempdir().unwrap();
        let service = super::Service::open(dir.path()).unwrap();
        let input = service
            .store
            .put(
                "research_input",
                "application/json",
                br#"{"schema_version":1}"#,
            )
            .unwrap();
        for job in ["active", "queued", "cancelled"] {
            service.db().unwrap().execute("INSERT INTO research_jobs(id,project,revision,input_digest,state,created) VALUES(?1,'project','revision',?2,'queued',0)",rusqlite::params![job,input.digest]).unwrap();
        }
        let attempt = service.research_start("project", "active").unwrap();
        let generation = attempt["generation"].as_u64().unwrap();
        service.research_start("project", "cancelled").unwrap();
        service.research_cancel("project", "cancelled").unwrap();
        service.recover().unwrap();
        service.recover().unwrap();
        let status = service.research_status("project", "active").unwrap();
        assert_eq!(status["state"], "interrupted");
        assert_eq!(status["generation"], generation + 1);
        assert_eq!(status["last_attempt"]["generation"], generation);
        assert_eq!(status["last_attempt"]["failure_kind"], "service_restart");
        assert_eq!(
            service.research_status("project", "queued").unwrap()["state"],
            "queued"
        );
        let cancelled = service.research_status("project", "cancelled").unwrap();
        assert_eq!(cancelled["state"], "cancelled");
        assert!(cancelled["last_attempt"]["failure_kind"].is_null());
        drop(service);
        let reopened = super::Service::open(dir.path()).unwrap();
        assert_eq!(
            reopened
                .research_attempt_history("project", "active")
                .unwrap()["attempts"][0]["failure_kind"],
            "service_restart"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn invalid_resource_request_never_starts_worker() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;
        if std::env::var_os("GENDESIGN_TEST_INVALID_LIMIT_CHILD").is_none() {
            for name in [
                "GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES",
                "GENDESIGN_RESEARCH_MAX_CPU_SECONDS",
                "GENDESIGN_RESEARCH_MAX_FILE_BYTES",
            ] {
                let mut command = Command::new(std::env::current_exe().unwrap());
                command
                    .args([
                        "--exact",
                        "research_jobs::stderr_tests::invalid_resource_request_never_starts_worker",
                        "--nocapture",
                    ])
                    .env("GENDESIGN_TEST_INVALID_LIMIT_CHILD", "1")
                    .env_remove("GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES")
                    .env_remove("GENDESIGN_RESEARCH_MAX_CPU_SECONDS")
                    .env_remove("GENDESIGN_RESEARCH_MAX_FILE_BYTES")
                    .env_remove("GENDESIGN_RESEARCH_LAUNCHER")
                    .env("GENDESIGN_TEST_INVALID_LIMIT_NAME", name)
                    .env(name, "invalid");
                let output = command.output().unwrap();
                assert!(
                    output.status.success(),
                    "{}",
                    String::from_utf8_lossy(&output.stdout)
                );
                assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed; 0 failed"));
            }
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let service = super::Service::open(dir.path()).unwrap();
        let input = service
            .store
            .put(
                "research_input",
                "application/json",
                br#"{"schema_version":1}"#,
            )
            .unwrap();
        service.db().unwrap().execute("INSERT INTO research_jobs(id,project,revision,input_digest,state,created) VALUES('job','project','revision',?1,'queued',0)",rusqlite::params![input.digest]).unwrap();
        let marker = dir.path().join("worker-started");
        let worker = dir.path().join("worker.sh");
        std::fs::write(
            &worker,
            format!("#!/bin/sh\ntouch '{}'\n", marker.display()),
        )
        .unwrap();
        std::fs::set_permissions(&worker, std::fs::Permissions::from_mode(0o700)).unwrap();
        let error = service
            .research_run_with_timeout("project", "job", &worker, std::time::Duration::from_secs(2))
            .unwrap_err();
        let (expected, field) = match std::env::var("GENDESIGN_TEST_INVALID_LIMIT_NAME")
            .unwrap()
            .as_str()
        {
            "GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES" => {
                ("virtual_memory", "virtual_limit_request_status")
            }
            "GENDESIGN_RESEARCH_MAX_CPU_SECONDS" => ("cpu", "cpu_limit_request_status"),
            "GENDESIGN_RESEARCH_MAX_FILE_BYTES" => ("file", "file_limit_request_status"),
            _ => ("unexpected", "unexpected"),
        };
        assert_eq!(
            error,
            format!("RESEARCH_RESOURCE_LIMIT_INVALID: {expected}")
        );
        assert!(!marker.exists());
        let status = service.research_status("project", "job").unwrap();
        assert_eq!(status["state"], "failed");
        assert_eq!(status["last_attempt"][field], "invalid");
        assert_eq!(
            status["last_attempt"]["failure_kind"],
            "supervisor_or_import"
        );
        drop(service);
        let reopened = super::Service::open(dir.path()).unwrap();
        assert_eq!(
            reopened.research_status("project", "job").unwrap()["last_attempt"],
            status["last_attempt"]
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn group_cleanup_releases_descendant_log_pipe_on_exit_and_cancel() {
        use super::ChildGuard;
        use std::os::unix::process::CommandExt;
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};

        for exit_directly in [true, false] {
            let dir = tempfile::tempdir().unwrap();
            let marker = dir.path().join("ready");
            let script = "import subprocess,sys,time\np=subprocess.Popen(['/usr/bin/python3','-c','import time;time.sleep(4)'])\nopen(sys.argv[1],'w').write(str(p.pid))\n";
            let script = if exit_directly {
                format!("{script}sys.exit(23)\n")
            } else {
                format!("{script}time.sleep(4)\n")
            };
            let mut command = Command::new("/usr/bin/python3");
            command
                .args(["-c", &script])
                .arg(&marker)
                .stderr(Stdio::piped())
                .process_group(0);
            let mut child = command.spawn().unwrap();
            let pipe = child.stderr.take().unwrap();
            let thread =
                std::thread::spawn(move || drain_worker_stderr(pipe, std::io::sink(), 1024, None));
            let mut guard = ChildGuard {
                child,
                stderr_thread: Some(thread),
                reaped: false,
                stop_stderr: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            };
            let deadline = Instant::now() + Duration::from_secs(2);
            while !marker.exists() {
                assert!(Instant::now() < deadline, "descendant did not start");
                std::thread::sleep(Duration::from_millis(10));
            }
            let started = Instant::now();
            if exit_directly {
                loop {
                    if let Some(status) = guard.poll().unwrap() {
                        assert_eq!(status.code(), Some(23));
                        break;
                    }
                    assert!(Instant::now() < deadline, "worker did not exit");
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            drop(guard);
            assert!(
                started.elapsed() < Duration::from_secs(2),
                "descendant held log pipe"
            );
        }
    }

    #[test]
    fn drains_all_bytes_but_retains_only_the_limit() {
        let bytes = vec![42; 30_000];
        let mut input = Cursor::new(&bytes);
        let mut output = Vec::new();
        drain_worker_stderr(&mut input, &mut output, 1000, None).unwrap();
        assert_eq!(input.position(), bytes.len() as u64);
        assert_eq!(output, bytes[..1000]);
    }

    #[test]
    fn drains_after_write_error_and_reports_the_error() {
        struct Broken;
        impl Write for Broken {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("disk full"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let bytes = vec![42; 30_000];
        let mut input = Cursor::new(&bytes);
        assert!(drain_worker_stderr(&mut input, Broken, 1000, None).is_err());
        assert_eq!(input.position(), bytes.len() as u64);
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    schema_version: u32,
    revision_id: String,
    source_surface_sha256: String,
    process_sha256: String,
    experimental_unqualified: bool,
    case: ResearchCase,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum ResearchCase {
    Tetra(gendesign_analysis::tetra::TetraCase),
    Hex(gendesign_analysis::fem::ElasticCase),
}
impl ResearchCase {
    fn mesh_digest(&self) -> Result<String> {
        let bytes = match self {
            Self::Tetra(c) => serde_json::to_vec(&c.mesh),
            Self::Hex(c) => serde_json::to_vec(&c.mesh),
        }
        .map_err(err)?;
        Ok(digest(&bytes))
    }
    fn backend(&self) -> &'static str {
        match self {
            Self::Tetra(_) => "experimental-rust-tetra-v1",
            Self::Hex(_) => "experimental-rust-hex8-block-v1",
        }
    }
    fn has_mesh(&self) -> bool {
        match self {
            Self::Tetra(c) => !c.mesh.nodes_m.is_empty() && !c.mesh.cells.is_empty(),
            Self::Hex(c) => !c.mesh.nodes_m.is_empty() && !c.mesh.cells.is_empty(),
        }
    }
}
impl Service {
    /// Register exact worker input as unqualified research; no geometry admission is implied.
    pub fn research_submit(&self, project: &str, revision: &str, input: &[u8]) -> Result<String> {
        if input.is_empty() || input.len() > MAX_ARTIFACT {
            return Err("RESEARCH_INPUT_LIMIT".into());
        }
        let r = self.revision(project, revision)?;
        self.check_inputs(&r)?;
        let request: Input = serde_json::from_slice(input).map_err(err)?;
        if request.schema_version != 1
            || request.revision_id != revision
            || request.source_surface_sha256 != r.surface.digest
            || request.process_sha256 != digest(&canonical(&r.study.process_profile)?)
            || !request.experimental_unqualified
        {
            return Err("RESEARCH_INPUT_IDENTITY".into());
        }
        // Parse the full case now; solver and geometric acceptance are separate gates.
        if !request.case.has_mesh() {
            return Err("RESEARCH_INPUT_INVALID".into());
        }
        let artifact = self
            .store
            .put("research_input", "application/json", input)?;
        let job = id();
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        tx.execute("INSERT INTO research_jobs(id,project,revision,input_digest,state,created) VALUES(?1,?2,?3,?4,'queued',?5)",params![job,project,revision,artifact.digest,now()]).map_err(err)?;
        tx.execute(
            "INSERT OR IGNORE INTO refs VALUES(?1,?2)",
            params![project, artifact.digest],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        Ok(job)
    }
    pub fn research_status(&self, project: &str, job: &str) -> Result<Value> {
        let mut db = self.db()?;
        let tx = db.transaction().map_err(err)?;
        let (revision, input, attempt, state, generation, result) = tx.query_row("SELECT revision,input_digest,attempt_digest,state,generation,result FROM research_jobs WHERE project=?1 AND id=?2",params![project,job],|r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,Option<String>>(2)?,r.get::<_,String>(3)?,r.get::<_,u64>(4)?,r.get::<_,Option<String>>(5)?))).optional().map_err(err)?.ok_or("RESEARCH_JOB_NOT_FOUND")?;
        let result: Option<Value> = result
            .map(|s| serde_json::from_str(&s).map_err(|_| "RESEARCH_RESULT_CORRUPT"))
            .transpose()?;
        if state == "completed" {
            let value = result.as_ref().ok_or("RESEARCH_RESULT_CORRUPT")?;
            if value["schema_version"] != 1
                || value["job_id"] != job
                || value["revision_id"] != revision
                || value["generation"] != generation
                || value["qualification"] != "research_only_unqualified"
                || !value["receipt"].is_object()
                || attempt.is_none()
                || value
                    .get("evidence_scope")
                    .is_some_and(|scope| *scope != gendesign_artifacts::research_input_scope())
            {
                return Err("RESEARCH_RESULT_CORRUPT".into());
            }
        } else if result.is_some() {
            return Err("RESEARCH_RESULT_CORRUPT".into());
        }
        let last_attempt = tx.query_row("SELECT m.generation,m.timeout_ns,m.failure_kind,r.status,r.virtual_bytes,e.cpu_status,e.cpu_seconds,e.file_status,e.file_bytes,e.launcher_configured,o.data,w.data FROM research_attempt_metadata m LEFT JOIN research_attempt_resource_request r ON r.project=m.project AND r.job=m.job AND r.generation=m.generation LEFT JOIN research_attempt_extra_limit_request e ON e.project=m.project AND e.job=m.job AND e.generation=m.generation LEFT JOIN research_attempt_limit_observation o ON o.project=m.project AND o.job=m.job AND o.generation=m.generation LEFT JOIN research_attempt_worker_observation w ON w.project=m.project AND w.job=m.job AND w.generation=m.generation WHERE m.project=?1 AND m.job=?2 ORDER BY m.generation DESC LIMIT 1", params![project,job], attempt_row).optional().map_err(err)?;
        let queue_backoff = tx.query_row("SELECT generation,failures,not_before_ms FROM research_queue_backoff WHERE project=?1 AND job=?2", params![project,job], |row| Ok(json!({"generation":row.get::<_,u64>(0)?,"failures":row.get::<_,u64>(1)?,"not_before_ms":row.get::<_,u64>(2)?,"reason":"prestart_unclassified"}))).optional().map_err(err)?;
        let last_queue_failure = tx.query_row("SELECT generation,kind FROM research_queue_failures WHERE project=?1 AND job=?2 ORDER BY generation DESC LIMIT 1", params![project,job], |row| Ok(json!({"generation":row.get::<_,u64>(0)?,"kind":row.get::<_,String>(1)?}))).optional().map_err(err)?;
        Ok(
            json!({"job_id":job,"revision_id":revision,"input_sha256":input,"attempt_sha256":attempt,"state":state,"generation":generation,"result":result,"last_attempt":last_attempt,"last_queue_failure":last_queue_failure,"queue_backoff":queue_backoff,"qualification":"research_only","evidence_scope":gendesign_artifacts::research_input_scope()}),
        )
    }
    /// Bounded internal metadata history. Records are not authenticated or exported.
    pub fn research_attempt_history(&self, project: &str, job: &str) -> Result<Value> {
        // Check project and job identity even if this predates attempt metadata.
        self.research_status(project, job)?;
        let db = self.db()?;
        let mut query = db.prepare("SELECT m.generation,m.timeout_ns,m.failure_kind,r.status,r.virtual_bytes,e.cpu_status,e.cpu_seconds,e.file_status,e.file_bytes,e.launcher_configured,o.data,w.data FROM research_attempt_metadata m LEFT JOIN research_attempt_resource_request r ON r.project=m.project AND r.job=m.job AND r.generation=m.generation LEFT JOIN research_attempt_extra_limit_request e ON e.project=m.project AND e.job=m.job AND e.generation=m.generation LEFT JOIN research_attempt_limit_observation o ON o.project=m.project AND o.job=m.job AND o.generation=m.generation LEFT JOIN research_attempt_worker_observation w ON w.project=m.project AND w.job=m.job AND w.generation=m.generation WHERE m.project=?1 AND m.job=?2 ORDER BY m.generation DESC LIMIT 129").map_err(err)?;
        let mut records: Vec<Value> = query
            .query_map(params![project, job], attempt_row)
            .map_err(err)?
            .collect::<std::result::Result<_, _>>()
            .map_err(err)?;
        let truncated = records.len() > 128;
        records.truncate(128);
        Ok(
            json!({"job_id":job,"attempts":records,"truncated":truncated,"order":"newest_first","qualification":"research_only_unqualified"}),
        )
    }
    /// Recover the immutable, project-scoped Hex8 input for research diagnostics.
    #[cfg(feature = "exact-jacobian")]
    fn research_job_hex_mesh(
        &self,
        project: &str,
        job: &str,
    ) -> Result<(
        Value,
        gendesign_contracts::Revision,
        gendesign_analysis::fem::HexMesh,
    )> {
        let status = self.research_status(project, job)?;
        let revision_id = status["revision_id"]
            .as_str()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let input_hash = status["input_sha256"]
            .as_str()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let revision = self.revision(project, revision_id)?;
        self.check_inputs(&revision)?;
        let raw = self.store.read(input_hash)?;
        let value: Value = serde_json::from_slice(&raw).map_err(err)?;
        let (mesh, source, process, input_revision, unqualified) = if value.get("study").is_some() {
            let input: MultiInput = serde_json::from_slice(&raw).map_err(err)?;
            input.study.validate_identity()?;
            (
                input.study.mesh,
                input.source_surface_sha256,
                input.process_sha256,
                input.revision_id,
                input.experimental_unqualified,
            )
        } else {
            let input: Input = serde_json::from_slice(&raw).map_err(err)?;
            let mesh = match input.case {
                ResearchCase::Hex(c) => c.mesh,
                ResearchCase::Tetra(_) => return Err("EXACT_JACOBIAN_HEX_REQUIRED".into()),
            };
            (
                mesh,
                input.source_surface_sha256,
                input.process_sha256,
                input.revision_id,
                input.experimental_unqualified,
            )
        };
        if value["schema_version"] != 1
            || input_revision != revision_id
            || source != revision.surface.digest
            || process != digest(&canonical(&revision.study.process_profile)?)
            || !unqualified
        {
            return Err("RESEARCH_INPUT_IDENTITY".into());
        }
        Ok((status, revision, mesh))
    }

    /// Recompute a research job's exact Hex8 determinant sign diagnostic.
    #[cfg(feature = "exact-jacobian")]
    pub fn research_exact_jacobian(&self, project: &str, job: &str) -> Result<Value> {
        let (status, revision, mesh) = self.research_job_hex_mesh(project, job)?;
        let topology = gendesign_analysis::mesh_topology::inspect(&mesh)?;
        let result = gendesign_analysis::exact_jacobian::inspect(&mesh)?;
        Ok(
            json!({"job_id":job,"revision_id":revision.revision_id,"input_sha256":status["input_sha256"],
            "mesh_sha256":digest(&canonical(&mesh)?),"topology":topology,"result":result,"analysis_admitted":false,
            "qualification":"research_only_unqualified","evidence_scope":gendesign_artifacts::research_input_scope()}),
        )
    }

    /// Screen the retained job input. This diagnostic does not change job state or admission.
    #[cfg(feature = "exact-jacobian")]
    pub fn research_screen_job_mesh(
        &self,
        project: &str,
        job: &str,
        tolerance_m: f64,
    ) -> Result<Value> {
        let (status, revision, mesh) = self.research_job_hex_mesh(project, job)?;
        let mut report =
            gendesign_artifacts::research_mesh_screen::inspect(&canonical(&mesh)?, tolerance_m)?;
        report["mesh_bytes_sha256"] = report["input_sha256"].clone();
        report["input_sha256"] = status["input_sha256"].clone();
        report["project_id"] = json!(project);
        report["study_id"] = json!(revision.study.study_id);
        report["revision_id"] = json!(revision.revision_id);
        report["job_id"] = json!(job);
        report["job_state_observed"] = status["state"].clone();
        report["evidence_scope"] = gendesign_artifacts::research_input_scope();
        Ok(report)
    }
    #[cfg(not(feature = "exact-jacobian"))]
    pub fn research_screen_job_mesh(
        &self,
        _project: &str,
        _job: &str,
        _tolerance_m: f64,
    ) -> Result<Value> {
        Err("RESEARCH_MESH_SCREEN_FEATURE_DISABLED".into())
    }

    /// Each generation receives distinct immutable input, preventing reuse of old output.
    pub fn research_start(&self, project: &str, job: &str) -> Result<Value> {
        self.research_start_internal(project, job, None, None)
    }
    fn research_start_internal(
        &self,
        project: &str,
        job: &str,
        timeout_ns: Option<u64>,
        resource_request: Option<ResourceRequest>,
    ) -> Result<Value> {
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let row:Option<(String,u64)>=tx.query_row("SELECT input_digest,generation FROM research_jobs WHERE project=?1 AND id=?2 AND state='queued'",params![project,job],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(err)?;
        let (input, old) = row.ok_or("RESEARCH_JOB_NOT_QUEUED")?;
        let generation = old.checked_add(1).ok_or("RESEARCH_GENERATION_LIMIT")?;
        let mut value: Value = serde_json::from_slice(&self.store.read(&input)?).map_err(err)?;
        if value.get("mesh_screen_policy").is_some() && !cfg!(feature = "exact-jacobian") {
            return Err("RESEARCH_MESH_POLICY_FEATURE_DISABLED".into());
        }
        value
            .as_object_mut()
            .ok_or("RESEARCH_INPUT_INVALID")?
            .insert(
                "attempt".into(),
                json!({"job_id":job,"generation":generation}),
            );
        let attempt = self.store.put(
            "research_attempt_input",
            "application/json",
            &canonical(&value)?,
        )?;
        let n=tx.execute("UPDATE research_jobs SET state='running',generation=?1,attempt_digest=?2 WHERE project=?3 AND id=?4 AND state='queued' AND generation=?5",params![generation,attempt.digest,project,job,old]).map_err(err)?;
        if n != 1 {
            return Err("RESEARCH_JOB_NOT_QUEUED".into());
        }
        tx.execute("INSERT INTO research_attempt_metadata(project,job,generation,timeout_ns) VALUES(?1,?2,?3,?4)", params![project,job,generation,timeout_ns]).map_err(err)?;
        if let Some(request) = resource_request {
            tx.execute("INSERT INTO research_attempt_resource_request(project,job,generation,status,virtual_bytes) VALUES(?1,?2,?3,?4,?5)", params![project,job,generation,request.virtual_limit.0,request.virtual_limit.1]).map_err(err)?;
            tx.execute("INSERT INTO research_attempt_extra_limit_request(project,job,generation,cpu_status,cpu_seconds,file_status,file_bytes,launcher_configured) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![project,job,generation,request.cpu_limit.0,request.cpu_limit.1,request.file_limit.0,request.file_limit.1,request.launcher_configured]).map_err(err)?;
        }
        tx.execute(
            "DELETE FROM research_queue_backoff WHERE project=?1 AND job=?2",
            params![project, job],
        )
        .map_err(err)?;
        tx.execute(
            "INSERT OR IGNORE INTO refs VALUES(?1,?2)",
            params![project, attempt.digest],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        Ok(json!({"generation":generation,"attempt_sha256":attempt.digest}))
    }
    pub fn research_cancel(&self, project: &str, job: &str) -> Result<()> {
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let n=tx.execute("UPDATE research_jobs SET state='cancelled',generation=generation+1 WHERE project=?1 AND id=?2 AND state IN ('queued','running','interrupted')",params![project,job]).map_err(err)?;
        if n != 1 {
            return Err("RESEARCH_JOB_NOT_CANCELLABLE".into());
        }
        tx.execute(
            "DELETE FROM research_queue_backoff WHERE project=?1 AND job=?2",
            params![project, job],
        )
        .map_err(err)?;
        tx.commit().map_err(err)
    }
    pub fn research_retry(&self, project: &str, job: &str) -> Result<()> {
        let n=self.db()?.execute("UPDATE research_jobs SET state='queued' WHERE project=?1 AND id=?2 AND state='interrupted'",params![project,job]).map_err(err)?;
        if n != 1 {
            return Err("RESEARCH_JOB_NOT_INTERRUPTED".into());
        }
        Ok(())
    }
    /// Export an exact completed research attempt. This is not a qualified engineering result.
    pub fn research_export(&self, project: &str, job: &str, dest: &Path) -> Result<()> {
        let status = self.research_status(project, job)?;
        if status["state"] != "completed" {
            return Err("RESEARCH_RESULT_NOT_COMPLETE".into());
        }
        let revision = self.revision(
            project,
            status["revision_id"]
                .as_str()
                .ok_or("RESEARCH_JOB_INVALID")?,
        )?;
        self.check_inputs(&revision)?;
        let base = status["input_sha256"]
            .as_str()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let attempt = status["attempt_sha256"]
            .as_str()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let frozen: Input = serde_json::from_slice(&self.store.read(base)?).map_err(err)?;
        gendesign_artifacts::research_bundle::write_bundle(
            dest,
            &self.store,
            &revision,
            &status["result"],
            base,
            attempt,
            frozen.case.backend(),
        )
    }
    /// Verify first; transaction then fences attempt and makes its blobs visible atomically.
    pub fn research_publish(
        &self,
        project: &str,
        job: &str,
        generation: u64,
        dir: &Path,
    ) -> Result<Value> {
        let status = self.research_status(project, job)?;
        if status["state"] != "running" || status["generation"].as_u64() != Some(generation) {
            return Err("RESEARCH_LEASE_STALE_OR_CANCELLED".into());
        }
        let revision = status["revision_id"]
            .as_str()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let input = status["attempt_sha256"]
            .as_str()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let r = self.revision(project, revision)?;
        self.check_inputs(&r)?;
        self.store.read(input)?;
        let base_input = status["input_sha256"]
            .as_str()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let frozen: Input = serde_json::from_slice(&self.store.read(base_input)?).map_err(err)?;
        let receipt = research_field_import::import_for_backend(
            &self.store,
            dir,
            revision,
            input,
            &r.surface.digest,
            &digest(&canonical(&r.study.process_profile)?),
            frozen.case.backend(),
        )?;
        research_field_import::require_input_mesh(&receipt, &frozen.case.mesh_digest()?)?;
        let artifacts: Vec<Artifact> =
            serde_json::from_value(receipt["artifacts"].clone()).map_err(err)?;
        let mut result = json!({"schema_version":1,"job_id":job,"revision_id":revision,"generation":generation,"qualification":"research_only_unqualified","evidence_scope":gendesign_artifacts::research_input_scope(),"receipt":receipt});
        if let Some(observation) = status["last_attempt"]
            .get("worker_path_observation")
            .filter(|v| !v.is_null())
        {
            if status["last_attempt"]["generation"] != generation {
                return Err("WORKER_OBSERVATION_GENERATION_MISMATCH".into());
            }
            gendesign_contracts::worker_observation::validate(observation)?;
            result["worker_path_observation"] = observation.clone();
        }
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let n=tx.execute("UPDATE research_jobs SET state='completed',result=?1 WHERE id=?2 AND project=?3 AND generation=?4 AND state='running' AND revision=?5 AND attempt_digest=?6",params![String::from_utf8(canonical(&result)?).map_err(err)?,job,project,generation,revision,input]).map_err(err)?;
        if n != 1 {
            return Err("RESEARCH_LEASE_STALE_OR_CANCELLED".into());
        }
        for a in artifacts {
            tx.execute(
                "INSERT OR IGNORE INTO refs VALUES(?1,?2)",
                params![project, a.digest],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)?;
        Ok(result)
    }
}

/// Owns one direct child and its Linux process group. Descendants that leave
/// the group, supervisor crashes and hostile executables need stronger isolation.
pub(super) struct ChildGuard {
    pub(super) child: std::process::Child,
    pub(super) stderr_thread: Option<std::thread::JoinHandle<std::io::Result<()>>>,
    pub(super) reaped: bool,
    pub(super) stop_stderr: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
impl ChildGuard {
    #[cfg(target_os = "linux")]
    fn is_waitable(&self) -> Result<bool> {
        use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
        let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        Ok(waitid(WaitId::Pid(Pid::from_child(&self.child)), options)
            .map_err(err)?
            .is_some())
    }

    #[cfg(target_os = "linux")]
    fn kill_group_and_reap(&mut self) -> Result<std::process::ExitStatus> {
        use rustix::process::{Pid, Signal, kill_process_group};
        match kill_process_group(Pid::from_child(&self.child), Signal::KILL) {
            Ok(()) | Err(rustix::io::Errno::SRCH) => {}
            Err(e) => return Err(format!("RESEARCH_WORKER_GROUP_KILL_FAILED: {e}")),
        }
        let status = self.child.wait().map_err(err)?;
        self.reaped = true;
        Ok(status)
    }

    pub(super) fn poll(&mut self) -> Result<Option<std::process::ExitStatus>> {
        #[cfg(target_os = "linux")]
        {
            // Observe without reaping so the leader PID cannot be reused
            // before signalling its process group.
            if self.is_waitable()? {
                return self.kill_group_and_reap().map(Some);
            }
            Ok(None)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let result = self.child.try_wait().map_err(err)?;
            self.reaped = result.is_some();
            Ok(result)
        }
    }
}
impl Drop for ChildGuard {
    fn drop(&mut self) {
        if !self.reaped {
            #[cfg(target_os = "linux")]
            {
                // Confirm the child remains ours before signalling its group.
                if self.is_waitable().is_err() || self.kill_group_and_reap().is_err() {
                    // A pipe holder may still be alive. Detach rather than hang.
                    self.stop_stderr
                        .store(true, std::sync::atomic::Ordering::Release);
                    self.stderr_thread.take();
                    return;
                }
            }
            #[cfg(not(target_os = "linux"))]
            {
                let _ = self.child.kill();
                let _ = self.child.wait();
            }
        }
        self.stop_stderr
            .store(true, std::sync::atomic::Ordering::Release);
        if let Some(thread) = self.stderr_thread.take() {
            let _ = thread.join();
        }
    }
}
impl Service {
    /// Run one queued research job in an isolated process. Not exposed by the protocol
    /// and not automatically scheduled. Output remains explicitly unqualified.
    pub fn research_run(&self, project: &str, job: &str, executable: &Path) -> Result<Value> {
        self.research_run_with_timeout(
            project,
            job,
            executable,
            std::time::Duration::from_secs(3600),
        )
    }
    /// Run the oldest eligible multi-case research job once. Callers choose the
    /// trusted direct worker; no public protocol or automatic scheduler is implied.
    /// Concurrent consumers can race for a queue entry; generation fencing in
    /// `research_run_multi` permits at most one to start it.
    pub fn research_run_next_multi(&self, executable: &Path) -> Result<Option<Value>> {
        self.research_run_next_multi_until(executable, None)
    }
    fn research_run_next_multi_until(
        &self,
        executable: &Path,
        stop: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<Option<Value>> {
        if stop.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::SeqCst)) {
            return Ok(None);
        }
        let db = self.db()?;
        let next: Option<(String, String, u64, String)> = db.query_row(
            "SELECT q.project,q.job,j.generation,j.input_digest FROM research_multi_queue q JOIN research_jobs j ON j.id=q.job AND j.project=q.project LEFT JOIN research_queue_backoff b ON b.project=q.project AND b.job=q.job AND b.generation=j.generation WHERE j.state='queued' AND COALESCE(b.not_before_ms,0)<=?1 ORDER BY q.seq LIMIT 1",
            params![now()], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?)),
        ).optional().map_err(err)?;
        drop(db);
        let Some((project, job, generation, input_digest)) = next else {
            return Ok(None);
        };
        let result = match self.research_run_internal(
            &project,
            &job,
            executable,
            true,
            std::time::Duration::from_secs(3600),
            stop,
        ) {
            Ok(result) => result,
            Err(error)
                if matches!(
                    error.as_str(),
                    "ARTIFACT_CORRUPT" | "ARTIFACT_INVALID" | "ARTIFACT_MISSING" | "DIGEST_INVALID"
                ) =>
            {
                // Only quarantine a still-queued, unchanged generation. Storage I/O
                // errors other than these deterministic failures remain retryable.
                let next_generation = generation
                    .checked_add(1)
                    .ok_or("RESEARCH_GENERATION_LIMIT")?;
                let mut db = self.db()?;
                let tx = db
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .map_err(err)?;
                let updated = tx.execute("UPDATE research_jobs SET state='failed',generation=?1 WHERE project=?2 AND id=?3 AND state='queued' AND generation=?4 AND input_digest=?5", params![next_generation,project,job,generation,input_digest]).map_err(err)?;
                if updated == 0 {
                    return Err(error);
                }
                tx.execute("INSERT INTO research_queue_failures(project,job,generation,kind) VALUES(?1,?2,?3,?4)", params![project,job,next_generation,error]).map_err(err)?;
                tx.execute(
                    "DELETE FROM research_queue_backoff WHERE project=?1 AND job=?2",
                    params![project, job],
                )
                .map_err(err)?;
                tx.commit().map_err(err)?;
                return Ok(Some(
                    json!({"project_id":project,"job_id":job,"state":"failed","failure_kind":error,"qualification":"research_only_unqualified"}),
                ));
            }
            Err(error) => {
                // A race or transient I/O error should not permanently monopolize
                // the queue. Defer only the same still-queued generation.
                if error != "RESEARCH_JOB_NOT_QUEUED" {
                    let mut db = self.db()?;
                    let tx = db
                        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                        .map_err(err)?;
                    let still_queued: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM research_jobs WHERE project=?1 AND id=?2 AND state='queued' AND generation=?3 AND input_digest=?4)",params![project,job,generation,input_digest],|row|row.get(0)).map_err(err)?;
                    if still_queued {
                        let failures: u64 = tx.query_row("SELECT failures FROM research_queue_backoff WHERE project=?1 AND job=?2 AND generation=?3",params![project,job,generation],|row|row.get(0)).optional().map_err(err)?.unwrap_or(0);
                        let count = failures.saturating_add(1).min(32);
                        let delay_ms = 5_000_u64
                            .saturating_mul(1_u64 << count.saturating_sub(1).min(3))
                            .min(30_000);
                        let retry_at = now().saturating_add(delay_ms);
                        tx.execute("INSERT INTO research_queue_backoff(project,job,generation,failures,not_before_ms) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(project,job) DO UPDATE SET generation=excluded.generation,failures=excluded.failures,not_before_ms=excluded.not_before_ms",params![project,job,generation,count,retry_at]).map_err(err)?;
                    }
                    tx.commit().map_err(err)?;
                }
                return Err(error);
            }
        };
        Ok(Some(
            json!({"project_id":project,"job_id":job,"result":result,"qualification":"research_only_unqualified"}),
        ))
    }
    /// Only a trusted worker that spawns no descendants may be used here.
    pub fn research_run_multi(&self, project: &str, job: &str, executable: &Path) -> Result<Value> {
        self.research_run_multi_with_timeout(
            project,
            job,
            executable,
            std::time::Duration::from_secs(3600),
        )
    }
    /// Internal research execution with a wall-clock bound; not a CPU or memory limit.
    pub fn research_run_with_timeout(
        &self,
        project: &str,
        job: &str,
        executable: &Path,
        timeout: std::time::Duration,
    ) -> Result<Value> {
        self.research_run_internal(project, job, executable, false, timeout, None)
    }
    /// Multi-case counterpart; workers must be trusted and spawn no descendants.
    pub fn research_run_multi_with_timeout(
        &self,
        project: &str,
        job: &str,
        executable: &Path,
        timeout: std::time::Duration,
    ) -> Result<Value> {
        self.research_run_internal(project, job, executable, true, timeout, None)
    }
    fn research_run_internal(
        &self,
        project: &str,
        job: &str,
        executable: &Path,
        multi: bool,
        timeout: std::time::Duration,
        stop: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<Value> {
        use std::{
            fs,
            io::Write,
            process::{Command, Stdio},
            thread,
            time::Duration,
        };
        if timeout.is_zero() || timeout > Duration::from_secs(24 * 60 * 60) {
            return Err("RESEARCH_TIMEOUT_INVALID".into());
        }
        let status = self.research_status(project, job)?;
        let base = status["input_sha256"]
            .as_str()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let value: Value = serde_json::from_slice(&self.store.read(base)?).map_err(err)?;
        if value.get("study").is_some() != multi {
            return Err("RESEARCH_WORKER_MODE_MISMATCH".into());
        }
        #[cfg(feature = "test-hooks")]
        if self
            .root
            .join(format!("research-test-defer-{job}"))
            .exists()
        {
            return Err("RESEARCH_TEST_TRANSIENT".into());
        }
        const LIMIT_ENV: &str = "GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES";
        const CPU_ENV: &str = "GENDESIGN_RESEARCH_MAX_CPU_SECONDS";
        const FILE_ENV: &str = "GENDESIGN_RESEARCH_MAX_FILE_BYTES";
        let limit_env = std::env::var_os(LIMIT_ENV);
        let cpu_env = std::env::var_os(CPU_ENV);
        let file_env = std::env::var_os(FILE_ENV);
        let launcher_env = std::env::var_os("GENDESIGN_RESEARCH_LAUNCHER");
        let resource_request = ResourceRequest {
            virtual_limit: classify_virtual_limit(limit_env.as_deref()),
            cpu_limit: classify_limit(cpu_env.as_deref(), 1, 86_400),
            file_limit: classify_limit(file_env.as_deref(), 1024 * 1024, 64 * 1024 * 1024 * 1024),
            launcher_configured: launcher_env.is_some(),
        };
        let attempt = self.research_start_internal(
            project,
            job,
            Some(timeout.as_nanos() as u64),
            Some(resource_request),
        )?;
        let generation = attempt["generation"]
            .as_u64()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let run = || -> Result<Value> {
            // Preserve the request in attempt history, but never launch a worker
            // when an explicitly configured resource limit is malformed.
            resource_request.validate()?;
            let worker_image = crate::worker_image::WorkerImage::prepare(executable)?;
            let launcher_image = launcher_env
                .as_ref()
                .map(|path| crate::worker_image::WorkerImage::prepare(Path::new(path)))
                .transpose()?;
            let observation = worker_image.observation(launcher_image.as_ref());
            gendesign_contracts::worker_observation::validate(&observation)?;
            let observation = String::from_utf8(canonical(&observation)?).map_err(err)?;
            self.db()?.execute("INSERT INTO research_attempt_worker_observation(project,job,generation,data) SELECT ?1,?2,?3,?4 WHERE EXISTS(SELECT 1 FROM research_jobs WHERE project=?1 AND id=?2 AND generation=?3 AND state='running')", params![project,job,generation,observation]).map_err(err)?;
            let hash = attempt["attempt_sha256"]
                .as_str()
                .ok_or("RESEARCH_JOB_INVALID")?;
            let root = self
                .root
                .join("research-attempts")
                .join(job)
                .join(generation.to_string());
            fs::create_dir_all(&root).map_err(err)?;
            let input = root.join("input.json");
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&input)
                .map_err(err)?;
            file.write_all(&self.store.read(hash)?)
                .and_then(|_| file.sync_all())
                .map_err(err)?;
            let stderr = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(root.join("worker.stderr"))
                .map_err(err)?;
            let output = root.join("output");
            // The optional trusted launcher applies an inherited hard limit
            // before exec. Without it, the named worker limit is cooperative.
            let mut command = if let Some(path) = &launcher_env {
                if !Path::new(&path).is_absolute() || !executable.is_absolute() {
                    return Err("RESEARCH_LAUNCHER_PATH_INVALID".into());
                }
                let launcher = launcher_image
                    .as_ref()
                    .ok_or("RESEARCH_LAUNCHER_IMAGE_MISSING")?;
                let mut command = Command::new(launcher.path());
                command.arg(worker_image.path());
                command
            } else {
                Command::new(worker_image.path())
            };
            for (name, value) in [
                (LIMIT_ENV, &limit_env),
                (CPU_ENV, &cpu_env),
                (FILE_ENV, &file_env),
            ] {
                if let Some(value) = value {
                    command.env(name, value);
                } else {
                    command.env_remove(name);
                }
            }
            #[cfg(target_os = "linux")]
            {
                use std::os::unix::process::CommandExt;
                command.process_group(0);
            }
            let mut child = ChildGuard {
                child: command
                    .env("GENDESIGN_SUPERVISOR_PID", std::process::id().to_string())
                    .arg(&input)
                    .arg(&output)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped())
                    .spawn()
                    .map_err(err)?,
                stderr_thread: None,
                reaped: false,
                stop_stderr: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            };
            let started = std::time::Instant::now();
            let pipe = child
                .child
                .stderr
                .take()
                .ok_or("RESEARCH_STDERR_UNAVAILABLE")?;
            #[cfg(target_os = "linux")]
            {
                use rustix::fs::{OFlags, fcntl_getfl, fcntl_setfl};
                let flags = fcntl_getfl(&pipe).map_err(err)?;
                fcntl_setfl(&pipe, flags | OFlags::NONBLOCK).map_err(err)?;
            }
            let stop_stderr = child.stop_stderr.clone();
            child.stderr_thread = Some(thread::spawn(move || {
                drain_worker_stderr(pipe, stderr, RESEARCH_STDERR_LIMIT, Some(&stop_stderr))
            }));
            let mut pid_file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(root.join("worker.pid"))
                .map_err(err)?;
            write!(pid_file, "{}", child.child.id())
                .and_then(|_| pid_file.sync_all())
                .map_err(err)?;
            let mut observed_limits = false;
            loop {
                if stop.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::SeqCst)) {
                    let mut db = self.db()?;
                    let tx = db
                        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                        .map_err(err)?;
                    let next_generation = generation
                        .checked_add(1)
                        .ok_or("RESEARCH_GENERATION_LIMIT")?;
                    let changed = tx.execute("UPDATE research_jobs SET state='interrupted',generation=?1 WHERE project=?2 AND id=?3 AND generation=?4 AND state='running'",params![next_generation,project,job,generation]).map_err(err)?;
                    if changed == 1 {
                        tx.execute("UPDATE research_attempt_metadata SET failure_kind='scheduler_stop' WHERE project=?1 AND job=?2 AND generation=?3",params![project,job,generation]).map_err(err)?;
                    }
                    tx.commit().map_err(err)?;
                    return Err("RESEARCH_SCHEDULER_STOPPED".into());
                }
                let state = self.research_status(project, job)?;
                if state["state"] != "running" || state["generation"].as_u64() != Some(generation) {
                    return Err("RESEARCH_CANCELLED_OR_STALE".into());
                }
                if started.elapsed() >= timeout {
                    return Err("RESEARCH_WORKER_TIMEOUT".into());
                }
                #[cfg(target_os = "linux")]
                if !observed_limits
                    && [
                        resource_request.virtual_limit.0,
                        resource_request.cpu_limit.0,
                        resource_request.file_limit.0,
                    ]
                    .iter()
                    .all(|status| *status != "invalid")
                {
                    let path = format!("/proc/{}/limits", child.child.id());
                    if let Ok(data)=fs::read_to_string(path)
                        && let Ok(observation)=crate::resource_observation::parse(&data,now())
                        && observation.meets(resource_request.cpu_limit.1,resource_request.file_limit.1,resource_request.virtual_limit.1)
                        && let Ok(db)=self.db()
                        && let Ok(serialized)=canonical(&observation)
                        && let Ok(text)=String::from_utf8(serialized)
                        && let Ok(n)=db.execute("INSERT OR IGNORE INTO research_attempt_limit_observation(project,job,generation,data) SELECT ?1,?2,?3,?4 WHERE EXISTS(SELECT 1 FROM research_jobs WHERE project=?1 AND id=?2 AND generation=?3 AND state='running')",params![project,job,generation,text])
                    {observed_limits=n==1;}
                }
                #[cfg(not(target_os = "linux"))]
                let _ = &mut observed_limits;
                if let Some(exit) = child.poll()? {
                    if !exit.success() {
                        return Err(format!("RESEARCH_WORKER_EXIT: {exit}"));
                    }
                    break;
                }
                thread::sleep(Duration::from_millis(25));
            }
            child
                .stop_stderr
                .store(true, std::sync::atomic::Ordering::Release);
            child
                .stderr_thread
                .take()
                .ok_or("RESEARCH_STDERR_UNAVAILABLE")?
                .join()
                .map_err(|_| "RESEARCH_STDERR_THREAD_FAILED")?
                .map_err(|e| format!("RESEARCH_STDERR_FAILED: {e}"))?;
            if multi {
                self.research_publish_multi(project, job, generation, &output)
            } else {
                self.research_publish(project, job, generation, &output)
            }
        };
        let result = run();
        if let Err(ref error) = result {
            // A cancellation, recovery or newer attempt wins this compare-and-set.
            let failure_kind = if error == "RESEARCH_WORKER_TIMEOUT" {
                "timeout"
            } else if error.starts_with("RESEARCH_WORKER_EXIT:") {
                "worker_exit"
            } else {
                "supervisor_or_import"
            };
            let update = || -> Result<()> {
                let mut db = self.db()?;
                let tx = db
                    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                    .map_err(err)?;
                let changed = tx.execute("UPDATE research_jobs SET state='failed' WHERE project=?1 AND id=?2 AND generation=?3 AND state='running'", params![project,job,generation]).map_err(err)?;
                if changed == 1 {
                    tx.execute("UPDATE research_attempt_metadata SET failure_kind=?1 WHERE project=?2 AND job=?3 AND generation=?4", params![failure_kind,project,job,generation]).map_err(err)?;
                }
                tx.commit().map_err(err)
            };
            update()?;
        }
        result
    }
}

/// Strict research-only multi-case input, separate from the single-case protocol.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MultiInput {
    schema_version: u32,
    revision_id: String,
    source_surface_sha256: String,
    process_sha256: String,
    experimental_unqualified: bool,
    #[serde(
        default,
        deserialize_with = "gendesign_contracts::research_boundary::deserialize_present"
    )]
    boundary_evidence: Option<Vec<gendesign_contracts::research_boundary::BoundaryEvidence>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "gendesign_contracts::research_mesh_policy::deserialize_present"
    )]
    mesh_screen_policy: Option<gendesign_contracts::research_mesh_policy::ResearchMeshScreenPolicy>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "gendesign_contracts::research_cuboid_guard::deserialize_present"
    )]
    captured_cuboid_guard: Option<gendesign_contracts::research_cuboid_guard::CapturedCuboidGuard>,
    study: gendesign_analysis::multicase::HexStudy,
}
impl Service {
    /// Stage a multi-case job. It remains internal and unqualified.
    pub fn research_submit_multi(
        &self,
        project: &str,
        revision: &str,
        input: &[u8],
    ) -> Result<String> {
        self.research_submit_multi_internal(project, revision, input, None)
            .map(|(job, _)| job)
    }
    pub fn research_submit_multi_idempotent(
        &self,
        project: &str,
        revision: &str,
        key: &str,
        input: &[u8],
    ) -> Result<(String, bool)> {
        if key.is_empty() || key.len() > 128 || key.chars().any(char::is_control) {
            return Err("RESEARCH_IDEMPOTENCY_KEY_INVALID".into());
        }
        self.research_submit_multi_internal(project, revision, input, Some(key))
    }
    fn research_submit_multi_internal(
        &self,
        project: &str,
        revision: &str,
        input: &[u8],
        key: Option<&str>,
    ) -> Result<(String, bool)> {
        if input.is_empty() || input.len() > MAX_ARTIFACT {
            return Err("RESEARCH_INPUT_LIMIT".into());
        }
        let r = self.revision(project, revision)?;
        self.check_inputs(&r)?;
        r.study.validate_for_capture()?;
        let request: MultiInput = serde_json::from_slice(input).map_err(err)?;
        if request.schema_version != 1
            || request.revision_id != revision
            || request.source_surface_sha256 != r.surface.digest
            || request.process_sha256 != digest(&canonical(&r.study.process_profile)?)
            || !request.experimental_unqualified
        {
            return Err("RESEARCH_INPUT_IDENTITY".into());
        }
        request.study.validate_identity()?;
        if let Some(policy) = &request.mesh_screen_policy {
            gendesign_analysis::mesh_policy::enforce(&request.study.mesh, policy)?;
        }
        if let Some(guard) = &request.captured_cuboid_guard {
            gendesign_analysis::mesh_policy::enforce_captured_cuboid(
                &request.study.mesh,
                guard,
                &request.source_surface_sha256,
            )?;
            let map: Value =
                serde_json::from_slice(&self.store.read(&r.face_map.digest)?).map_err(err)?;
            if guard.require_complete_boundary_replay {
                let evidence = request
                    .boundary_evidence
                    .as_ref()
                    .ok_or("BOUNDARY_EVIDENCE_REPLAY_INCOMPLETE")?;
                gendesign_contracts::research_boundary::require_complete_replay(
                    evidence,
                    &serde_json::to_value(&request.study).map_err(err)?,
                )?;
                gendesign_contracts::research_boundary::require_cuboid_object_bindings(
                    evidence,
                    &serde_json::to_value(&r.study).map_err(err)?,
                    &map,
                    guard.object_id,
                )?;
            }
            if !map["bindings"].as_array().is_some_and(|bindings| {
                bindings
                    .iter()
                    .any(|b| b["object_id"].as_u64() == Some(guard.object_id) && b["exact"] == true)
            }) {
                return Err("RESEARCH_CUBOID_GUARD_OBJECT_NOT_BOUND".into());
            }
        }
        if let Some(evidence) = &request.boundary_evidence {
            gendesign_contracts::research_boundary::validate_boundary_evidence(
                evidence,
                &serde_json::to_value(&request.study).map_err(err)?,
            )?;
            if evidence
                .iter()
                .any(|e| e.face_map_sha256 != r.face_map.digest)
            {
                return Err("BOUNDARY_EVIDENCE_FACE_MAP_MISMATCH".into());
            }
            for record in evidence {
                if let (Some(load), Some(support)) = (&record.load_request, &record.support_request)
                {
                    let load: crate::ResearchPlanarRequest = serde_json::from_value(
                        expand_boundary_mesh(load.clone(), &request.study.mesh)?,
                    )
                    .map_err(err)?;
                    let support: crate::ResearchPlanarSupportRequest = serde_json::from_value(
                        expand_boundary_mesh(support.clone(), &request.study.mesh)?,
                    )
                    .map_err(err)?;
                    let prepared_load =
                        self.research_captured_planar_transfer(project, revision, &load)?;
                    let prepared_support =
                        self.research_captured_planar_support(project, revision, &support)?;
                    if (load
                        .transfer_policy
                        .as_ref()
                        .and_then(|p| p.max_uncovered_source_triangle_fraction)
                        .is_some()
                        && record.load_source_triangle_coverage.is_none())
                        || (support
                            .coverage_policy
                            .as_ref()
                            .and_then(|p| p.max_uncovered_source_triangle_fraction)
                            .is_some()
                            && record.support_source_triangle_coverage.is_none())
                    {
                        return Err("BOUNDARY_EVIDENCE_SOURCE_COVERAGE_MISSING".into());
                    }
                    if let Some(coverage) = &record.load_source_triangle_coverage
                        && canonical(coverage)?
                            != canonical(&prepared_load.captured.transfer.source_triangle_coverage)?
                    {
                        return Err("BOUNDARY_EVIDENCE_SOURCE_COVERAGE_MISMATCH".into());
                    }
                    if let Some(coverage) = &record.support_source_triangle_coverage
                        && canonical(coverage)?
                            != canonical(&prepared_support.coverage.source_triangle_coverage)?
                    {
                        return Err("BOUNDARY_EVIDENCE_SOURCE_COVERAGE_MISMATCH".into());
                    }
                    let case = request
                        .study
                        .cases
                        .iter()
                        .find(|c| c.name == record.case_name)
                        .ok_or("BOUNDARY_EVIDENCE_CASE_MISSING")?;
                    if canonical(&prepared_load.captured.transfer.forces)?
                        != canonical(&case.forces)?
                        || canonical(&prepared_support.constraints)?
                            != canonical(&case.constraints)?
                    {
                        return Err("BOUNDARY_EVIDENCE_REPLAY_MISMATCH".into());
                    }
                }
            }
        }
        if request.study.mesh.nodes_m.is_empty() || request.study.mesh.cells.is_empty() {
            return Err("RESEARCH_INPUT_INVALID".into());
        }
        let artifact = self
            .store
            .put("research_input", "application/json", input)?;
        let job = id();
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        if let Some(key) = key {
            let old: Option<(String, String, String)> = tx.query_row("SELECT job,revision,input_digest FROM research_submission_keys WHERE project=?1 AND key=?2", params![project,key], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?))).optional().map_err(err)?;
            if let Some((old_job, old_revision, old_digest)) = old {
                if old_revision != revision || old_digest != artifact.digest {
                    return Err("RESEARCH_IDEMPOTENCY_CONFLICT".into());
                }
                return Ok((old_job, true));
            }
            tx.execute("INSERT INTO research_submission_keys(project,key,job,revision,input_digest) VALUES(?1,?2,?3,?4,?5)", params![project,key,job,revision,artifact.digest]).map_err(err)?;
        }
        tx.execute("INSERT INTO research_jobs(id,project,revision,input_digest,state,created) VALUES(?1,?2,?3,?4,'queued',?5)",params![job,project,revision,artifact.digest,now()]).map_err(err)?;
        tx.execute(
            "INSERT INTO research_multi_queue(project,job) VALUES(?1,?2)",
            params![project, job],
        )
        .map_err(err)?;
        tx.execute(
            "INSERT OR IGNORE INTO refs VALUES(?1,?2)",
            params![project, artifact.digest],
        )
        .map_err(err)?;
        tx.commit().map_err(err)?;
        Ok((job, false))
    }
    /// Stage and atomically publish a complete verified multi-case receipt if its
    /// generation still owns the job. Worker/process-tree handling is separate.
    pub fn research_publish_multi(
        &self,
        project: &str,
        job: &str,
        generation: u64,
        dir: &Path,
    ) -> Result<Value> {
        let status = self.research_status(project, job)?;
        if status["state"] != "running" || status["generation"].as_u64() != Some(generation) {
            return Err("RESEARCH_LEASE_STALE_OR_CANCELLED".into());
        }
        let revision = status["revision_id"]
            .as_str()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let input = status["attempt_sha256"]
            .as_str()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let base = status["input_sha256"]
            .as_str()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let frozen: MultiInput = serde_json::from_slice(&self.store.read(base)?).map_err(err)?;
        let r = self.revision(project, revision)?;
        self.check_inputs(&r)?;
        if frozen.revision_id != revision
            || frozen.source_surface_sha256 != r.surface.digest
            || frozen.process_sha256 != digest(&canonical(&r.study.process_profile)?)
        {
            return Err("RESEARCH_INPUT_IDENTITY".into());
        }
        let attempt = self.store.read(input)?;
        let receipt =
            gendesign_artifacts::research_multicase::import(&self.store, dir, &attempt, input)?;
        let mut artifacts: Vec<Artifact> =
            serde_json::from_value(receipt["study_artifacts"].clone()).map_err(err)?;
        for case in receipt["cases"]
            .as_array()
            .ok_or("RESEARCH_RECEIPT_INVALID")?
        {
            let mut case_artifacts: Vec<Artifact> =
                serde_json::from_value(case["receipt"]["artifacts"].clone()).map_err(err)?;
            artifacts.append(&mut case_artifacts);
        }
        let mut result = json!({"schema_version":1,"job_id":job,"revision_id":revision,"generation":generation,"qualification":"research_only_unqualified","evidence_scope":gendesign_artifacts::research_input_scope(),"receipt":receipt});
        if let Some(observation) = status["last_attempt"]
            .get("worker_path_observation")
            .filter(|v| !v.is_null())
        {
            if status["last_attempt"]["generation"] != generation {
                return Err("WORKER_OBSERVATION_GENERATION_MISMATCH".into());
            }
            gendesign_contracts::worker_observation::validate(observation)?;
            result["worker_path_observation"] = observation.clone();
        }
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let n=tx.execute("UPDATE research_jobs SET state='completed',result=?1 WHERE id=?2 AND project=?3 AND generation=?4 AND state='running' AND revision=?5 AND attempt_digest=?6",params![String::from_utf8(canonical(&result)?).map_err(err)?,job,project,generation,revision,input]).map_err(err)?;
        if n != 1 {
            return Err("RESEARCH_LEASE_STALE_OR_CANCELLED".into());
        }
        #[cfg(feature = "test-hooks")]
        let test_digests: Vec<_> = artifacts
            .iter()
            .map(|artifact| artifact.digest.clone())
            .collect();
        for artifact in artifacts {
            tx.execute(
                "INSERT OR IGNORE INTO refs VALUES(?1,?2)",
                params![project, artifact.digest],
            )
            .map_err(err)?;
        }
        #[cfg(feature = "test-hooks")]
        if let Some(marker) = std::env::var_os("GENDESIGN_TEST_RESEARCH_PUBLICATION_READY") {
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(marker)
                .map_err(err)?;
            file.write_all(&canonical(&json!({"project":project,"job_id":job,"generation":generation,"digests":test_digests,"boundary":"research_result_and_refs_before_commit"}))?).and_then(|_| file.sync_all()).map_err(err)?;
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
        tx.commit().map_err(err)?;
        Ok(result)
    }
}

impl Service {
    /// Describe the immutable project-owned blobs needed by a client-side export.
    pub fn research_export_descriptor(&self, project: &str, job: &str) -> Result<Value> {
        let status = self.research_status(project, job)?;
        if status["state"] != "completed" {
            return Err("RESEARCH_RESULT_NOT_COMPLETE".into());
        }
        let revision = self.revision(
            project,
            status["revision_id"]
                .as_str()
                .ok_or("RESEARCH_JOB_INVALID")?,
        )?;
        self.check_inputs(&revision)?;
        let base = status["input_sha256"]
            .as_str()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let attempt = status["attempt_sha256"]
            .as_str()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let _: MultiInput = serde_json::from_slice(&self.store.read(base)?).map_err(err)?;
        let hashes = gendesign_artifacts::research_multicase_bundle::export_blob_digests(
            &revision,
            &status["result"],
            base,
            attempt,
        )?;
        Ok(
            json!({"schema_version":1,"qualification":"research_only_unqualified","analysis_admitted":false,"revision":revision,"result":status["result"],"base_input_sha256":base,"attempt_input_sha256":attempt,"blob_digests":hashes}),
        )
    }
    /// Export a completed multi-case research result; no qualification is implied.
    pub fn research_export_multi(&self, project: &str, job: &str, dest: &Path) -> Result<()> {
        let status = self.research_status(project, job)?;
        if status["state"] != "completed" {
            return Err("RESEARCH_RESULT_NOT_COMPLETE".into());
        }
        let revision = self.revision(
            project,
            status["revision_id"]
                .as_str()
                .ok_or("RESEARCH_JOB_INVALID")?,
        )?;
        self.check_inputs(&revision)?;
        let base = status["input_sha256"]
            .as_str()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let attempt = status["attempt_sha256"]
            .as_str()
            .ok_or("RESEARCH_JOB_INVALID")?;
        let _: MultiInput = serde_json::from_slice(&self.store.read(base)?).map_err(err)?;
        gendesign_artifacts::research_multicase_bundle::write_bundle(
            dest,
            &self.store,
            &revision,
            &status["result"],
            base,
            attempt,
        )
    }
}

/// Handle for the explicitly enabled research queue consumer. Stopping interrupts
/// its current direct worker and leaves the attempt retryable.
pub struct ResearchScheduler {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl ResearchScheduler {
    pub fn stop(mut self) -> Result<()> {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            thread.join().map_err(|_| "RESEARCH_SCHEDULER_PANICKED")?;
        }
        Ok(())
    }
}
impl Drop for ResearchScheduler {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}
impl Service {
    /// Opt-in background consumer for unqualified research jobs only. The
    /// operator supplies one trusted direct-worker executable at startup.
    pub fn start_research_scheduler(&self, executable: &Path) -> Result<ResearchScheduler> {
        use std::os::unix::fs::PermissionsExt;
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        use std::time::Duration;
        let executable = std::fs::canonicalize(executable).map_err(err)?;
        let metadata = std::fs::metadata(&executable).map_err(err)?;
        if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
            return Err("RESEARCH_WORKER_NOT_EXECUTABLE".into());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let service = self.clone();
        let thread = std::thread::Builder::new()
            .name("research-queue".into())
            .spawn(move || {
                while !flag.load(Ordering::SeqCst) {
                    match service.research_run_next_multi_until(&executable, Some(&flag)) {
                        Ok(Some(_)) => {}
                        Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                        Err(error) if error == "RESEARCH_SCHEDULER_STOPPED" => break,
                        Err(error) => {
                            eprintln!("research queue: {error}");
                            std::thread::sleep(Duration::from_millis(100));
                        }
                    }
                }
            })
            .map_err(err)?;
        Ok(ResearchScheduler {
            stop,
            thread: Some(thread),
        })
    }
}
