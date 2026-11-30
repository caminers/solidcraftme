//! Helper for real-process crash/reopen research lifecycle testing.
use gendesign_contracts::{Capture, Request, Revision, Upload};
use gendesign_service::Service;
use std::{env, fs, path::PathBuf};
fn run() -> Result<(), String> {
    let mut a = env::args().skip(1);
    let mode = a.next().ok_or("mode required")?;
    let service_root = PathBuf::from(a.next().ok_or("service root required")?);
    if mode == "recover" {
        let direct = PathBuf::from(a.next().ok_or("direct worker required")?);
        let meta: serde_json::Value = serde_json::from_slice(
            &fs::read(service_root.join("crash-test-meta.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let project = meta["project"].as_str().ok_or("project")?;
        let job = meta["job"].as_str().ok_or("job")?;
        let service = Service::open(&service_root)?;
        let before = service.research_status(project, job)?;
        if before["state"] != "running" {
            return Err("EXPECTED_RUNNING_BEFORE_RECOVERY".into());
        }
        service.recover()?;
        let after = service.research_status(project, job)?;
        if after["state"] != "interrupted"
            || after["last_attempt"]["failure_kind"] != "service_restart"
            || after["last_attempt"]["generation"] != before["generation"]
            || after["generation"].as_u64().ok_or("generation")?
                <= before["generation"].as_u64().ok_or("generation")?
        {
            return Err("RECOVERY_FENCE_FAILED".into());
        }
        let old_generation = before["generation"].as_u64().ok_or("generation")?;
        let old_output = service_root
            .join("research-attempts")
            .join(job)
            .join(old_generation.to_string())
            .join("output");
        if service
            .research_publish_multi(project, job, old_generation, &old_output)
            .as_ref()
            .err()
            .map(String::as_str)
            != Some("RESEARCH_LEASE_STALE_OR_CANCELLED")
        {
            return Err("RECOVERY_STALE_PUBLICATION_ACCEPTED".into());
        }
        service.research_retry(project, job)?;
        let result = service.research_run_multi(project, job, &direct)?;
        if result["qualification"] != "research_only_unqualified"
            || service.research_status(project, job)?["state"] != "completed"
        {
            return Err("RETRY_FAILED".into());
        }
        let history = service.research_attempt_history(project, job)?;
        if !history["attempts"]
            .as_array()
            .ok_or("HISTORY_INVALID")?
            .iter()
            .any(|attempt| {
                attempt["generation"] == before["generation"]
                    && attempt["failure_kind"] == "service_restart"
            })
        {
            return Err("RESTART_HISTORY_MISSING".into());
        }
        let mut exported = false;
        if let Some(path) = env::var_os("GENDESIGN_TEST_CRASH_RECOVERY_BUNDLE") {
            let path = PathBuf::from(path);
            service.research_export_multi(project, job, &path)?;
            let verified = gendesign_artifacts::research_multicase_bundle::verify_bundle(&path)?;
            if verified["result"]["job_id"] != job
                || verified["result"]["revision_id"] != before["revision_id"]
            {
                return Err("RECOVERY_EXPORT_IDENTITY_MISMATCH".into());
            }
            exported = true;
        }
        println!(
            "{}",
            serde_json::json!({"running_before_explicit_recovery":true,"recovery_interrupted_and_incremented_generation":true,"old_publication_refused":true,"restart_reason_retained_after_retry":true,"new_attempt_completed":true,"bundle_verified":exported,"qualification":"research_only_unqualified"})
        );
        return Ok(());
    }
    if mode != "start" {
        return Err("unsupported mode".into());
    }
    let root = PathBuf::from(a.next().ok_or("export directory required")?);
    let slow = PathBuf::from(a.next().ok_or("controlled worker required")?);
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
    let service = Service::open(&service_root)?;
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
    let study = if let Some(path) = env::var_os("GENDESIGN_TEST_CRASH_CASE") {
        let case: serde_json::Value =
            serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        serde_json::json!({"schema_version":1,"mesh":case["mesh"],"material":case["material"],"cases":[{"name":"active","constraints":case["constraints"],"forces":case["forces"]}]})
    } else {
        serde_json::json!({"schema_version":1,"mesh":{"nodes_m":nodes,"cells":[[0,1,2,3,4,5,6,7]]},"material":{"young_moduli_pa":[2e9,2e9,2e9],"shear_moduli_pa":[0.8e9,0.8e9,0.8e9],"poisson_ratios":[0.25,0.25,0.25],"material_to_part":[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]},"cases":[{"name":"positive","constraints":constraints,"forces":forces},{"name":"negative","constraints":constraints,"forces":negative}]})
    };
    let mut request = serde_json::json!({"schema_version":1,"revision_id":id,"source_surface_sha256":preflight["surface_sha256"],"process_sha256":preflight["process_sha256"],"experimental_unqualified":true,"study":study});
    if env::var_os("GENDESIGN_TEST_REQUIRE_CELL_INJECTIVITY").is_some() {
        request["mesh_screen_policy"] = serde_json::json!({"schema_version":1,"near_node_tolerance_m":1e-9,"require_cell_injectivity":true});
    }
    let input = gendesign_contracts::canonical(&request)?;
    let job = service.research_submit_multi(&project, &id, &input)?;
    fs::write(
        service_root.join("crash-test-meta.json"),
        serde_json::to_vec(&serde_json::json!({"project":project,"job":job}))
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    service.research_run_multi(&project, &job, &slow)?;
    Err("CONTROLLED_WORKER_ENDED_UNEXPECTEDLY".into())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
