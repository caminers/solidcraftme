//! Exercise prepared, synthetic intake against a captured revision without sockets.
use gendesign_contracts::{Capture, Request, Revision, Upload, calibration::CalibrationDataset};
use gendesign_service::Service;
use std::{collections::BTreeMap, env, fs, path::PathBuf};
fn copy_tree(source: &std::path::Path, dest: &std::path::Path) -> Result<(), String> {
    fs::create_dir(dest).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(source).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let target = dest.join(entry.file_name());
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let export = PathBuf::from(args.next().ok_or("export required")?);
    let package = PathBuf::from(args.next().ok_or("package required")?);
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(export.join("manifest.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let revision: Revision =
        serde_json::from_value(manifest["revision"].clone()).map_err(|e| e.to_string())?;
    let capture = Capture {
        study: revision.study,
        host_commit: revision.host_commit,
        source: Upload {
            media_type: "application/vnd.solidcraft+json".into(),
            bytes: fs::read(export.join("source.solidcraft")).map_err(|e| e.to_string())?,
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
    let project = capture.study.project_id.clone();
    let dataset: CalibrationDataset =
        serde_json::from_slice(&fs::read(package.join("dataset.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    dataset.validate()?;
    let mut raw = BTreeMap::new();
    for hash in dataset
        .specimens
        .iter()
        .map(|s| &s.measurement.digest)
        .chain(
            dataset
                .additional_streams
                .iter()
                .map(|s| &s.measurement.digest),
        )
        .chain(dataset.supporting_documents.iter().map(|d| &d.digest))
    {
        raw.insert(
            hash.clone(),
            fs::read(package.join("raw").join(hash)).map_err(|e| e.to_string())?,
        );
    }
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let service = Service::open(dir.path())?;
    let created = service.handle(Request::Capture {
        capture: Box::new(capture),
    })?;
    let revision_id = created["revision_id"].as_str().ok_or("revision missing")?;
    let record = service.calibration_register(&project, revision_id, &dataset, &raw)?;
    if record["calibration_ready"] != false {
        return Err("unexpected admission".into());
    }
    drop(service);
    let reopened = Service::open(dir.path())?;
    let saved = reopened.calibration_record(&project, &dataset.dataset_id)?;
    if saved != record {
        return Err("record changed on reopen".into());
    }
    for document in &dataset.supporting_documents {
        let result = reopened.handle(Request::Artifact {
            project_id: project.clone(),
            digest: document.digest.clone(),
        })?;
        let bytes: Vec<u8> =
            serde_json::from_value(result["bytes"].clone()).map_err(|e| e.to_string())?;
        if raw.get(&document.digest) != Some(&bytes) {
            return Err("supporting document changed".into());
        }
        if reopened
            .handle(Request::Artifact {
                project_id: gendesign_contracts::id(),
                digest: document.digest.clone(),
            })
            .is_ok()
        {
            return Err("wrong project accepted".into());
        }
    }
    let bundle = dir.path().join("portable-calibration");
    let exported = gendesign_artifacts::calibration_export::export(
        &project,
        &dataset.dataset_id,
        &bundle,
        |req| reopened.handle(req),
    )?;
    if exported["calibration_ready"] != false
        || exported["status"] != "integrity_checked_unverified"
    {
        return Err("export status invalid".into());
    }
    if let Some(doc) = dataset
        .supporting_documents
        .iter()
        .find(|d| d.role == "reference_provenance_json")
    {
        if exported["dataset_schema_version"] != dataset.schema_version
            || exported["reference_provenance"]["status"] != "digest_and_json_shape_checked"
            || exported["reference_provenance"]["sha256"] != doc.digest
            || exported["reference_provenance"]["source_and_contents"] != "unverified"
        {
            return Err("export provenance status invalid".into());
        }
    } else if exported["reference_provenance"]["status"] != "not_present" {
        return Err("absent provenance status invalid".into());
    }
    if exported["revision_process_checked"] != true
        || exported["captured_artifacts_checked"] != true
        || exported["mapping_consistency_checked"] != true
    {
        return Err("revision process not checked".into());
    }
    if let Some(dest) = env::var_os("GENDESIGN_TEST_CALIBRATION_EXPORT_COPY") {
        copy_tree(&bundle, &PathBuf::from(dest))?;
    }
    let manifest_path = bundle.join("manifest.json");
    let original_manifest = fs::read(&manifest_path).map_err(|e| e.to_string())?;
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&original_manifest).map_err(|e| e.to_string())?;
    manifest["revision"]["study"]["process_profile"] = serde_json::json!({"changed":true});
    fs::write(&manifest_path, gendesign_contracts::canonical(&manifest)?)
        .map_err(|e| e.to_string())?;
    if gendesign_artifacts::calibration_export::verify(&bundle).is_ok() {
        return Err("changed revision process accepted".into());
    }
    let mut legacy: serde_json::Value =
        serde_json::from_slice(&original_manifest).map_err(|e| e.to_string())?;
    for kind in ["source", "surface", "face_map"] {
        let hash = legacy["revision"][kind]["digest"]
            .as_str()
            .ok_or("revision digest missing")?
            .to_string();
        legacy["files"]
            .as_object_mut()
            .ok_or("file list invalid")?
            .remove(&hash);
    }
    legacy["schema_version"] = serde_json::json!(2);
    fs::write(&manifest_path, gendesign_contracts::canonical(&legacy)?)
        .map_err(|e| e.to_string())?;
    let second = gendesign_artifacts::calibration_export::verify(&bundle)?;
    if second["revision_process_checked"] != true || second["captured_artifacts_checked"] != false {
        return Err("version 2 status invalid".into());
    }
    legacy["schema_version"] = serde_json::json!(1);
    legacy
        .as_object_mut()
        .ok_or("manifest invalid")?
        .remove("revision");
    fs::write(&manifest_path, gendesign_contracts::canonical(&legacy)?)
        .map_err(|e| e.to_string())?;
    if gendesign_artifacts::calibration_export::verify(&bundle)?["revision_process_checked"]
        != false
    {
        return Err("legacy status invalid".into());
    }
    fs::write(&manifest_path, original_manifest).map_err(|e| e.to_string())?;
    let original_manifest = fs::read(&manifest_path).map_err(|e| e.to_string())?;
    let mut bad_manifest: serde_json::Value =
        serde_json::from_slice(&original_manifest).map_err(|e| e.to_string())?;
    let old_dataset = bad_manifest["record"]["receipt"]["dataset"]["digest"]
        .as_str()
        .ok_or("dataset digest missing")?
        .to_string();
    let mut changed_dataset: serde_json::Value = serde_json::from_slice(
        &fs::read(bundle.join("blobs").join(&old_dataset)).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let docs = changed_dataset["supporting_documents"]
        .as_array_mut()
        .ok_or("documents missing")?;
    let mapping_doc = docs
        .iter_mut()
        .find(|d| d["role"] == "specimen_label_mapping")
        .ok_or("mapping missing")?;
    let old_mapping = mapping_doc["digest"]
        .as_str()
        .ok_or("mapping digest missing")?
        .to_string();
    let mut mapping: serde_json::Value = serde_json::from_slice(
        &fs::read(bundle.join("blobs").join(&old_mapping)).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    mapping["specimens"][0]["specimen_id"] = serde_json::json!(gendesign_contracts::id());
    let mapping_bytes = gendesign_contracts::canonical(&mapping)?;
    let mapping_hash = gendesign_contracts::digest(&mapping_bytes);
    mapping_doc["digest"] = serde_json::json!(mapping_hash);
    mapping_doc["bytes"] = serde_json::json!(mapping_bytes.len());
    let new_dataset = gendesign_contracts::canonical(&changed_dataset)?;
    let dataset_hash = gendesign_contracts::digest(&new_dataset);
    bad_manifest["record"]["receipt"]["dataset"]["digest"] = serde_json::json!(dataset_hash);
    bad_manifest["record"]["receipt"]["dataset"]["bytes"] = serde_json::json!(new_dataset.len());
    let list = bad_manifest["files"]
        .as_object_mut()
        .ok_or("file list invalid")?;
    list.remove(&old_dataset);
    list.remove(&old_mapping);
    list.insert(dataset_hash.clone(), serde_json::json!(new_dataset.len()));
    list.insert(mapping_hash.clone(), serde_json::json!(mapping_bytes.len()));
    fs::write(bundle.join("blobs").join(&dataset_hash), new_dataset).map_err(|e| e.to_string())?;
    fs::write(bundle.join("blobs").join(&mapping_hash), mapping_bytes)
        .map_err(|e| e.to_string())?;
    fs::write(
        &manifest_path,
        gendesign_contracts::canonical(&bad_manifest)?,
    )
    .map_err(|e| e.to_string())?;
    if gendesign_artifacts::calibration_export::verify(&bundle).is_ok() {
        return Err("rehashed wrong mapping accepted".into());
    }
    fs::write(&manifest_path, original_manifest).map_err(|e| e.to_string())?;
    let original_manifest = fs::read(&manifest_path).map_err(|e| e.to_string())?;
    let mut changed: serde_json::Value =
        serde_json::from_slice(&original_manifest).map_err(|e| e.to_string())?;
    let old_source = changed["revision"]["source"]["digest"]
        .as_str()
        .ok_or("source digest missing")?
        .to_string();
    let mut source: serde_json::Value = serde_json::from_slice(
        &fs::read(bundle.join("blobs").join(&old_source)).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    source["gendesign_study"]["title"] = serde_json::json!("different study");
    let altered = gendesign_contracts::canonical(&source)?;
    let changed_hash = gendesign_contracts::digest(&altered);
    changed["revision"]["source"]["digest"] = serde_json::json!(changed_hash);
    changed["revision"]["source"]["bytes"] = serde_json::json!(altered.len());
    let list = changed["files"]
        .as_object_mut()
        .ok_or("file list invalid")?;
    list.remove(&old_source);
    list.insert(changed_hash.clone(), serde_json::json!(altered.len()));
    fs::write(bundle.join("blobs").join(&changed_hash), altered).map_err(|e| e.to_string())?;
    fs::write(&manifest_path, gendesign_contracts::canonical(&changed)?)
        .map_err(|e| e.to_string())?;
    if gendesign_artifacts::calibration_export::verify(&bundle).is_ok() {
        return Err("rehashed mismatched study accepted".into());
    }
    fs::write(&manifest_path, original_manifest).map_err(|e| e.to_string())?;
    let surface_hash = manifest["revision"]["surface"]["digest"]
        .as_str()
        .ok_or("surface digest missing")?;
    let surface_path = bundle.join("blobs").join(surface_hash);
    let original_surface = fs::read(&surface_path).map_err(|e| e.to_string())?;
    fs::write(&surface_path, b"corrupted").map_err(|e| e.to_string())?;
    if gendesign_artifacts::calibration_export::verify(&bundle).is_ok() {
        return Err("corrupt surface accepted".into());
    }
    fs::write(surface_path, original_surface).map_err(|e| e.to_string())?;
    if gendesign_artifacts::calibration_export::export(
        &project,
        &dataset.dataset_id,
        &bundle,
        |req| reopened.handle(req),
    )
    .is_ok()
    {
        return Err("existing export overwritten".into());
    }
    if gendesign_artifacts::calibration_export::export(
        &gendesign_contracts::id(),
        &dataset.dataset_id,
        &dir.path().join("wrong-project"),
        |req| reopened.handle(req),
    )
    .is_ok()
    {
        return Err("wrong project exported".into());
    }
    let document = dataset
        .supporting_documents
        .first()
        .ok_or("document required")?;
    fs::write(bundle.join("blobs").join(&document.digest), b"corrupted")
        .map_err(|e| e.to_string())?;
    if gendesign_artifacts::calibration_export::verify(&bundle).is_ok() {
        return Err("corruption accepted".into());
    }
    println!(
        "{}",
        serde_json::json!({"calibration_ready":false,"record_reopened":true,"supporting_documents_verified":dataset.supporting_documents.len(),"mapping_consistency_checked":true,"rehashed_wrong_mapping_refused":true,"wrong_project_refused":true,"portable_export_verified":true,"revision_process_checked":true,"captured_artifacts_checked":true,"corrupt_surface_refused":true,"rehashed_wrong_study_refused":true,"changed_revision_process_refused":true,"legacy_export_inspected_with_limit":true,"existing_export_refused":true,"wrong_project_export_refused":true,"corrupt_export_refused":true,"qualification":"synthetic_in_process_unverified"})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
