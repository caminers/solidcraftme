//! In-process shared-client exercise on an explicitly unqualified captured mesh.
use gendesign_contracts::{Request, Revision, canonical, digest};
use gendesign_service::Service;
use std::{env, fs};
fn run() -> Result<(), String> {
    let a: Vec<_> = env::args().skip(1).collect();
    if a.len() != 2 {
        return Err("usage: CAPTURE_JSON NEW_RECEIPT".into());
    }
    let raw = fs::read(&a[0]).map_err(|e| e.to_string())?;
    let capture: Request = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let service = Service::open(root.path())?;
    let revision: Revision =
        serde_json::from_value(service.handle(capture)?).map_err(|e| e.to_string())?;
    let object = service.handle(Request::ResearchCapturedObjects {
        project_id: revision.study.project_id.clone(),
        revision_id: revision.revision_id.clone(),
    })?["objects"][0]["object_id"]
        .as_u64()
        .ok_or("OBJECT_MISSING")?;
    let output = root.path().join("mesh.json");
    let receipt = gendesign_artifacts::research_voxel_client::generate_to_file(
        &revision.study.project_id,
        &revision.revision_id,
        object,
        0.002,
        Some([40, 31, 20]),
        &output,
        |r| {
            let wire = canonical(r)?;
            service.handle(serde_json::from_slice(&wire).map_err(|e| e.to_string())?)
        },
    )?;
    let saved = fs::read(&output).map_err(|e| e.to_string())?;
    if receipt["mesh_sha256"] != digest(&saved)
        || receipt["analysis_admitted"] != false
        || receipt["source_surface_sha256"] != revision.surface.digest
        || receipt["face_map_sha256"] != revision.face_map.digest
    {
        return Err("CLIENT_IDENTITY_INVALID".into());
    }
    let report = serde_json::json!({"client_receipt":receipt,"saved_mesh_bytes":saved.len(),"capture_sha256":digest(&raw),"limits":{"artifact":gendesign_contracts::MAX_ARTIFACT,"request":gendesign_contracts::MAX_REQUEST},"limitations":["in-process service only; no socket or desktop","service source identities are claims","not geometry or physical qualification"]});
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&a[1])
        .map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(file, &report).map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
