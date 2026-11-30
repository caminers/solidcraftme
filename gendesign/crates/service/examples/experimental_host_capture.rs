//! Exercise a genuine native capture request against an in-process service.
use gendesign_contracts::{Request, Revision, canonical, digest, id};
use gendesign_service::Service;
use std::{env, fs};

fn run() -> Result<(), String> {
    let path = env::args().nth(1).ok_or("capture request path required")?;
    let raw = fs::read(path).map_err(|e| e.to_string())?;
    let req: Request = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let Request::Capture { capture } = req else {
        return Err("capture request required".into());
    };
    let project = capture.study.project_id.clone();
    let study = capture.study.study_id.clone();
    let surface_hash = digest(&capture.surface.bytes);
    let map_hash = digest(&canonical(&capture.face_map)?);
    let expected_map = capture.face_map.clone();
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let service = Service::open(root.path())?;
    let mut invalid = capture.clone();
    invalid.face_map["bindings"][0]["object_id"] = serde_json::json!(999999);
    if service
        .handle(Request::Capture { capture: invalid })
        .is_ok()
    {
        return Err("BAD_FACE_MAP_ACCEPTED".into());
    }
    let before = service.handle(Request::Revisions {
        project_id: project.clone(),
        study_id: study.clone(),
    })?;
    if before["revisions"].as_array().is_none_or(|r| !r.is_empty()) {
        return Err("REJECTED_CAPTURE_PUBLISHED".into());
    }
    let value = service.handle(Request::Capture { capture })?;
    let revision: Revision = serde_json::from_value(value).map_err(|e| e.to_string())?;
    if revision.surface.digest != surface_hash || revision.face_map.digest != map_hash {
        return Err("CAPTURE_HASH_MISMATCH".into());
    }
    drop(service);
    let service = Service::open(root.path())?;
    let revisions = service.handle(Request::Revisions {
        project_id: project.clone(),
        study_id: study,
    })?;
    if revisions["revisions"]
        .as_array()
        .is_none_or(|r| r.len() != 1 || r[0]["revision_id"] != revision.revision_id)
    {
        return Err("REVISION_REOPEN_MISMATCH".into());
    }
    for expected in [&revision.surface, &revision.face_map] {
        let response = service.handle(Request::Artifact {
            project_id: project.clone(),
            digest: expected.digest.clone(),
        })?;
        let bytes: Vec<u8> =
            serde_json::from_value(response["bytes"].clone()).map_err(|e| e.to_string())?;
        if digest(&bytes) != expected.digest {
            return Err("ARTIFACT_HASH_MISMATCH".into());
        }
        if expected.digest == map_hash
            && serde_json::from_slice::<serde_json::Value>(&bytes).map_err(|e| e.to_string())?
                != expected_map
        {
            return Err("FACE_MAP_MISMATCH".into());
        }
    }
    if service
        .handle(Request::Artifact {
            project_id: id(),
            digest: surface_hash.clone(),
        })
        .is_ok()
    {
        return Err("PROJECT_ISOLATION_FAILED".into());
    }
    let preflight = service.handle(Request::AnalysisPreflight {
        project_id: project,
        revision_id: revision.revision_id.clone(),
        material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
    })?;
    if preflight["admitted"] != false
        || preflight["analysis_available"] != false
        || preflight["surface_sha256"] != surface_hash
    {
        return Err("PREFLIGHT_IDENTITY_OR_ADMISSION_FAILED".into());
    }
    println!(
        "{}",
        serde_json::json!({"request_sha256":digest(&raw),"surface_sha256":surface_hash,"face_map_sha256":map_hash,
        "tessellation":expected_map["tessellation"],"revision_reopened":true,"artifact_hashes_verified":true,"wrong_project_refused":true,"invalid_face_map_refused_without_revision":true,
        "analysis_admitted":false,"preflight":preflight,"scope":"native_request_to_in_process_service_no_socket"})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
