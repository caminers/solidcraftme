//! Research-only intake exercise using the publisher's shared tensile workbook.
#[path = "../../../apps/gendesign-cli/src/calibration.rs"]
#[allow(dead_code)] // This example uses only part of the shared CLI module.
mod calibration_client;
use gendesign_contracts::{
    Capture, Request, Revision, Upload, calibration::CalibrationDataset, canonical, digest, id,
};
use gendesign_service::Service;
use std::{env, fs, path::PathBuf};

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let export = PathBuf::from(args.next().ok_or("export required")?);
    let dataset_path = PathBuf::from(args.next().ok_or("dataset required")?);
    let raw_dir = PathBuf::from(args.next().ok_or("raw directory required")?);
    let process_path = PathBuf::from(args.next().ok_or("process required")?);
    let state = PathBuf::from(args.next().ok_or("new state directory required")?);
    if state.exists() {
        return Err("STATE_ALREADY_EXISTS".into());
    }
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(export.join("manifest.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let mut revision: Revision =
        serde_json::from_value(manifest["revision"].clone()).map_err(|e| e.to_string())?;
    revision.study.process_profile =
        serde_json::from_slice(&fs::read(process_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let project = revision.study.project_id.clone();
    // The synthetic fixture declares the reference process in its embedded study;
    // this does not claim the captured part was printed with that process.
    let mut source: serde_json::Value = serde_json::from_slice(
        &fs::read(export.join("source.solidcraft")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    source["gendesign_study"] = serde_json::to_value(&revision.study).map_err(|e| e.to_string())?;
    let capture = Capture {
        study: revision.study,
        host_commit: revision.host_commit,
        source: Upload {
            media_type: "application/vnd.solidcraft+json".into(),
            bytes: canonical(&source)?,
        },
        surface: Upload {
            media_type: "model/3mf".into(),
            bytes: fs::read(export.join("engineering-surface.3mf")).map_err(|e| e.to_string())?,
        },
        face_map: serde_json::from_slice(
            &fs::read(export.join("face-map.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?,
        geometry_fingerprint: revision.geometry_fingerprint,
        source_units: revision.source_units,
        source_to_analysis_scale: revision.source_to_analysis_scale,
    };
    let service = Service::open(&state)?;
    let revision = service.handle(Request::Capture {
        capture: Box::new(capture),
    })?;
    let revision_id = revision["revision_id"].as_str().ok_or("revision missing")?;
    let dataset: CalibrationDataset =
        serde_json::from_slice(&fs::read(&dataset_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let req = calibration_client::registration(&project, revision_id, &dataset_path, &raw_dir)?;
    let registered = service.handle(req)?;
    if registered["status"] != "recorded_unverified"
        || registered["calibration_ready"] != false
        || registered["receipt"]["duplicate_raw_digests"][0]["specimens"] != 22
    {
        return Err("REGISTRATION_STATUS_INVALID".into());
    }
    let workbook_hash = &dataset
        .specimens
        .first()
        .ok_or("no specimens")?
        .measurement
        .digest;
    if digest(&service.store.read(workbook_hash)?) != *workbook_hash {
        return Err("STORED_WORKBOOK_MISMATCH".into());
    }
    if service
        .handle(Request::CalibrationRecord {
            project_id: id(),
            dataset_id: dataset.dataset_id.clone(),
        })
        .is_ok()
    {
        return Err("WRONG_PROJECT_ACCEPTED".into());
    }
    drop(service);
    let reopened = Service::open(&state)?;
    let record = reopened.handle(Request::CalibrationRecord {
        project_id: project.clone(),
        dataset_id: dataset.dataset_id.clone(),
    })?;
    if record["calibration_ready"] != false
        || record["receipt"]["specimens"].as_array().map(Vec::len) != Some(22)
    {
        return Err("REOPENED_RECORD_INVALID".into());
    }
    let dataset_digest = record["receipt"]["dataset"]["digest"]
        .as_str()
        .ok_or("dataset digest")?;
    if reopened.store.read(dataset_digest)? != canonical(&dataset)? {
        return Err("DATASET_MISMATCH".into());
    }
    println!(
        "{}",
        serde_json::json!({"publisher_workbook_sha256":workbook_hash,"process_sha256":dataset.process.digest,"dataset_sha256":dataset_digest,"literal_workbook_block_count":22,"shared_source_reported":true,"reopen_verified":true,"wrong_project_refused":true,"calibration_ready":false,"status":"recorded_unverified","limitations":["in-process service and file client, no socket","fixture revision process set from incomplete third-party metadata","22 literal blocks not proven independent specimens","workbook not established as instrument-native","material, geometry, applicability and calibration unqualified"]})
    );
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
