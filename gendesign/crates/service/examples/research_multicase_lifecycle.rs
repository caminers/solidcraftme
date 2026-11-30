//! Exercise service admission on an existing exact Stage 1 export, without sockets.
use gendesign_artifacts::research_remote_export as research_export_client;
use gendesign_contracts::{Capture, Request, Revision, Upload};
use gendesign_service::Service;
use std::{env, fs, path::PathBuf};
fn run() -> Result<(), String> {
    let mut a = env::args().skip(1);
    let root = PathBuf::from(a.next().ok_or("export directory required")?);
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let revision: Revision =
        serde_json::from_value(manifest["revision"].clone()).map_err(|e| e.to_string())?;
    let study_id = revision.study.study_id.clone();
    let c = Capture {
        study: revision.study,
        host_commit: revision.host_commit,
        source: Upload {
            media_type: "application/vnd.solidcraft+json".into(),
            bytes: fs::read(root.join("source.solidcraft")).map_err(|e| e.to_string())?,
        },
        surface: Upload {
            media_type: "model/3mf".into(),
            bytes: fs::read(root.join("engineering-surface.3mf")).map_err(|e| e.to_string())?,
        },
        face_map: serde_json::from_slice(
            &fs::read(root.join("face-map.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?,
        geometry_fingerprint: revision.geometry_fingerprint,
        source_units: revision.source_units,
        source_to_analysis_scale: revision.source_to_analysis_scale,
    };
    let project = c.study.project_id.clone();
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let service = Service::open(dir.path())?;
    let result = service.handle(Request::Capture {
        capture: Box::new(c),
    })?;
    let id = result["revision_id"]
        .as_str()
        .ok_or("revision missing")?
        .to_string();
    let preflight = service.handle(Request::AnalysisPreflight {
        project_id: project.clone(),
        revision_id: id.clone(),
        material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
    })?;
    let coordinator = PathBuf::from(a.next().ok_or("coordinator required")?);
    let worker = PathBuf::from(a.next().ok_or("worker required")?);
    let direct = PathBuf::from(a.next().ok_or("direct worker required")?);
    let field_cli = a.next().map(PathBuf::from);
    let nodes = vec![
        [0., 0., 0.],
        [1., 0., 0.],
        [1., 1., 0.],
        [0., 1., 0.],
        [0., 0., 1.],
        [1., 0., 1.],
        [1., 1., 1.],
        [0., 1., 1.],
    ];
    let constraints: Vec<_> = [0, 3, 4, 7]
        .into_iter()
        .flat_map(|node| {
            (0..3).map(move |axis| serde_json::json!({"node":node,"axis":axis,"displacement_m":0.}))
        })
        .collect();
    let forces: Vec<_> = [1, 2, 5, 6]
        .into_iter()
        .map(|node| serde_json::json!({"node":node,"force_n":[25.,0.,0.]}))
        .collect();
    let mut negative = forces.clone();
    for f in &mut negative {
        f["force_n"][0] = serde_json::json!(-25.);
    }
    let input = gendesign_contracts::canonical(
        &serde_json::json!({"schema_version":1,"revision_id":id,"source_surface_sha256":preflight["surface_sha256"],"process_sha256":preflight["process_sha256"],"experimental_unqualified":true,"study":{"schema_version":1,"mesh":{"nodes_m":nodes,"cells":[[0,1,2,3,4,5,6,7]]},"material":{"young_moduli_pa":[2e9,2e9,2e9],"shear_moduli_pa":[0.8e9,0.8e9,0.8e9],"poisson_ratios":[0.25,0.25,0.25],"material_to_part":[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]},"cases":[{"name":"positive","constraints":constraints,"forces":forces},{"name":"negative","constraints":constraints,"forces":negative}]}}),
    )?;
    if env::var_os("GENDESIGN_TEST_COINCIDENT_NODE_FAILURE").is_some() {
        let mut invalid: serde_json::Value =
            serde_json::from_slice(&input).map_err(|e| e.to_string())?;
        invalid["study"]["mesh"]["nodes_m"][1] = invalid["study"]["mesh"]["nodes_m"][0].clone();
        let invalid = gendesign_contracts::canonical(&invalid)?;
        let failed_job = service.research_submit_multi(&project, &id, &invalid)?;
        if service
            .research_run_multi(&project, &failed_job, &direct)
            .is_ok()
        {
            return Err("COINCIDENT_MESH_WORKER_SUCCEEDED".into());
        }
        let status = service.research_status(&project, &failed_job)?;
        let generation = status["last_attempt"]["generation"]
            .as_u64()
            .ok_or("ATTEMPT_MISSING")?;
        let attempt = dir
            .path()
            .join("research-attempts")
            .join(&failed_job)
            .join(generation.to_string());
        let stderr =
            fs::read_to_string(attempt.join("worker.stderr")).map_err(|e| e.to_string())?;
        let output = attempt.join("output");
        if status["state"] != "failed"
            || status["result"] != serde_json::Value::Null
            || status["last_attempt"]["failure_kind"] != "worker_exit"
            || !stderr.contains("MESH_COINCIDENT_NODES")
            || output.join("manifest.json").exists()
            || service
                .research_export_multi(&project, &failed_job, &dir.path().join("invalid-export"))
                .is_ok()
            || service
                .research_publish_multi(&project, &failed_job, generation, &output)
                .is_ok()
        {
            return Err("COINCIDENT_MESH_FAILURE_LIFECYCLE_INVALID".into());
        }
        let reopened = Service::open(dir.path())?;
        let durable = reopened.research_status(&project, &failed_job)?;
        if durable["state"] != "failed"
            || durable["result"] != serde_json::Value::Null
            || reopened
                .research_export_multi(&project, &failed_job, &dir.path().join("reopened-export"))
                .is_ok()
        {
            return Err("COINCIDENT_MESH_FAILURE_NOT_DURABLE".into());
        }
        println!(
            "{}",
            serde_json::json!({"status":"passed","job_id":failed_job,"input_sha256":gendesign_contracts::digest(&invalid),"worker_failure":"MESH_COINCIDENT_NODES","failed_state_durable":true,"result_absent":true,"manifest_absent":true,"export_and_stale_publication_refused":true,"qualification":"research_only_unqualified","limitations":["in-process service and one synthetic mesh","no live socket or desktop","no physical or geometry qualification"]})
        );
        return Ok(());
    }
    if let Some(worker) = env::var_os("GENDESIGN_TEST_INVALID_LIMIT_WORKER") {
        let failed_job = service.research_submit_multi(&project, &id, &input)?;
        if service
            .research_run_multi(&project, &failed_job, std::path::Path::new(&worker))
            .is_ok()
        {
            return Err("MEMORY_LIMIT_INVALID_ACCEPTED".into());
        }
        let status = service.research_status(&project, &failed_job)?;
        let generation = status["last_attempt"]["generation"]
            .as_u64()
            .ok_or("MEMORY_LIMIT_ATTEMPT_MISSING")?;
        let attempt = dir
            .path()
            .join("research-attempts")
            .join(&failed_job)
            .join(generation.to_string());
        let stderr =
            fs::read_to_string(attempt.join("worker.stderr")).map_err(|e| e.to_string())?;
        if status["state"] != "failed"
            || status["last_attempt"]["failure_kind"] != "worker_exit"
            || !stderr.contains("RESEARCH_MEMORY_LIMIT_INVALID")
            || attempt.join("output").exists()
            || service
                .research_export_multi(
                    &project,
                    &failed_job,
                    &dir.path().join("invalid-limit-export"),
                )
                .is_ok()
        {
            return Err("MEMORY_LIMIT_FAILURE_LIFECYCLE_INVALID".into());
        }
    }
    let execute = |job: &str, label: &str| -> Result<(u64, PathBuf), String> {
        let attempt = service.research_start(&project, job)?;
        let generation = attempt["generation"].as_u64().ok_or("generation missing")?;
        let hash = attempt["attempt_sha256"]
            .as_str()
            .ok_or("attempt missing")?;
        let path = dir.path().join(format!("input-{label}.json"));
        fs::write(&path, service.store.read(hash)?).map_err(|e| e.to_string())?;
        let out = dir.path().join(format!("output-{label}"));
        let status = std::process::Command::new(&coordinator)
            .arg(path)
            .arg(&out)
            .arg(&worker)
            .output()
            .map_err(|e| e.to_string())?;
        if !status.status.success() {
            return Err(String::from_utf8_lossy(&status.stderr).into_owned());
        }
        Ok((generation, out))
    };
    let job = service.research_submit_multi(&project, &id, &input)?;
    if service.research_run(&project, &job, &coordinator).is_ok()
        || service.research_status(&project, &job)?["state"] != "queued"
    {
        return Err("UNSAFE_SUPERVISOR_NOT_REFUSED".into());
    }
    let (old, old_dir) = execute(&job, "old")?;
    let before_recovery = service.research_status(&project, &job)?;
    if before_recovery["last_attempt"]["generation"] != old
        || !before_recovery["last_attempt"]["timeout_ns"].is_null()
    {
        return Err("MANUAL_ATTEMPT_METADATA_INVALID".into());
    }
    service.recover()?;
    let interrupted = service.research_status(&project, &job)?;
    if interrupted["state"] != "interrupted"
        || interrupted["last_attempt"]["generation"] != old
        || !interrupted["last_attempt"]["failure_kind"].is_null()
    {
        return Err("RECOVERY_ATTEMPT_METADATA_INVALID".into());
    }
    if service
        .research_publish_multi(&project, &job, old, &old_dir)
        .is_ok()
    {
        return Err("STALE_PUBLISHED".into());
    }
    service.research_retry(&project, &job)?;
    let (current, new_dir) = execute(&job, "new")?;
    if current <= old
        || service.research_status(&project, &job)?["last_attempt"]["generation"] != current
    {
        return Err("RETRY_ATTEMPT_METADATA_INVALID".into());
    }
    let history = service.research_attempt_history(&project, &job)?;
    if history["truncated"] != false
        || history["attempts"].as_array().is_none_or(|a| a.len() != 2)
        || history["attempts"][0]["generation"] != current
        || history["attempts"][1]["generation"] != old
        || service
            .research_attempt_history(&gendesign_contracts::id(), &job)
            .is_ok()
    {
        return Err("ATTEMPT_HISTORY_INVALID".into());
    }
    if service
        .research_publish_multi(&project, &job, current, &old_dir)
        .is_ok()
    {
        return Err("REPLAY_PUBLISHED".into());
    }
    let result = service.research_publish_multi(&project, &job, current, &new_dir)?;
    if result["qualification"] != "research_only_unqualified"
        || service
            .research_publish_multi(&project, &job, current, &new_dir)
            .is_ok()
    {
        return Err("PUBLISH_INVALID".into());
    }
    let hash = result["receipt"]["cases"][1]["receipt"]["artifacts"][0]["digest"]
        .as_str()
        .ok_or("artifact missing")?;
    service.handle(Request::Artifact {
        project_id: project.clone(),
        digest: hash.into(),
    })?;
    if service
        .handle(Request::Artifact {
            project_id: gendesign_contracts::id(),
            digest: hash.into(),
        })
        .is_ok()
    {
        return Err("PROJECT_ISOLATION".into());
    }
    let bundle = dir.path().join("multi-bundle");
    service.research_export_multi(&project, &job, &bundle)?;
    let verified = gendesign_artifacts::research_multicase_bundle::verify_bundle(&bundle)?;
    if let Some(cli) = &field_cli {
        let replay = std::process::Command::new(cli)
            .arg("inspect-research-boundary-replay")
            .arg(&bundle)
            .output()
            .map_err(|e| e.to_string())?;
        let replay_report: serde_json::Value =
            serde_json::from_slice(&replay.stdout).map_err(|e| e.to_string())?;
        if !replay.status.success()
            || replay_report["replay_status"] != "no_requests_replayed"
            || replay_report["replayed_cases"] != serde_json::json!([])
            || replay_report["cases_without_requests"]
                != serde_json::json!(["positive", "negative"])
            || replay_report["qualification"] != "research_only_unqualified"
        {
            return Err("BOUNDARY_REPLAY_ABSENT_REQUESTS_INVALID".into());
        }
        for (case_index, name) in ["positive", "negative"].into_iter().enumerate() {
            let displacement = fs::read(
                bundle
                    .join("worker")
                    .join(format!("case-{case_index:03}"))
                    .join("displacement-000000.bin"),
            )
            .map_err(|e| e.to_string())?;
            let mut expected_max = (0_usize, -1.0_f64);
            for (index, record) in displacement.as_chunks::<24>().0.iter().enumerate() {
                let values: Vec<f64> = record
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|x| f64::from_le_bytes(*x))
                    .collect();
                let magnitude = values[0].hypot(values[1]).hypot(values[2]);
                if magnitude > expected_max.1 {
                    expected_max = (index, magnitude);
                }
            }
            let output = std::process::Command::new(cli)
                .arg("inspect-research-displacement-extrema")
                .arg(&bundle)
                .arg(name)
                .output()
                .map_err(|e| e.to_string())?;
            let observed: serde_json::Value =
                serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
            if !output.status.success()
                || observed["case_id"] != name
                || observed["record_index"] != expected_max.0
                || observed["mesh_entity"]["coordinates_m"]
                    != serde_json::json!(nodes[expected_max.0])
                || observed["magnitude_m"]
                    .as_f64()
                    .is_none_or(|v| (v - expected_max.1).abs() > 1e-15)
                || observed["analysis_admitted"] != false
            {
                return Err("MULTI_DISPLACEMENT_EXTREMA_INVALID".into());
            }
            for (quantity, components, units) in [
                ("displacement", 3, "m"),
                ("reaction", 3, "N"),
                ("stress", 6, "Pa"),
                ("strain", 6, "1"),
            ] {
                let bytes = fs::read(
                    bundle
                        .join("worker")
                        .join(format!("case-{case_index:03}"))
                        .join(format!("{quantity}-000000.bin")),
                )
                .map_err(|e| e.to_string())?;
                for record in [0usize, 7] {
                    let output = std::process::Command::new(cli)
                        .arg("inspect-research-field")
                        .arg(&bundle)
                        .args([name, quantity, &record.to_string()])
                        .output()
                        .map_err(|e| e.to_string())?;
                    let field: serde_json::Value =
                        serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
                    let start = record * components * 8;
                    let expected: Vec<f64> = bytes[start..start + components * 8]
                        .as_chunks::<8>()
                        .0
                        .iter()
                        .map(|v| f64::from_le_bytes(*v))
                        .collect();
                    if !output.status.success()
                        || field["case_id"] != name
                        || field["units"] != units
                        || field["record_index"] != record
                        || field["values"] != serde_json::json!(expected)
                    {
                        return Err("MULTI_FIELD_CLI_INVALID".into());
                    }
                    if quantity == "displacement" || quantity == "reaction" {
                        if field["mesh_entity"]["node_index"] != record
                            || field["mesh_entity"]["coordinates_m"]
                                != serde_json::json!(nodes[record])
                        {
                            return Err("MULTI_NODE_ENTITY_INVALID".into());
                        }
                    } else if field["mesh_entity"]["cell_index"] != 0
                        || field["mesh_entity"]["reference_coordinates_kind"]
                            != "hex8_reference_xyz"
                    {
                        return Err("MULTI_POINT_ENTITY_INVALID".into());
                    }
                }
            }
            let output = std::process::Command::new(cli)
                .arg("inspect-research-summary")
                .arg(&bundle)
                .arg(name)
                .output()
                .map_err(|e| e.to_string())?;
            let observed: serde_json::Value =
                serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
            let raw = fs::read(
                bundle
                    .join("worker")
                    .join(format!("case-{case_index:03}"))
                    .join("summary.json"),
            )
            .map_err(|e| e.to_string())?;
            let expected: serde_json::Value =
                serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
            if !output.status.success()
                || observed["case_id"] != name
                || observed["project_id"] != project
                || observed["study_id"] != verified["revision"]["study"]["study_id"]
                || observed["summary"] != expected
            {
                return Err("MULTI_SUMMARY_CLI_INVALID".into());
            }
        }
        if std::process::Command::new(cli)
            .arg("inspect-research-summary")
            .arg(&bundle)
            .arg("missing")
            .output()
            .map_err(|e| e.to_string())?
            .status
            .success()
        {
            return Err("MULTI_SUMMARY_WRONG_CASE_ACCEPTED".into());
        }
    }
    if verified["result"]["job_id"] != job
        || verified["result"]["generation"] != current
        || verified["result"]["evidence_scope"] != gendesign_artifacts::research_input_scope()
        || service
            .research_export_multi(&project, &job, &bundle)
            .is_ok()
    {
        return Err("BUNDLE_IDENTITY_OR_OVERWRITE".into());
    }
    let manifest_path = bundle.join("manifest.json");
    let original_manifest = fs::read(&manifest_path).map_err(|e| e.to_string())?;
    let mut changed: serde_json::Value =
        serde_json::from_slice(&original_manifest).map_err(|e| e.to_string())?;
    changed["result"]["evidence_scope"]["mesh_to_captured_geometry"] =
        serde_json::json!("verified");
    fs::write(
        &manifest_path,
        serde_json::to_vec(&changed).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if gendesign_artifacts::research_multicase_bundle::verify_bundle(&bundle).is_ok() {
        return Err("FALSE_SCOPE_ACCEPTED".into());
    }
    changed["result"]
        .as_object_mut()
        .ok_or("INVALID_RESULT")?
        .remove("evidence_scope");
    fs::write(
        &manifest_path,
        serde_json::to_vec(&changed).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    gendesign_artifacts::research_multicase_bundle::verify_bundle(&bundle)?;
    fs::write(&manifest_path, original_manifest).map_err(|e| e.to_string())?;
    if service
        .research_export_multi(
            &gendesign_contracts::id(),
            &job,
            &dir.path().join("wrong-project"),
        )
        .is_ok()
    {
        return Err("BUNDLE_PROJECT_ISOLATION".into());
    }
    let chunk = bundle.join("worker/case-001/stress-000000.bin");
    let mut bytes = fs::read(&chunk).map_err(|e| e.to_string())?;
    bytes[0] ^= 1;
    fs::write(&chunk, bytes).map_err(|e| e.to_string())?;
    if gendesign_artifacts::research_multicase_bundle::verify_bundle(&bundle).is_ok() {
        return Err("BUNDLE_CORRUPTION_ACCEPTED".into());
    }
    if let Some(cli) = &field_cli
        && std::process::Command::new(cli)
            .arg("inspect-research-boundary-replay")
            .arg(&bundle)
            .output()
            .map_err(|e| e.to_string())?
            .status
            .success()
    {
        return Err("BOUNDARY_REPLAY_CORRUPT_BUNDLE_ACCEPTED".into());
    }
    if let Some(cli) = &field_cli
        && std::process::Command::new(cli)
            .arg("inspect-research-displacement-extrema")
            .arg(&bundle)
            .arg("positive")
            .output()
            .map_err(|e| e.to_string())?
            .status
            .success()
    {
        return Err("EXTREMA_CORRUPT_BUNDLE_ACCEPTED".into());
    }
    let supervised = service.research_submit_multi(&project, &id, &input)?;
    let outcome = service.research_run_multi(&project, &supervised, &direct)?;
    if outcome["qualification"] != "research_only_unqualified"
        || service.research_status(&project, &supervised)?["state"] != "completed"
    {
        return Err("SUPERVISED_MULTI_FAILED".into());
    }
    if env::var_os("GENDESIGN_TEST_INVALID_LIMIT_WORKER").is_some() {
        let reopened = Service::open(dir.path())?;
        let status = reopened.research_status(&project, &supervised)?;
        let history = reopened.research_attempt_history(&project, &supervised)?;
        if status["last_attempt"]["virtual_limit_request_status"] != "requested"
            || status["last_attempt"]["requested_virtual_limit_bytes"] != 134_217_728_u64
            || history["attempts"][0]["virtual_limit_request_status"] != "requested"
            || history["attempts"][0]["requested_virtual_limit_bytes"] != 134_217_728_u64
        {
            return Err("RESOURCE_REQUEST_HISTORY_INVALID".into());
        }
    }
    let failed = service.research_submit_multi(&project, &id, &input)?;
    if service
        .research_run_multi(&project, &failed, std::path::Path::new("/bin/false"))
        .is_ok()
        || service.research_status(&project, &failed)?["state"] != "failed"
    {
        return Err("SUPERVISED_MULTI_FAILURE_NOT_RECORDED".into());
    }
    use std::os::unix::fs::PermissionsExt;
    let slow = dir.path().join("slow-multicase-worker");
    fs::write(&slow, b"#!/bin/sh\nexec sleep 30\n").map_err(|e| e.to_string())?;
    fs::set_permissions(&slow, fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    let timed = service.research_submit_multi(&project, &id, &input)?;
    if service
        .research_run_multi_with_timeout(&project, &timed, &slow, std::time::Duration::ZERO)
        .is_ok()
        || service.research_status(&project, &timed)?["state"] != "queued"
    {
        return Err("INVALID_TIMEOUT_ACCEPTED".into());
    }
    if service
        .research_run_multi_with_timeout(
            &project,
            &timed,
            &slow,
            std::time::Duration::from_millis(100),
        )
        .err()
        .as_deref()
        != Some("RESEARCH_WORKER_TIMEOUT")
        || service.research_status(&project, &timed)?["state"] != "failed"
        || service
            .research_publish_multi(&project, &timed, 1, &dir.path().join("missing-output"))
            .is_ok()
    {
        return Err("WORKER_TIMEOUT_NOT_FENCED".into());
    }
    let timed_pid: u32 = fs::read_to_string(
        dir.path()
            .join("research-attempts")
            .join(&timed)
            .join("1/worker.pid"),
    )
    .map_err(|e| e.to_string())?
    .parse()
    .map_err(|e: std::num::ParseIntError| e.to_string())?;
    if std::path::Path::new(&format!("/proc/{timed_pid}")).exists() {
        return Err("TIMED_WORKER_NOT_REAPED".into());
    }
    let reopened = Service::open(dir.path())?;
    let timed_status = reopened.research_status(&project, &timed)?;
    if timed_status["last_attempt"]["generation"] != 1
        || timed_status["last_attempt"]["timeout_ns"] != 100_000_000
        || timed_status["last_attempt"]["failure_kind"] != "timeout"
    {
        return Err("WORKER_TIMEOUT_NOT_RETAINED".into());
    }
    let shutdown_job = service.research_submit_multi(&project, &id, &input)?;
    let scheduler = service.start_research_scheduler(&slow)?;
    let shutdown_pid_path = dir
        .path()
        .join("research-attempts")
        .join(&shutdown_job)
        .join("1/worker.pid");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let shutdown_pid: u32 = loop {
        if let Some(pid) = fs::read_to_string(&shutdown_pid_path)
            .ok()
            .and_then(|s| s.parse().ok())
        {
            break pid;
        }
        if std::time::Instant::now() >= deadline {
            return Err("SCHEDULER_WORKER_NOT_STARTED".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let stop_started = std::time::Instant::now();
    scheduler.stop()?;
    let shutdown_status = service.research_status(&project, &shutdown_job)?;
    if stop_started.elapsed() > std::time::Duration::from_secs(5)
        || shutdown_status["state"] != "interrupted"
        || shutdown_status["generation"] != 2
        || shutdown_status["last_attempt"]["failure_kind"] != "scheduler_stop"
        || std::path::Path::new(&format!("/proc/{shutdown_pid}")).exists()
        || service
            .research_publish_multi(
                &project,
                &shutdown_job,
                1,
                &dir.path().join("missing-output"),
            )
            .is_ok()
    {
        return Err("SCHEDULER_STOP_NOT_FENCED_OR_REAPED".into());
    }
    service.research_retry(&project, &shutdown_job)?;
    service.research_run_multi(&project, &shutdown_job, &direct)?;
    let retried = service.research_status(&project, &shutdown_job)?;
    if retried["state"] != "completed" || retried["generation"] != 3 {
        return Err("SCHEDULER_STOP_RETRY_FAILED".into());
    }
    let stopped = service.research_submit_multi(&project, &id, &input)?;
    let cloned = service.clone();
    let p = project.clone();
    let j = stopped.clone();
    let task = std::thread::spawn(move || cloned.research_run_multi(&p, &j, &slow));
    let pid_path = dir
        .path()
        .join("research-attempts")
        .join(&stopped)
        .join("1/worker.pid");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let pid: u32 = loop {
        if let Some(pid) = fs::read_to_string(&pid_path)
            .ok()
            .and_then(|s| s.parse().ok())
        {
            break pid;
        }
        if std::time::Instant::now() >= deadline {
            return Err("MULTI_WORKER_NOT_STARTED".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    service.research_cancel(&project, &stopped)?;
    if task
        .join()
        .map_err(|_| "MULTI_SUPERVISOR_PANICKED")?
        .is_ok()
        || service.research_status(&project, &stopped)?["state"] != "cancelled"
        || std::path::Path::new(&format!("/proc/{pid}")).exists()
    {
        return Err("MULTI_CANCELLATION_FAILED".into());
    }
    let cancelled_status = Service::open(dir.path())?.research_status(&project, &stopped)?;
    if cancelled_status["last_attempt"]["generation"] != 1
        || cancelled_status["last_attempt"]["timeout_ns"] != 3_600_000_000_000u64
        || !cancelled_status["last_attempt"]["failure_kind"].is_null()
    {
        return Err("CANCELLATION_ATTEMPT_METADATA_INVALID".into());
    }
    // Flood beyond the retained stderr limit before cancelling the direct child.
    let noisy = dir.path().join("noisy-multicase-worker");
    fs::write(&noisy, b"#!/usr/bin/python3\nimport os,sys,time\nsys.stderr.buffer.write(b'x'*(2*1024*1024))\nsys.stderr.buffer.flush()\nopen(os.path.join(os.path.dirname(sys.argv[1]),'flood-ready'),'w').close()\ntime.sleep(30)\n").map_err(|e| e.to_string())?;
    fs::set_permissions(&noisy, fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    let noisy_job = service.research_submit_multi(&project, &id, &input)?;
    let cloned = service.clone();
    let p = project.clone();
    let j = noisy_job.clone();
    let noisy_task = std::thread::spawn(move || cloned.research_run_multi(&p, &j, &noisy));
    let noisy_root = dir
        .path()
        .join("research-attempts")
        .join(&noisy_job)
        .join("1");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !noisy_root.join("flood-ready").exists() {
        if std::time::Instant::now() >= deadline {
            service.research_cancel(&project, &noisy_job)?;
            let _ = noisy_task.join();
            return Err("NOISY_WORKER_DID_NOT_DRAIN".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let noisy_pid: u32 = fs::read_to_string(noisy_root.join("worker.pid"))
        .map_err(|e| e.to_string())?
        .parse()
        .map_err(|e: std::num::ParseIntError| e.to_string())?;
    service.research_cancel(&project, &noisy_job)?;
    if noisy_task
        .join()
        .map_err(|_| "NOISY_SUPERVISOR_PANICKED")?
        .is_ok()
        || service.research_status(&project, &noisy_job)?["state"] != "cancelled"
        || std::path::Path::new(&format!("/proc/{noisy_pid}")).exists()
        || fs::metadata(noisy_root.join("worker.stderr"))
            .map_err(|e| e.to_string())?
            .len()
            != 1024 * 1024
    {
        return Err("NOISY_WORKER_CANCELLATION_FAILED".into());
    }
    let noisy_fail = dir.path().join("noisy-failing-worker");
    fs::write(&noisy_fail, b"#!/usr/bin/python3\nimport sys\nsys.stderr.buffer.write(b'y'*(2*1024*1024))\nsys.stderr.buffer.flush()\nsys.exit(23)\n").map_err(|e| e.to_string())?;
    fs::set_permissions(&noisy_fail, fs::Permissions::from_mode(0o700))
        .map_err(|e| e.to_string())?;
    let noisy_failed = service.research_submit_multi(&project, &id, &input)?;
    if service
        .research_run_multi(&project, &noisy_failed, &noisy_fail)
        .is_ok()
        || service.research_status(&project, &noisy_failed)?["state"] != "failed"
        || fs::metadata(
            dir.path()
                .join("research-attempts")
                .join(&noisy_failed)
                .join("1/worker.stderr"),
        )
        .map_err(|e| e.to_string())?
        .len()
            != 1024 * 1024
    {
        return Err("NOISY_WORKER_FAILURE_LOG_INCOMPLETE".into());
    }
    if service.research_status(&project, &noisy_failed)?["last_attempt"]["failure_kind"]
        != "worker_exit"
    {
        return Err("WORKER_EXIT_REASON_NOT_RETAINED".into());
    }
    let cancelled = service.research_submit_multi(&project, &id, &input)?;
    let (generation, out) = execute(&cancelled, "cancel")?;
    service.research_cancel(&project, &cancelled)?;
    if service
        .research_publish_multi(&project, &cancelled, generation, &out)
        .is_ok()
    {
        return Err("CANCELLED_PUBLISHED".into());
    }
    // Queued entries survive reopen; cancellation removes eligibility without
    // deleting history. The explicit consumer is not an automatic scheduler.
    let skipped = service.research_submit_multi(&project, &id, &input)?;
    service.research_cancel(&project, &skipped)?;
    let first = service.research_submit_multi(&project, &id, &input)?;
    let second = service.research_submit_multi(&project, &id, &input)?;
    let queue = Service::open(dir.path())?;
    for expected in [&first, &second] {
        let result = queue
            .research_run_next_multi(&direct)?
            .ok_or("QUEUE_EMPTY")?;
        if result["job_id"] != *expected
            || result["qualification"] != "research_only_unqualified"
            || queue.research_status(&project, expected)?["state"] != "completed"
        {
            return Err("QUEUE_FIFO_FAILED".into());
        }
    }
    if queue.research_run_next_multi(&direct)?.is_some()
        || queue.research_status(&project, &skipped)?["state"] != "cancelled"
    {
        return Err("QUEUE_CANCELLATION_FAILED".into());
    }
    let interrupted_queue = service.research_submit_multi(&project, &id, &input)?;
    let old_attempt = service.research_start(&project, &interrupted_queue)?;
    service.recover()?;
    if service.research_status(&project, &interrupted_queue)?["state"] != "interrupted"
        || queue.research_run_next_multi(&direct)?.is_some()
    {
        return Err("QUEUE_INTERRUPTED_ELIGIBLE".into());
    }
    let retry = service.handle(Request::ResearchRetry {
        project_id: project.clone(),
        job_id: interrupted_queue.clone(),
    })?;
    if retry["state"] != "queued" || retry["qualification"] != "research_only_unqualified" {
        return Err("PROTOCOL_RETRY_INVALID".into());
    }
    let retried = queue
        .research_run_next_multi(&direct)?
        .ok_or("QUEUE_RETRY_MISSING")?;
    if retried["job_id"] != interrupted_queue
        || service.research_status(&project, &interrupted_queue)?["generation"]
            .as_u64()
            .ok_or("generation missing")?
            <= old_attempt["generation"]
                .as_u64()
                .ok_or("old generation missing")?
    {
        return Err("QUEUE_RETRY_FENCE_FAILED".into());
    }
    let raced = service.research_submit_multi(&project, &id, &input)?;
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
    let mut consumers = Vec::new();
    for _ in 0..2 {
        let service = service.clone();
        let direct = direct.clone();
        let barrier = barrier.clone();
        consumers.push(std::thread::spawn(move || {
            barrier.wait();
            service.research_run_next_multi(&direct)
        }));
    }
    barrier.wait();
    let mut completed = 0;
    for consumer in consumers {
        match consumer.join().map_err(|_| "QUEUE_CONSUMER_PANICKED")? {
            Ok(Some(value)) if value["job_id"] == raced => completed += 1,
            Ok(None) => {}
            Err(e) if e == "RESEARCH_JOB_NOT_QUEUED" => {}
            _ => return Err("QUEUE_CONSUMER_RACE_INVALID".into()),
        }
    }
    if completed != 1
        || service.research_status(&project, &raced)?["generation"] != 1
        || service.research_status(&project, &raced)?["state"] != "completed"
    {
        return Err("QUEUE_FENCING_FAILED".into());
    }
    #[cfg(feature = "test-hooks")]
    {
        let deferred = service.research_submit_multi(&project, &id, &input)?;
        let following = service.research_submit_multi(&project, &id, &input)?;
        let marker = service.root.join(format!("research-test-defer-{deferred}"));
        fs::write(&marker, b"test only").map_err(|e| e.to_string())?;
        if service.research_run_next_multi(&direct).err().as_deref()
            != Some("RESEARCH_TEST_TRANSIENT")
        {
            return Err("TRANSIENT_NOT_OBSERVED".into());
        }
        let saved = Service::open(dir.path())?.research_status(&project, &deferred)?;
        if saved["state"] != "queued" || saved["queue_backoff"]["failures"] != 1 {
            return Err("BACKOFF_NOT_DURABLE".into());
        }
        let next = service
            .research_run_next_multi(&direct)?
            .ok_or("FOLLOWING_NOT_RUN")?;
        if next["job_id"] != following {
            return Err("BACKOFF_BLOCKED_QUEUE".into());
        }
        fs::remove_file(&marker).map_err(|e| e.to_string())?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
        loop {
            if let Some(value) = service.research_run_next_multi(&direct)? {
                if value["job_id"] != deferred {
                    return Err("BACKOFF_WRONG_JOB".into());
                }
                break;
            }
            if std::time::Instant::now() >= deadline {
                return Err("BACKOFF_RETRY_TIMEOUT".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if !service.research_status(&project, &deferred)?["queue_backoff"].is_null() {
            return Err("BACKOFF_NOT_CLEARED_ON_START".into());
        }
        let cancelled_deferred = service.research_submit_multi(&project, &id, &input)?;
        let marker = service
            .root
            .join(format!("research-test-defer-{cancelled_deferred}"));
        fs::write(&marker, b"test only").map_err(|e| e.to_string())?;
        if service.research_run_next_multi(&direct).err().as_deref()
            != Some("RESEARCH_TEST_TRANSIENT")
        {
            return Err("CANCEL_BACKOFF_NOT_OBSERVED".into());
        }
        service.research_cancel(&project, &cancelled_deferred)?;
        let cancelled = service.research_status(&project, &cancelled_deferred)?;
        if cancelled["state"] != "cancelled" || !cancelled["queue_backoff"].is_null() {
            return Err("CANCEL_BACKOFF_NOT_CLEARED".into());
        }
        fs::remove_file(marker).map_err(|e| e.to_string())?;
    }
    let mut bad_input = input.clone();
    bad_input.extend_from_slice(b"\n  ");
    let poison = service.research_submit_multi(&project, &id, &bad_input)?;
    let following = service.research_submit_multi(&project, &id, &input)?;
    let bad_digest = gendesign_contracts::digest(&bad_input);
    fs::write(service.store.path(&bad_digest)?, b"corrupt").map_err(|e| e.to_string())?;
    let consumer = service.start_research_scheduler(&direct)?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let bad = service.research_status(&project, &poison)?;
        let good = service.research_status(&project, &following)?;
        if bad["state"] == "failed" && good["state"] == "completed" {
            if bad["last_queue_failure"]["kind"] != "ARTIFACT_CORRUPT"
                || bad["last_queue_failure"]["generation"] != 1
                || !bad["last_attempt"].is_null()
            {
                return Err("QUEUE_FAILURE_METADATA_INVALID".into());
            }
            break;
        }
        if good["state"] == "failed" || std::time::Instant::now() >= deadline {
            return Err("QUEUE_POISON_BLOCKED".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    consumer.stop()?;
    let reopened_poison = Service::open(dir.path())?.research_status(&project, &poison)?;
    if reopened_poison["last_queue_failure"]["kind"] != "ARTIFACT_CORRUPT"
        || reopened_poison["state"] != "failed"
    {
        return Err("QUEUE_FAILURE_NOT_DURABLE".into());
    }
    let mut missing_input = input.clone();
    missing_input.extend_from_slice(b" \n ");
    let missing = service.research_submit_multi(&project, &id, &missing_input)?;
    let after_missing = service.research_submit_multi(&project, &id, &input)?;
    fs::remove_file(
        service
            .store
            .path(&gendesign_contracts::digest(&missing_input))?,
    )
    .map_err(|e| e.to_string())?;
    let missing_result = service
        .research_run_next_multi(&direct)?
        .ok_or("MISSING_NOT_CONSUMED")?;
    if missing_result["job_id"] != missing || missing_result["failure_kind"] != "ARTIFACT_MISSING" {
        return Err("MISSING_NOT_QUARANTINED".into());
    }
    let following_result = service
        .research_run_next_multi(&direct)?
        .ok_or("FOLLOWING_NOT_CONSUMED")?;
    if following_result["job_id"] != after_missing
        || service.research_status(&project, &after_missing)?["state"] != "completed"
    {
        return Err("MISSING_BLOCKED_QUEUE".into());
    }
    if service
        .start_research_scheduler(std::path::Path::new("/definitely-missing-worker"))
        .is_ok()
    {
        return Err("MISSING_SCHEDULER_WORKER_ACCEPTED".into());
    }
    let protocol_request = Request::ResearchSubmitMulti {
        project_id: project.clone(),
        revision_id: id.clone(),
        idempotency_key: "research-protocol-fixture".into(),
        input: input.clone(),
    };
    let protocol_wire = gendesign_contracts::canonical(&protocol_request)?;
    let submit =
        service.handle(serde_json::from_slice(&protocol_wire).map_err(|e| e.to_string())?)?;
    let automatic_first = submit["job_id"]
        .as_str()
        .ok_or("protocol job missing")?
        .to_owned();
    if submit["analysis_admitted"] != false
        || submit["deduplicated"] != false
        || submit["project_id"] != project
        || submit["study_id"] != study_id
        || submit["revision_id"] != id
    {
        return Err("PROTOCOL_SUBMIT_INVALID".into());
    }
    let duplicate = service.handle(protocol_request.clone())?;
    if duplicate["job_id"] != automatic_first || duplicate["deduplicated"] != true {
        return Err("PROTOCOL_IDEMPOTENCY_FAILED".into());
    }
    let mut changed_bytes = input.clone();
    changed_bytes.push(b' ');
    let conflict = Request::ResearchSubmitMulti {
        project_id: project.clone(),
        revision_id: id.clone(),
        idempotency_key: "research-protocol-fixture".into(),
        input: changed_bytes,
    };
    if service.handle(conflict).err().as_deref() != Some("RESEARCH_IDEMPOTENCY_CONFLICT") {
        return Err("PROTOCOL_CONFLICT_FAILED".into());
    }
    if service
        .handle(Request::ResearchStatus {
            project_id: gendesign_contracts::id(),
            job_id: automatic_first.clone(),
        })
        .is_ok()
    {
        return Err("PROTOCOL_PROJECT_ISOLATION_FAILED".into());
    }
    let automatic_second = service.research_submit_multi(&project, &id, &input)?;
    let scheduler = service.start_research_scheduler(&direct)?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let one = service.handle(Request::ResearchStatus {
            project_id: project.clone(),
            job_id: automatic_first.clone(),
        })?;
        let two = service.research_status(&project, &automatic_second)?;
        if one["analysis_admitted"] != false || one["qualification"] != "research_only_unqualified"
        {
            return Err("PROTOCOL_STATUS_QUALIFICATION_INVALID".into());
        }
        if one["state"] == "completed" && two["state"] == "completed" {
            break;
        }
        if one["state"] == "failed"
            || two["state"] == "failed"
            || std::time::Instant::now() >= deadline
        {
            return Err("AUTOMATIC_SCHEDULER_FAILED".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    scheduler.stop()?;
    let client_bundle = dir.path().join("client-bundle");
    let client_receipt = research_export_client::export(
        &project,
        &automatic_first,
        Some(&study_id),
        &client_bundle,
        |req| service.handle(req),
    )?;
    if client_receipt["verified"] != true
        || client_receipt["analysis_admitted"] != false
        || client_receipt["job_id"] != automatic_first
        || gendesign_artifacts::research_multicase_bundle::verify_bundle(&client_bundle).is_err()
    {
        return Err("CLIENT_EXPORT_FAILED".into());
    }
    if research_export_client::export(
        &project,
        &automatic_first,
        Some(&study_id),
        &client_bundle,
        |req| service.handle(req),
    )
    .is_ok()
    {
        return Err("CLIENT_OVERWRITE_ACCEPTED".into());
    }
    let wrong_study_dest = dir.path().join("client-wrong-study");
    let mut fetched_blob = false;
    let wrong_study = gendesign_contracts::id();
    if research_export_client::export(
        &project,
        &automatic_first,
        Some(&wrong_study),
        &wrong_study_dest,
        |req| {
            fetched_blob |= matches!(req, Request::Artifact { .. });
            service.handle(req)
        },
    )
    .is_ok()
        || fetched_blob
        || wrong_study_dest.exists()
    {
        return Err("CLIENT_WRONG_STUDY_ACCEPTED".into());
    }
    let corrupt_dest = dir.path().join("client-corrupt");
    if research_export_client::export(
        &project,
        &automatic_first,
        Some(&study_id),
        &corrupt_dest,
        |req| {
            let is_blob = matches!(req, Request::Artifact { .. });
            let mut response = service.handle(req)?;
            if is_blob {
                let byte = response["bytes"][0].as_u64().ok_or("missing byte")?;
                response["bytes"][0] = serde_json::json!(byte ^ 1);
            }
            Ok(response)
        },
    )
    .is_ok()
        || corrupt_dest.exists()
    {
        return Err("CLIENT_CORRUPTION_ACCEPTED".into());
    }
    let missing_dest = dir.path().join("client-missing");
    if research_export_client::export(
        &project,
        &automatic_first,
        Some(&study_id),
        &missing_dest,
        |req| {
            let is_descriptor = matches!(req, Request::ResearchExportDescriptor { .. });
            let mut response = service.handle(req)?;
            if is_descriptor {
                response["blob_digests"]
                    .as_array_mut()
                    .ok_or("bad descriptor")?
                    .pop();
            }
            Ok(response)
        },
    )
    .is_ok()
        || missing_dest.exists()
    {
        return Err("CLIENT_MISSING_BLOB_ACCEPTED".into());
    }
    if research_export_client::export(
        &gendesign_contracts::id(),
        &automatic_first,
        Some(&study_id),
        &dir.path().join("client-wrong-project"),
        |req| service.handle(req),
    )
    .is_ok()
    {
        return Err("CLIENT_WRONG_PROJECT_ACCEPTED".into());
    }
    let after_stop = service.research_submit_multi(&project, &id, &input)?;
    std::thread::sleep(std::time::Duration::from_millis(150));
    if service.research_status(&project, &after_stop)?["state"] != "queued" {
        return Err("SCHEDULER_STOP_FAILED".into());
    }
    let cancel = service.handle(Request::ResearchCancel {
        project_id: project.clone(),
        job_id: after_stop.clone(),
    })?;
    if cancel["state"] != "cancelled"
        || service
            .handle(Request::ResearchRetry {
                project_id: project.clone(),
                job_id: after_stop,
            })
            .is_ok()
    {
        return Err("PROTOCOL_CANCEL_OR_RETRY_INVALID".into());
    }
    println!(
        "{}",
        serde_json::json!({"transient_backoff_test_enabled":cfg!(feature="test-hooks"),"missing_queue_input_quarantined_and_next_completed":true,"corrupt_queue_input_quarantined_and_next_completed":true,"queue_failure_durable":true,"displacement_extrema_cli_test_enabled":field_cli.is_some(),"client_wrong_study_refused_before_download":true,"client_bundle_download_verified":true,"client_corruption_missing_overwrite_and_wrong_project_refused":true,"protocol_submission_status_cancel_and_idempotency":true,"automatic_scheduler_two_jobs_and_stop":true,"active_scheduler_stop_interrupts_reaps_fences_and_retries":true,"missing_worker_refused":true,"queue_interrupted_requires_retry":true,"queue_retry_generation_fenced":true,"queue_fifo_and_reopen":true,"queue_skips_cancelled":true,"concurrent_consumers_one_attempt":true,"supervisor_refused_without_start":true,"recovery_fenced_old_generation":true,"old_result_replay_refused":true,"current_published":true,"duplicate_refused":true,"project_isolation":true,"cancelled_publication_refused":true,"direct_supervised_completion":true,"direct_supervised_failure":true,"direct_child_cancellation_reaped":true,"noisy_direct_child_drained_bounded_and_reaped":true,"noisy_failed_child_log_complete":true,"timeout_fenced_and_child_reaped":true,"bundle_verified":true,"bundle_overwrite_refused":true,"bundle_project_isolation":true,"bundle_corruption_refused":true,"scope_claim_tampering_refused":true,"legacy_scope_missing_accepted":true,"qualification":"research_only_unqualified"})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
