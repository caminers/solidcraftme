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
    // Synthetic material is used solely to exercise the screen; it is not an Onyx fit.
    revision.study.material_card = Some(
        serde_json::json!({"schema_version":1,"family":"polymer","sources":[{"id":"synthetic"}],"properties":[{"source_id":"synthetic","data":{"kind":"elasticity","model":{"symmetry":"isotropic","young_modulus_pa":2e9,"poisson_ratio":0.25}}}]}),
    );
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
        || registered["receipt"]["duplicate_raw_digests"]
            .as_array()
            .is_none_or(|a| !a.is_empty())
    {
        return Err("REGISTRATION_STATUS_INVALID".into());
    }
    if dataset.specimens.len() != 15 {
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
        || record["receipt"]["specimens"].as_array().map(Vec::len) != Some(15)
    {
        return Err("REOPENED_RECORD_INVALID".into());
    }
    let mut reports = Vec::new();
    for specimen in &dataset.specimens {
        let claim = gendesign_contracts::calibration::ClaimedCalibrationEnvelope {
            raw_sha256: specimen.measurement.digest.clone(),
            temperature_min_k: 290.,
            temperature_max_k: 300.,
            max_load_duration_s: 2.,
            inferred_constants: vec![],
        };
        let report = reopened.handle(Request::AnalysisCalibrationPreflight {
            project_id: project.clone(),
            revision_id: revision_id.to_owned(),
            dataset_id: dataset.dataset_id.clone(),
            material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            claimed_envelope: claim,
        })?;
        let context = &report["measurement_context"];
        if report["admitted"] != false
            || report["analysis_available"] != false
            || context["temperature_counts"]["unknown"] != 1
            || context["raw_digest_shared_by_multiple_specimens"] != false
            || context["specimens"][0]["specimen_id"] != specimen.specimen_id
            || context["specimens"][0]["known_issues"]
                .as_array()
                .is_none_or(|v| v.is_empty())
            || context["specimens"][0]["missing_evidence"]
                .as_array()
                .is_none_or(|v| {
                    !v.iter().any(|x| x == "test_temperature_unknown")
                        || !v.iter().any(|x| x == "specimen_axes_unknown")
                })
        {
            return Err("RECORDED_METADATA_SCREEN_INVALID".into());
        }
        reports.push(report);
    }
    let dataset_digest = record["receipt"]["dataset"]["digest"]
        .as_str()
        .ok_or("dataset digest")?;
    if reopened.store.read(dataset_digest)? != canonical(&dataset)? {
        return Err("DATASET_MISMATCH".into());
    }
    if dataset.schema_version == 2 {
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
            || result["dataset_schema_version"] != 2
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
        fs::write(&path, b"corrupt").map_err(|e| e.to_string())?;
        if gendesign_artifacts::calibration_export::verify(&bundle).is_ok() {
            return Err("PROVENANCE_CORRUPTION_ACCEPTED".into());
        }
    }
    println!(
        "{}",
        serde_json::json!({"process_sha256":dataset.process.digest,"dataset_sha256":dataset_digest,"specimen_count":15,"measurement_context_reports":reports,"distinct_test_workbooks_verified":true,"reopen_verified":true,"wrong_project_refused":true,"calibration_ready":false,"status":"recorded_unverified","limitations":["in-process service and file client, no socket","fixture revision process set from incomplete publisher metadata","instrument-native acquisition not independently authenticated","material, geometry, applicability and calibration unqualified"]})
    );
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
