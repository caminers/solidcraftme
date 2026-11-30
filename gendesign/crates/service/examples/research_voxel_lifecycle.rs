//! In-process, non-admitting captured-surface voxel protocol exercise.
use gendesign_contracts::{Request, Revision, canonical, digest, id};
use gendesign_service::Service;
use serde_json::json;
use std::{env, fs, path::PathBuf};
fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() != 3 {
        return Err(
            "usage: research_voxel_lifecycle CAPTURE_JSON MAX_SPACING_M NEW_OUTPUT_JSON".into(),
        );
    }
    let source = fs::read(&args[0]).map_err(|e| e.to_string())?;
    let request: Request = serde_json::from_slice(&source).map_err(|e| e.to_string())?;
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let service = Service::open(root.path())?;
    let revision: Revision =
        serde_json::from_value(service.handle(request)?).map_err(|e| e.to_string())?;
    let project = revision.study.project_id.clone();
    let rid = revision.revision_id.clone();
    let objects = service.handle(Request::ResearchCapturedObjects {
        project_id: project.clone(),
        revision_id: rid.clone(),
    })?;
    let object = objects["objects"]
        .as_array()
        .and_then(|v| v.first())
        .and_then(|v| v["object_id"].as_u64())
        .ok_or("OBJECT_MISSING")?;
    let spacing: f64 = args[1].parse().map_err(|_| "SPACING_INVALID")?;
    let req = Request::ResearchVoxelMesh {
        project_id: project.clone(),
        revision_id: rid.clone(),
        object_id: object,
        max_spacing_m: spacing,
        experimental_unqualified: true,
    };
    let wire = canonical(&req)?;
    let response = service.handle(serde_json::from_slice(&wire).map_err(|e| e.to_string())?)?;
    if response["analysis_admitted"] != false
        || response["qualification"] != "research_only_unqualified"
        || response["voxel"]["analysis_ready"] != false
        || response["voxel"]["self_intersections_checked"] != false
        || response["mesh_sha256"] != digest(&canonical(&response["voxel"]["mesh"])?)
    {
        return Err("VOXEL_RESULT_INVALID".into());
    }
    let fail = |project: String, object_id: u64, max_spacing_m: f64, opt: bool| {
        service.handle(Request::ResearchVoxelMesh {
            project_id: project,
            revision_id: rid.clone(),
            object_id,
            max_spacing_m,
            experimental_unqualified: opt,
        })
    };
    if fail(project.clone(), object, spacing, false).is_ok()
        || fail(id(), object, spacing, true).is_ok()
        || fail(project.clone(), u64::MAX, spacing, true).is_ok()
        || fail(project.clone(), object, 0., true).is_ok()
    {
        return Err("VOXEL_SCOPE_REFUSAL_FAILED".into());
    }
    let limit = fail(project, object, 0.002, true)
        .err()
        .ok_or("VOXEL_LIMIT_NOT_REFUSED")?;
    if limit != "VOXEL_CLASSIFICATION_WORK_LIMIT" && limit != "VOXEL_GRID_LIMIT" {
        return Err(format!("VOXEL_LIMIT_UNEXPECTED:{limit}"));
    }
    let output = json!({"response":response,"opt_in_and_scope_refused":true,"fine_request_error":limit,"capture_sha256":digest(&source),"limitations":["in-process service only","center classification approximates captured tessellation","surface self-intersections and CAD fidelity not qualified","no physical calibration or analysis admission"]});
    let dest = PathBuf::from(&args[2]);
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
        .map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(file, &output).map_err(|e| e.to_string())?;
    println!(
        "{}",
        canonical(&output).map(|v| String::from_utf8_lossy(&v).into_owned())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
