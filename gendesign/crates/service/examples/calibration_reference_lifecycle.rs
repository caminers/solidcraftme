//! Research-only intake exercise using multiple publisher tensile test files.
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
    let duplicates = registered["receipt"]["duplicate_raw_digests"]
        .as_array()
        .ok_or("DUPLICATES_MISSING")?;
    let shared_workbook = env::var_os("GENDESIGN_TEST_SHARED_WORKBOOK").is_some();
    let expected_duplicate = shared_workbook
        && dataset.specimens.len() == 6
        && duplicates.len() == 1
        && duplicates[0]["specimens"] == 6
        && dataset
            .specimens
            .iter()
            .all(|s| s.measurement.digest == dataset.specimens[0].measurement.digest)
        && duplicates[0]["sha256"] == dataset.specimens[0].measurement.digest;
    if registered["status"] != "recorded_unverified"
        || registered["calibration_ready"] != false
        || if shared_workbook {
            !expected_duplicate
        } else {
            !duplicates.is_empty()
        }
    {
        return Err("REGISTRATION_STATUS_INVALID".into());
    }
    if dataset.specimens.is_empty() {
        return Err("SPECIMEN_COUNT_MISMATCH".into());
    }
    for specimen in &dataset.specimens {
        if digest(&service.store.read(&specimen.measurement.digest)?) != specimen.measurement.digest
        {
            return Err("STORED_WORKBOOK_MISMATCH".into());
        }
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
        || record["receipt"]["specimens"].as_array().map(Vec::len) != Some(dataset.specimens.len())
    {
        return Err("REOPENED_RECORD_INVALID".into());
    }
    let dataset_digest = record["receipt"]["dataset"]["digest"]
        .as_str()
        .ok_or("dataset digest")?;
    if reopened.store.read(dataset_digest)? != canonical(&dataset)? {
        return Err("DATASET_MISMATCH".into());
    }
    let mut retained_bundle = false;
    if dataset.schema_version >= 2 {
        let document = dataset
            .supporting_documents
            .iter()
            .find(|d| d.role == "reference_provenance_json")
            .ok_or("PROVENANCE_MISSING")?;
        let bundle = state.join("provenance-export");
        let result = gendesign_artifacts::calibration_export::export(
            &project,
            &dataset.dataset_id,
            &bundle,
            |request| reopened.handle(request),
        )?;
        if result["calibration_ready"] != false
            || result["status"] != "integrity_checked_unverified"
            || result["dataset_schema_version"] != dataset.schema_version
            || result["reference_provenance"]["status"] != "digest_and_json_shape_checked"
            || result["reference_provenance"]["sha256"] != document.digest
            || result["reference_provenance"]["source_and_contents"] != "unverified"
        {
            return Err("PROVENANCE_EXPORT_INVALID".into());
        }
        let path = bundle.join("blobs").join(&document.digest);
        let original = fs::read(&path).map_err(|e| e.to_string())?;
        if digest(&original) != document.digest {
            return Err("PROVENANCE_EXPORT_MISMATCH".into());
        }
        if let Some(destination) = env::var_os("GENDESIGN_REFERENCE_EXPORT_DEST") {
            let dest = PathBuf::from(destination);
            let retained = gendesign_artifacts::calibration_export::export(
                &project,
                &dataset.dataset_id,
                &dest,
                |request| reopened.handle(request),
            )?;
            if retained["calibration_ready"] != false
                || gendesign_artifacts::calibration_export::verify(&dest)?["calibration_ready"]
                    != false
            {
                return Err("RETAINED_EXPORT_INVALID".into());
            }
            retained_bundle = true;
        }
        fs::write(&path, b"corrupt").map_err(|e| e.to_string())?;
        if gendesign_artifacts::calibration_export::verify(&bundle).is_ok() {
            return Err("PROVENANCE_CORRUPTION_ACCEPTED".into());
        }
    }
    println!(
        "{}",
        serde_json::json!({"process_sha256":dataset.process.digest,"dataset_sha256":dataset_digest,"specimen_count":dataset.specimens.len(),"shared_workbook_duplicate_reported":shared_workbook,"reference_files_digest_checked":true,"reopen_verified":true,"wrong_project_refused":true,"retained_bundle_verified":retained_bundle,"calibration_ready":false,"status":"recorded_unverified","limitations":["in-process service and file client, no socket","fixture revision process set from incomplete publisher metadata","instrument-native acquisition not independently authenticated","material, geometry, applicability and calibration unqualified"]})
    );
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
