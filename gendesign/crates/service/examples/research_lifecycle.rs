//! Exercise service admission on an existing exact Stage 1 export, without sockets.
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
    let case_file = PathBuf::from(a.next().ok_or("tetra fixture required")?);
    let worker = PathBuf::from(a.next().ok_or("worker executable required")?);
    let field_cli = a.next().map(PathBuf::from);
    let fixture: serde_json::Value =
        serde_json::from_slice(&fs::read(case_file).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let input = gendesign_contracts::canonical(
        &serde_json::json!({"schema_version":1,"revision_id":id,"source_surface_sha256":preflight["surface_sha256"],"process_sha256":preflight["process_sha256"],"experimental_unqualified":true,"case":fixture["case"]}),
    )?;
    let execute = |job: &str, index: &str| -> Result<(u64, PathBuf), String> {
        let attempt = service.research_start(&project, job)?;
        let generation = attempt["generation"].as_u64().ok_or("generation")?;
        let hash = attempt["attempt_sha256"].as_str().ok_or("attempt digest")?;
        let path = dir.path().join(format!("input-{index}.json"));
        fs::write(&path, service.store.read(hash)?).map_err(|e| e.to_string())?;
        let output = dir.path().join(format!("result-{index}"));
        let status = std::process::Command::new(&worker)
            .arg(&path)
            .arg(&output)
            .output()
            .map_err(|e| e.to_string())?;
        if !status.status.success() {
            return Err(String::from_utf8_lossy(&status.stderr).into_owned());
        }
        Ok((generation, output))
    };
    let cancelled = service.research_submit(&project, &id, &input)?;
    let (cgen, cdir) = execute(&cancelled, "cancelled")?;
    service.research_cancel(&project, &cancelled)?;
    if service
        .research_publish(&project, &cancelled, cgen, &cdir)
        .is_ok()
    {
        return Err("CANCELLED_PUBLISHED".into());
    }
    let cancelled_chunk = fs::read(cdir.join("stress-000000.bin")).map_err(|e| e.to_string())?;
    if service
        .handle(Request::Artifact {
            project_id: project.clone(),
            digest: gendesign_contracts::digest(&cancelled_chunk),
        })
        .is_ok()
    {
        return Err("CANCELLED_BLOB_VISIBLE".into());
    }
    let job = service.research_submit(&project, &id, &input)?;
    let (old, old_dir) = execute(&job, "old")?;
    service.recover()?;
    if service
        .research_publish(&project, &job, old, &old_dir)
        .is_ok()
    {
        return Err("RECOVERED_ATTEMPT_PUBLISHED".into());
    }
    service.research_retry(&project, &job)?;
    let (current, new_dir) = execute(&job, "new")?;
    if current <= old
        || service
            .research_publish(&project, &job, current, &old_dir)
            .is_ok()
    {
        return Err("OLD_OUTPUT_REPLAYED".into());
    }
    let result = service.research_publish(&project, &job, current, &new_dir)?;
    if result["qualification"] != "research_only_unqualified"
        || service
            .research_publish(&project, &job, current, &new_dir)
            .is_ok()
    {
        return Err("PUBLICATION_INVARIANT".into());
    }
    let blob = result["receipt"]["artifacts"][0]["digest"]
        .as_str()
        .ok_or("digest")?;
    service.handle(Request::Artifact {
        project_id: project.clone(),
        digest: blob.into(),
    })?;
    if service
        .handle(Request::Artifact {
            project_id: gendesign_contracts::id(),
            digest: blob.into(),
        })
        .is_ok()
    {
        return Err("PROJECT_ISOLATION".into());
    }
    // Emulate a legacy Tet4 manifest and refuse an incomplete extension.
    let legacy = service.research_submit(&project, &id, &input)?;
    let (legacy_generation, legacy_dir) = execute(&legacy, "legacy")?;
    let legacy_manifest = legacy_dir.join("manifest.json");
    let mut top: serde_json::Value =
        serde_json::from_slice(&fs::read(&legacy_manifest).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    top.as_object_mut()
        .ok_or("LEGACY_MANIFEST_INVALID")?
        .remove("summary_sha256");
    fs::write(
        &legacy_manifest,
        serde_json::to_vec(&top).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if service
        .research_publish(&project, &legacy, legacy_generation, &legacy_dir)
        .is_ok()
    {
        return Err("TETRA_PARTIAL_EXTENSION_ACCEPTED".into());
    }
    top["chunked_fields"]
        .as_object_mut()
        .ok_or("LEGACY_MANIFEST_INVALID")?
        .remove("reaction");
    fs::write(
        &legacy_manifest,
        serde_json::to_vec(&top).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    service.research_publish(&project, &legacy, legacy_generation, &legacy_dir)?;
    let legacy_bundle = dir.path().join("legacy-tetra-bundle");
    service.research_export(&project, &legacy, &legacy_bundle)?;
    gendesign_artifacts::research_bundle::verify_bundle(&legacy_bundle)?;
    if legacy_bundle.join("worker/reaction.manifest.json").exists()
        || legacy_bundle.join("worker/summary.json").exists()
    {
        return Err("TETRA_LEGACY_EXPORT_INVALID".into());
    }
    if let Some(cli) = &field_cli {
        let output = std::process::Command::new(cli)
            .arg("inspect-research-summary")
            .arg(&legacy_bundle)
            .arg("experimental-case-1")
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success()
            || !String::from_utf8_lossy(&output.stderr).contains("RESEARCH_SUMMARY_UNAVAILABLE")
        {
            return Err("TETRA_LEGACY_SUMMARY_INVALID".into());
        }
    }
    let supervised = service.research_submit(&project, &id, &input)?;
    let outcome = service.research_run(&project, &supervised, &worker)?;
    if outcome["qualification"] != "research_only_unqualified"
        || service.research_status(&project, &supervised)?["state"] != "completed"
    {
        return Err("SUPERVISED_COMPLETION_FAILED".into());
    }
    if let Some(cli) = &field_cli {
        let bundle = dir.path().join("tetra-field-bundle");
        service.research_export(&project, &supervised, &bundle)?;
        if let Some(destination) = env::var_os("GENDESIGN_TEST_TETRA_EXPORT") {
            service.research_export(&project, &supervised, &PathBuf::from(destination))?;
        }
        for (quantity, count, units) in [
            ("displacement", 3, "m"),
            ("reaction", 3, "N"),
            ("stress", 6, "Pa"),
            ("strain", 6, "1"),
        ] {
            let output = std::process::Command::new(cli)
                .arg("inspect-research-field")
                .arg(&bundle)
                .args(["experimental-case-1", quantity, "0"])
                .output()
                .map_err(|e| e.to_string())?;
            let field: serde_json::Value =
                serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
            let bytes = fs::read(bundle.join("worker").join(format!("{quantity}-000000.bin")))
                .map_err(|e| e.to_string())?;
            let expected: Vec<f64> = bytes[..count * 8]
                .as_chunks::<8>()
                .0
                .iter()
                .map(|v| f64::from_le_bytes(*v))
                .collect();
            if !output.status.success()
                || field["units"] != units
                || field["values"] != serde_json::json!(expected)
                || ((quantity == "stress" || quantity == "strain")
                    && field["mesh_entity"]["reference_coordinates"]
                        != serde_json::json!([0.25, 0.25, 0.25, 0.25]))
            {
                return Err("TETRA_FIELD_INSPECTION_INVALID".into());
            }
        }
        let summary: serde_json::Value = serde_json::from_slice(
            &fs::read(bundle.join("worker/summary.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        if summary["constraint_work_j"].as_f64().is_none()
            || summary["energy_balance_error_j"].as_f64().is_none()
        {
            return Err("TETRA_ENERGY_SUMMARY_MISSING".into());
        }
        let output = std::process::Command::new(cli)
            .arg("inspect-research-summary")
            .arg(&bundle)
            .arg("experimental-case-1")
            .output()
            .map_err(|e| e.to_string())?;
        let observed: serde_json::Value =
            serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
        if !output.status.success()
            || observed["summary"] != summary
            || observed["analysis_admitted"] != false
        {
            return Err("TETRA_SUMMARY_INSPECTION_INVALID".into());
        }
        let reaction_path = bundle.join("worker/reaction-000000.bin");
        let original = fs::read(&reaction_path).map_err(|e| e.to_string())?;
        let mut damaged = original.clone();
        damaged[0] ^= 1;
        fs::write(&reaction_path, damaged).map_err(|e| e.to_string())?;
        if gendesign_artifacts::research_bundle::verify_bundle(&bundle).is_ok() {
            return Err("TETRA_REACTION_CORRUPTION_ACCEPTED".into());
        }
        fs::write(&reaction_path, original).map_err(|e| e.to_string())?;
        gendesign_artifacts::research_bundle::verify_bundle(&bundle)?;
        let path = bundle.join("worker/summary.json");
        let mut damaged = fs::read(&path).map_err(|e| e.to_string())?;
        damaged[0] ^= 1;
        fs::write(&path, damaged).map_err(|e| e.to_string())?;
        if std::process::Command::new(cli)
            .arg("inspect-research-summary")
            .arg(&bundle)
            .arg("experimental-case-1")
            .output()
            .map_err(|e| e.to_string())?
            .status
            .success()
        {
            return Err("TETRA_CORRUPT_SUMMARY_ACCEPTED".into());
        }
    }
    let failed = service.research_submit(&project, &id, &input)?;
    if service
        .research_run(&project, &failed, std::path::Path::new("/bin/false"))
        .is_ok()
        || service.research_status(&project, &failed)?["state"] != "failed"
    {
        return Err("SUPERVISED_FAILURE_NOT_RECORDED".into());
    }
    use std::os::unix::fs::PermissionsExt;
    let slow = dir.path().join("slow-worker");
    fs::write(&slow, b"#!/bin/sh\nexec sleep 30\n").map_err(|e| e.to_string())?;
    fs::set_permissions(&slow, fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    let stop = service.research_submit(&project, &id, &input)?;
    let s = service.clone();
    let p = project.clone();
    let j = stop.clone();
    let task = std::thread::spawn(move || s.research_run(&p, &j, &slow));
    let pid_path = dir
        .path()
        .join("research-attempts")
        .join(&stop)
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
            return Err("SUPERVISED_WORKER_NOT_STARTED".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    service.research_cancel(&project, &stop)?;
    if task.join().map_err(|_| "SUPERVISOR_PANICKED")?.is_ok()
        || service.research_status(&project, &stop)?["state"] != "cancelled"
        || std::path::Path::new(&format!("/proc/{pid}")).exists()
    {
        return Err("SUPERVISED_CANCELLATION_FAILED".into());
    }
    println!(
        "{}",
        serde_json::json!({"cancelled_refused":true,"restart_invalidates_attempt":true,"replay_refused":true,"current_published":true,"duplicate_refused":true,"project_isolation":true,"supervised_completion":true,"supervised_failure":true,"supervised_cancellation_reaped_child":true,"qualification":"research_only_unqualified"})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
