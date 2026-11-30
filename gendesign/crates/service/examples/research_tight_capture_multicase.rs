//! Research lifecycle from a native tight-capture request; no engineering admission.
use gendesign_contracts::Request;
use gendesign_service::Service;
use std::{env, fs, path::PathBuf};
fn run() -> Result<(), String> {
    let mut a = env::args().skip(1);
    let request_path = PathBuf::from(a.next().ok_or("native capture request required")?);
    let raw = fs::read(&request_path).map_err(|e| e.to_string())?;
    let request: Request = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let Request::Capture { capture: c } = request else {
        return Err("CAPTURE_REQUIRED".into());
    };
    let source_surface_hash = gendesign_contracts::digest(&c.surface.bytes);
    let project = c.study.project_id.clone();
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let service = Service::open(dir.path())?;
    let result = service.handle(Request::Capture { capture: c })?;
    let id = result["revision_id"]
        .as_str()
        .ok_or("revision missing")?
        .to_string();
    let preflight = service.handle(Request::AnalysisPreflight {
        project_id: project.clone(),
        revision_id: id.clone(),
        material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
    })?;
    if preflight["admitted"] != false || preflight["surface_sha256"] != source_surface_hash {
        return Err("CAPTURE_IDENTITY_OR_ADMISSION_FAILED".into());
    }
    let case_path = PathBuf::from(a.next().ok_or("case path required")?);
    let worker = PathBuf::from(a.next().ok_or("worker path required")?);
    let case: serde_json::Value =
        serde_json::from_slice(&fs::read(&case_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let mut transverse = case["forces"].as_array().ok_or("forces missing")?.clone();
    for f in &mut transverse {
        let force = f["force_n"][1].as_f64().ok_or("bad force")?;
        f["force_n"] = serde_json::json!([0., 0., force]);
    }
    let input = gendesign_contracts::canonical(
        &serde_json::json!({"schema_version":1,"revision_id":id,"source_surface_sha256":preflight["surface_sha256"],"process_sha256":preflight["process_sha256"],"experimental_unqualified":true,"study":{"schema_version":1,"mesh":case["mesh"],"material":case["material"],"cases":[{"name":"supplied-y","constraints":case["constraints"],"forces":case["forces"]},{"name":"synthetic-z","constraints":case["constraints"],"forces":transverse}]}}),
    )?;
    let started = std::time::Instant::now();
    let mut job = service.research_submit_multi(&project, &id, &input)?;
    let mut cancellation = None;
    if env::var_os("GENDESIGN_TEST_CANCEL_ACTIVE_SOLVE").is_some() {
        let running_service = service.clone();
        let running_project = project.clone();
        let running_job = job.clone();
        let running_worker = worker.clone();
        let thread = std::thread::spawn(move || {
            running_service.research_run_multi(&running_project, &running_job, &running_worker)
        });
        let root = dir.path().join("research-attempts").join(&job).join("1");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(45);
        let solve_started = loop {
            if root.join("output/case-000").is_dir() {
                break true;
            }
            if thread.is_finished() || std::time::Instant::now() >= deadline {
                break false;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        if solve_started {
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        let pid = fs::read_to_string(root.join("worker.pid"))
            .ok()
            .and_then(|s| s.parse::<u32>().ok());
        let active_before_cancel = solve_started
            && !thread.is_finished()
            && !root.join("output/case-000/manifest.json").exists();
        let cancelled_at = std::time::Instant::now();
        let cancel = service.research_cancel(&project, &job);
        let result = thread.join().map_err(|_| "CANCEL_THREAD_PANICKED")?;
        cancel?;
        let status = service.research_status(&project, &job)?;
        let export = dir.path().join("cancelled-export");
        if !active_before_cancel
            || result.as_ref().err().map(String::as_str) != Some("RESEARCH_CANCELLED_OR_STALE")
            || status["state"] != "cancelled"
            || status["result"] != serde_json::Value::Null
            || pid.is_none_or(|p| std::path::Path::new(&format!("/proc/{p}")).exists())
            || service
                .research_export_multi(&project, &job, &export)
                .is_ok()
            || service
                .research_publish_multi(&project, &job, 1, &root.join("output"))
                .is_ok()
        {
            return Err("ACTIVE_SOLVE_CANCEL_FAILED".into());
        }
        let cancelled = serde_json::json!({"active_solve_cancelled":true,"worker_reaped":true,"result_absent":true,"export_refused":true,"stale_publication_refused":true,"cancel_to_join_seconds":cancelled_at.elapsed().as_secs_f64(),"case_sha256":gendesign_contracts::digest(&fs::read(&case_path).map_err(|e| e.to_string())?),"worker_sha256":gendesign_contracts::digest(&fs::read(&worker).map_err(|e| e.to_string())?),"nodes":case["mesh"]["nodes_m"].as_array().ok_or("nodes")?.len(),"elements":case["mesh"]["cells"].as_array().ok_or("cells")?.len(),"qualification":"research_only_unqualified"});
        if env::var_os("GENDESIGN_TEST_RESUBMIT_AFTER_CANCEL").is_none() {
            println!("{cancelled}");
            return Ok(());
        }
        let replacement = service.research_submit_multi(&project, &id, &input)?;
        let replacement_status = service.research_status(&project, &replacement)?;
        if replacement == job
            || replacement_status["input_sha256"] != status["input_sha256"]
            || replacement_status["revision_id"] != status["revision_id"]
        {
            return Err("RESUBMISSION_IDENTITY_MISMATCH".into());
        }
        cancellation = Some(cancelled);
        job = replacement;
    }
    let result = service.research_run_multi(&project, &job, &worker)?;
    if result["qualification"] != "research_only_unqualified"
        || result["receipt"]["cases"]
            .as_array()
            .is_none_or(|v| v.len() != 2)
    {
        return Err("INCOMPLETE_RESULT".into());
    }
    let bundle = env::var_os("GENDESIGN_RESEARCH_BUNDLE_DEST")
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.path().join("native-multi-bundle"));
    service.research_export_multi(&project, &job, &bundle)?;
    let verified = gendesign_artifacts::research_multicase_bundle::verify_bundle(&bundle)?;
    if verified["revision"]["surface"]["digest"] != source_surface_hash
        || verified["result"]["job_id"] != job
        || verified["result"]["receipt"]["cases"][0]["case_id"] != "supplied-y"
        || verified["result"]["receipt"]["cases"][1]["case_id"] != "synthetic-z"
    {
        return Err("BUNDLE_IDENTITY".into());
    }
    let mut no_requests_reported = false;
    if let Some(replay_verifier) = a.next() {
        let replay = std::process::Command::new(replay_verifier)
            .arg(&bundle)
            .output()
            .map_err(|e| e.to_string())?;
        if !replay.status.success() {
            return Err(format!(
                "REPLAY_FAILED: {}",
                String::from_utf8_lossy(&replay.stderr)
            ));
        }
        let replay: serde_json::Value =
            serde_json::from_slice(&replay.stdout).map_err(|e| e.to_string())?;
        if replay["replayed_cases"] != serde_json::json!([])
            || replay["cases_without_requests"] != serde_json::json!(["supplied-y", "synthetic-z"])
        {
            return Err("MISSING_REQUESTS_SCOPE_INVALID".into());
        }
        no_requests_reported = true;
    }
    for (index, name) in ["supplied-y", "synthetic-z"].iter().enumerate() {
        let path = bundle.join(format!("worker/case-{index:03}/displacement.manifest.json"));
        let manifest: gendesign_contracts::field::FieldManifest =
            serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        if manifest.case_id != *name
            || manifest.record_count
                != case["mesh"]["nodes_m"]
                    .as_array()
                    .ok_or("nodes missing")?
                    .len() as u64
        {
            return Err("FIELD_IDENTITY".into());
        }
    }
    println!(
        "{}",
        serde_json::json!({"capture_request_sha256":gendesign_contracts::digest(&raw),"source_surface_sha256":source_surface_hash,"preflight_admitted":false,"case_sha256":gendesign_contracts::digest(&fs::read(&case_path).map_err(|e|e.to_string())?),"worker_sha256":gendesign_contracts::digest(&fs::read(&worker).map_err(|e|e.to_string())?),"input_sha256":gendesign_contracts::digest(&input),"nodes":case["mesh"]["nodes_m"].as_array().ok_or("nodes")?.len(),"elements":case["mesh"]["cells"].as_array().ok_or("cells")?.len(),"cases":["supplied-y","synthetic-z"],"no_requests_reported":no_requests_reported,"supervised_publication":true,"export_verified":true,"field_ids_and_counts_verified":true,"cancelled_predecessor":cancellation,"elapsed_seconds":started.elapsed().as_secs_f64(),"qualification":"research_only_unqualified"})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
