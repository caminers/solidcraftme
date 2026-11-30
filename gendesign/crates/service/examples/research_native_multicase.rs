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
        &serde_json::json!({"schema_version":1,"revision_id":id,"source_surface_sha256":preflight["surface_sha256"],"process_sha256":preflight["process_sha256"],"experimental_unqualified":true,"study":{"schema_version":1,"mesh":case["mesh"],"material":case["material"],"cases":[{"name":"corrected-y","constraints":case["constraints"],"forces":case["forces"]},{"name":"same-nodal-pattern-z","constraints":case["constraints"],"forces":transverse}]}}),
    )?;
    let started = std::time::Instant::now();
    let job = service.research_submit_multi(&project, &id, &input)?;
    let result = service.research_run_multi(&project, &job, &worker)?;
    if result["qualification"] != "research_only_unqualified"
        || result["receipt"]["cases"]
            .as_array()
            .is_none_or(|v| v.len() != 2)
    {
        return Err("INCOMPLETE_RESULT".into());
    }
    let bundle = dir.path().join("native-multi-bundle");
    service.research_export_multi(&project, &job, &bundle)?;
    let verified = gendesign_artifacts::research_multicase_bundle::verify_bundle(&bundle)?;
    if verified["result"]["job_id"] != job
        || verified["result"]["receipt"]["cases"][0]["case_id"] != "corrected-y"
        || verified["result"]["receipt"]["cases"][1]["case_id"] != "same-nodal-pattern-z"
    {
        return Err("BUNDLE_IDENTITY".into());
    }
    for (index, name) in ["corrected-y", "same-nodal-pattern-z"].iter().enumerate() {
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
        serde_json::json!({"case_sha256":gendesign_contracts::digest(&fs::read(&case_path).map_err(|e|e.to_string())?),"worker_sha256":gendesign_contracts::digest(&fs::read(&worker).map_err(|e|e.to_string())?),"input_sha256":gendesign_contracts::digest(&input),"nodes":case["mesh"]["nodes_m"].as_array().ok_or("nodes")?.len(),"elements":case["mesh"]["cells"].as_array().ok_or("cells")?.len(),"cases":["corrected-y","same-nodal-pattern-z"],"supervised_publication":true,"export_verified":true,"field_ids_and_counts_verified":true,"elapsed_seconds":started.elapsed().as_secs_f64(),"qualification":"research_only_unqualified"})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
