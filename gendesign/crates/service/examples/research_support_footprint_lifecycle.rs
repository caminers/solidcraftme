//! Exercise project-bound support-node distances against a captured mesh.
use gendesign_contracts::{Request, Revision, canonical, digest, id};
use gendesign_service::{ResearchPlanarSupportRequest, ResearchSupportCoveragePolicy, Service};
use serde_json::{Value, json};
use std::{env, fs};
fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() != 3 {
        return Err("usage: CAPTURE_JSON SUPPORT_PROBE_INPUT NEW_OUTPUT".into());
    }
    let capture = fs::read(&args[0]).map_err(|e| e.to_string())?;
    let request: Request = serde_json::from_slice(&capture).map_err(|e| e.to_string())?;
    let fixture_raw = fs::read(&args[1]).map_err(|e| e.to_string())?;
    let fixture: Value = serde_json::from_slice(&fixture_raw).map_err(|e| e.to_string())?;
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let service = Service::open(root.path())?;
    let revision: Revision =
        serde_json::from_value(service.handle(request)?).map_err(|e| e.to_string())?;
    let project = revision.study.project_id.clone();
    let rid = revision.revision_id.clone();
    let request:ResearchPlanarSupportRequest=serde_json::from_value(json!({"schema_version":1,"mesh":fixture["mesh"],"mesh_faces":fixture["load"]["faces"],"support_case_name":"mount","surface_weld_tolerance_m":1e-9,"plane_origin_m":fixture["load"]["plane_origin_m"],"plane_u":fixture["load"]["plane_u"],"plane_v":fixture["load"]["plane_v"],"plane_tolerance_m":1e-9})).map_err(|e|e.to_string())?;
    let call = |project_id: String, support_request: Value| -> Result<Request, String> {
        serde_json::from_value(json!({"op":"research_support_node_footprint","project_id":project_id,"revision_id":rid,"support_request":support_request})).map_err(|e|e.to_string())
    };
    let wire = canonical(&call(
        project.clone(),
        serde_json::to_value(&request).map_err(|e| e.to_string())?,
    )?)?;
    let result = service.handle(serde_json::from_slice(&wire).map_err(|e| e.to_string())?)?;
    if result["project_id"] != project
        || result["revision_id"] != rid
        || result["analysis_admitted"] != false
        || result["qualification"] != "research_only_unqualified"
        || result["footprint"]["summary"]["nodes_checked"] != 140
        || result["status"] != "planar_support_node_distances_only"
    {
        return Err("FOOTPRINT_RESULT_INVALID".into());
    }
    let max = result["footprint"]["summary"]["max_distance_m"]
        .as_f64()
        .ok_or("FOOTPRINT_INVALID")?;
    if !(0.00057..0.00059).contains(&max) {
        return Err("FOOTPRINT_MAX_INVALID".into());
    }
    let mut compact_support = serde_json::to_value(&request).map_err(|e| e.to_string())?;
    compact_support
        .as_object_mut()
        .ok_or("SUPPORT_INVALID")?
        .remove("mesh");
    let preparation = json!({"schema_version":1,"mesh":request.mesh,"material":{},"cases":[{"name":"service","load":{},"support":compact_support}]});
    let preparation_path = root.path().join("preparation.json");
    fs::write(&preparation_path, canonical(&preparation)?).map_err(|e| e.to_string())?;
    let client = gendesign_artifacts::research_support_footprint_client::inspect_preparation_file(
        &project,
        &rid,
        &preparation_path,
        "service",
        |req| service.handle(req.clone()),
    )?;
    if client["footprint"] != result["footprint"]
        || client["preparation_case_name"] != "service"
        || client["analysis_admitted"] != false
    {
        return Err("FOOTPRINT_CLIENT_MISMATCH".into());
    }
    if gendesign_artifacts::research_support_footprint_client::inspect_preparation_file(
        &project,
        &rid,
        &preparation_path,
        "service",
        |req| {
            let mut r = service.handle(req.clone())?;
            r["footprint"]["nodes"][0]["distance_m"] = json!(-1.);
            Ok(r)
        },
    )
    .is_ok()
    {
        return Err("FOOTPRINT_CLIENT_TAMPERING_ACCEPTED".into());
    }
    let mut policy = request.clone();
    policy.coverage_policy = Some(ResearchSupportCoveragePolicy {
        max_uncovered_source_fraction: 1.,
        max_excess_mesh_fraction: 1.,
        max_uncovered_source_triangle_fraction: None,
        max_uncovered_face_fraction: 1.,
        max_node_distance_m: Some(1e-9),
    });
    if !matches!(service.research_captured_planar_support(&project,&rid,&policy),Err(e) if e=="RESEARCH_SUPPORT_NODE_OUTSIDE_LIMIT")
    {
        return Err("NODE_POLICY_NOT_REFUSED".into());
    }
    if service
        .handle(call(
            id(),
            serde_json::to_value(&request).map_err(|e| e.to_string())?,
        )?)
        .is_ok()
        || call(
            project.clone(),
            serde_json::to_value(policy).map_err(|e| e.to_string())?,
        )
        .is_ok()
    {
        return Err("FOOTPRINT_SCOPE_NOT_REFUSED".into());
    }
    let mut bad = serde_json::to_value(&request).map_err(|e| e.to_string())?;
    bad["unexpected"] = json!(true);
    if call(project, bad).is_ok() {
        return Err("FOOTPRINT_BAD_REQUEST_ACCEPTED".into());
    }
    let report = json!({"result":result,"node_policy_refused":true,"preparation_client_verified":true,"invalid_client_reply_refused":true,"wrong_project_policy_and_unknown_field_refused":true,"capture_sha256":digest(&capture),"fixture_sha256":digest(&fixture_raw),"limitations":["in-process service only","floating planar distance to captured triangles","no CAD or support qualification","no physical calibration or analysis admission"]});
    let out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&args[2])
        .map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(out, &report).map_err(|e| e.to_string())?;
    println!(
        "{}",
        String::from_utf8(canonical(&report)?).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
