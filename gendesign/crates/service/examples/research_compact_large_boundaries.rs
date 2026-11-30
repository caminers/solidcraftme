//! Large compact-boundary research lifecycle, not engineering admission.
use gendesign_contracts::{MAX_ARTIFACT, Request, Revision, canonical, digest};
use gendesign_service::{ResearchPlanarRequest, ResearchPlanarSupportRequest, Service};
use serde_json::{Value, json};
use std::{env, fs, path::PathBuf};
fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let capture_bytes =
        fs::read(args.next().ok_or("capture required")?).map_err(|e| e.to_string())?;
    let Request::Capture { capture } =
        serde_json::from_slice::<Request>(&capture_bytes).map_err(|e| e.to_string())?
    else {
        return Err("CAPTURE_REQUIRED".into());
    };
    let project = capture.study.project_id.clone();
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let service = Service::open(root.path())?;
    let rev: Revision = serde_json::from_value(service.handle(Request::Capture { capture })?)
        .map_err(|e| e.to_string())?;
    let fixture: Value = serde_json::from_slice(
        &fs::read(args.next().ok_or("fixture required")?).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let worker = PathBuf::from(args.next().ok_or("worker required")?);
    let replay = PathBuf::from(args.next().ok_or("replay required")?);
    if args.next().is_some() {
        return Err("unexpected arguments".into());
    }
    let load: ResearchPlanarRequest =
        serde_json::from_value(fixture["load"].clone()).map_err(|e| e.to_string())?;
    let support: ResearchPlanarSupportRequest =
        serde_json::from_value(fixture["support"].clone()).map_err(|e| e.to_string())?;
    let l = service.research_captured_planar_transfer(&project, &rev.revision_id, &load)?;
    let s = service.research_captured_planar_support(&project, &rev.revision_id, &support)?;
    if l.mesh_sha256 != s.mesh_sha256 || l.analysis_admitted || s.analysis_admitted {
        return Err("BOUNDARY_IDENTITY_INVALID".into());
    }
    let mut lv = serde_json::to_value(&load).map_err(|e| e.to_string())?;
    let mut sv = serde_json::to_value(&support).map_err(|e| e.to_string())?;
    let full_evidence = json!({"case_name":"service","load_case_name":l.load_case_name,"support_case_name":s.support_case_name,"face_map_sha256":l.face_map_sha256,"mesh_sha256":l.mesh_sha256,"load_mesh_faces_sha256":l.mesh_faces_sha256,"support_mesh_faces_sha256":s.mesh_faces_sha256,"load_request_sha256":digest(&canonical(&lv)?),"support_request_sha256":digest(&canonical(&sv)?),"forces_sha256":digest(&canonical(&l.captured.transfer.forces)?),"constraints_sha256":digest(&canonical(&s.constraints)?),"load_source_triangle_coverage":l.captured.transfer.source_triangle_coverage,"support_source_triangle_coverage":s.coverage.source_triangle_coverage,"load_request":lv,"support_request":sv});
    let mut full = json!({"schema_version":1,"revision_id":rev.revision_id,"source_surface_sha256":rev.surface.digest,"process_sha256":digest(&canonical(&rev.study.process_profile)?),"experimental_unqualified":true,"boundary_evidence":[full_evidence],"study":{"schema_version":1,"mesh":load.mesh,"material":fixture["material"],"cases":[{"name":"service","constraints":s.constraints,"forces":l.captured.transfer.forces}]}});
    let full_bytes = canonical(&full)?.len();
    for v in [&mut lv, &mut sv] {
        let o = v.as_object_mut().ok_or("REQUEST_INVALID")?;
        o.remove("mesh");
        o.insert("mesh_ref_sha256".into(), json!(l.mesh_sha256));
    }
    full["boundary_evidence"][0]["load_request_sha256"] = json!(digest(&canonical(&lv)?));
    full["boundary_evidence"][0]["support_request_sha256"] = json!(digest(&canonical(&sv)?));
    full["boundary_evidence"][0]["load_request"] = lv;
    full["boundary_evidence"][0]["support_request"] = sv;
    let input = canonical(&full)?;
    if full_bytes <= MAX_ARTIFACT || input.len() > MAX_ARTIFACT {
        return Err("COMPACT_SIZE_GATE_FAILED".into());
    }
    let mut changed = full.clone();
    changed["boundary_evidence"][0]["support_request"]["mesh_ref_sha256"] = json!("0".repeat(64));
    changed["boundary_evidence"][0]["support_request_sha256"] = json!(digest(&canonical(
        &changed["boundary_evidence"][0]["support_request"]
    )?));
    if !matches!(service.research_submit_multi(&project,&rev.revision_id,&canonical(&changed)?),Err(e) if e=="BOUNDARY_EVIDENCE_REQUEST_MISMATCH")
    {
        return Err("WRONG_REFERENCE_ACCEPTED".into());
    }
    let job = service.research_submit_multi(&project, &rev.revision_id, &input)?;
    let result = service.research_run_multi(&project, &job, &worker)?;
    let bundle = env::var_os("GENDESIGN_RESEARCH_BUNDLE_DEST")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.path().join("bundle"));
    service.research_export_multi(&project, &job, &bundle)?;
    let verified = gendesign_artifacts::research_multicase_bundle::verify_bundle(&bundle)?;
    let replay_output = std::process::Command::new(replay)
        .arg(&bundle)
        .output()
        .map_err(|e| e.to_string())?;
    if !replay_output.status.success() {
        return Err(format!(
            "REPLAY_FAILED: {}",
            String::from_utf8_lossy(&replay_output.stderr)
        ));
    }
    let replay: Value = serde_json::from_slice(&replay_output.stdout).map_err(|e| e.to_string())?;
    if replay["replay_status"] != "all_cases_replayed"
        || replay["replayed_cases"] != json!(["service"])
        || verified["result"]["job_id"] != job
    {
        return Err("REPLAY_SCOPE_INVALID".into());
    }
    println!(
        "{}",
        json!({"full_input_bytes":full_bytes,"compact_input_bytes":input.len(),"max_input_bytes":MAX_ARTIFACT,"mesh_sha256":l.mesh_sha256,"load_faces":load.mesh_faces.len(),"support_faces":support.mesh_faces.len(),"load_source_triangles":l.captured.source_triangle_count,"support_source_triangles":s.coverage.source_triangle_count,"wrong_reference_refused":true,"supervised_publication":true,"export_verified":true,"replay_status":replay["replay_status"],"input_sha256":digest(&input),"qualification":result["qualification"]})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
