//! In-process explicitly acknowledged heuristic-index voxel request.
use gendesign_contracts::{Request, Revision, canonical, digest, id};
use gendesign_service::Service;
use serde_json::json;
use std::{env, fs};
fn run() -> Result<(), String> {
    let a: Vec<String> = env::args().skip(1).collect();
    if a.len() != 3 {
        return Err("usage: CAPTURE_JSON SPACING NEW_OUTPUT".into());
    }
    let raw = fs::read(&a[0]).map_err(|e| e.to_string())?;
    let capture: Request = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let service = Service::open(root.path())?;
    let revision: Revision =
        serde_json::from_value(service.handle(capture)?).map_err(|e| e.to_string())?;
    let project = revision.study.project_id;
    let rid = revision.revision_id;
    let objects = service.handle(Request::ResearchCapturedObjects {
        project_id: project.clone(),
        revision_id: rid.clone(),
    })?;
    let object = objects["objects"]
        .as_array()
        .and_then(|x| x.first())
        .and_then(|v| v["object_id"].as_u64())
        .ok_or("OBJECT_MISSING")?;
    let spacing: f64 = a[1].parse().map_err(|_| "SPACING_INVALID")?;
    let dimensions: Option<[usize; 3]> = match env::var("GENDESIGN_TEST_VOXEL_DIMS") {
        Ok(v) => Some(serde_json::from_str(&v).map_err(|e| e.to_string())?),
        Err(_) => None,
    };
    let make = |p: String, obj: u64, opt: bool, ack: bool| Request::ResearchVoxelMeshIndexed {
        project_id: p,
        revision_id: rid.clone(),
        object_id: obj,
        max_spacing_m: spacing,
        experimental_unqualified: opt,
        heuristic_index_acknowledged: ack,
        grid_dimensions: dimensions,
    };
    let wire = canonical(&make(project.clone(), object, true, true))?;
    let result = service.handle(serde_json::from_slice(&wire).map_err(|e| e.to_string())?)?;
    if result["analysis_admitted"] != false
        || result["voxel"]["analysis_ready"] != false
        || result["index_diagnostics"]["conservative_bound_proven"] != false
        || result["mesh_sha256"] != digest(&canonical(&result["voxel"]["mesh"])?)
    {
        return Err("INDEX_RESPONSE_INVALID".into());
    }
    if result["requested_grid_dimensions"] != json!(dimensions) {
        return Err("INDEX_DIMENSIONS_INVALID".into());
    }
    if dimensions.is_some() {
        let too_coarse = Request::ResearchVoxelMeshIndexed {
            project_id: project.clone(),
            revision_id: rid.clone(),
            object_id: object,
            max_spacing_m: spacing,
            experimental_unqualified: true,
            heuristic_index_acknowledged: true,
            grid_dimensions: Some([1, 1, 1]),
        };
        if !matches!(service.handle(too_coarse),Err(e) if e=="VOXEL_GRID_TOO_COARSE") {
            return Err("INDEX_TOO_COARSE_ACCEPTED".into());
        }
    }

    if service
        .handle(make(project.clone(), object, false, true))
        .is_ok()
        || service
            .handle(make(project.clone(), object, true, false))
            .is_ok()
        || service.handle(make(id(), object, true, true)).is_ok()
        || service.handle(make(project, u64::MAX, true, true)).is_ok()
    {
        return Err("INDEX_SCOPE_NOT_REFUSED".into());
    }
    let report = json!({"result":result,"opt_in_ack_and_scope_refused":true,"too_coarse_refused":dimensions.is_some(),"capture_sha256":digest(&raw),"limitations":["in-process service, no socket or desktop","heuristic projected bounds lack proof of conservativeness","no CAD fidelity, boundary transfer or physical qualification"]});
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&a[2])
        .map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(file, &report).map_err(|e| e.to_string())?;
    println!(
        "{}",
        String::from_utf8(canonical(&report)?).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
