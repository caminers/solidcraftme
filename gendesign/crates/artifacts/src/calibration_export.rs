//! Portable unverified calibration records; hashes do not authenticate sources.
use gendesign_contracts::{
    Artifact, MAX_ARTIFACT, Request, Revision, calibration::CalibrationDataset, canonical, digest,
    valid_digest, valid_id,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::Path,
};

fn fetch<F: FnMut(Request) -> Result<Value, String>>(
    project: &str,
    hash: &str,
    expected: u64,
    request: &mut F,
) -> Result<Vec<u8>, String> {
    if !valid_digest(hash) || expected == 0 || expected > MAX_ARTIFACT as u64 {
        return Err("CALIBRATION_EXPORT_ARTIFACT_INVALID".into());
    }
    let result = request(Request::Artifact {
        project_id: project.into(),
        digest: hash.into(),
    })?;
    if result["digest"] != hash {
        return Err("CALIBRATION_EXPORT_ARTIFACT_IDENTITY".into());
    }
    let bytes: Vec<u8> =
        serde_json::from_value(result["bytes"].clone()).map_err(|e| e.to_string())?;
    if bytes.len() as u64 != expected || digest(&bytes) != hash {
        return Err("CALIBRATION_EXPORT_ARTIFACT_CORRUPT".into());
    }
    Ok(bytes)
}
fn dataset_descriptor(record: &Value, dataset_id: &str) -> Result<Artifact, String> {
    if record["schema_version"] != 1
        || record["dataset_id"] != dataset_id
        || record["status"] != "recorded_unverified"
        || record["calibration_ready"] != false
        || record["receipt"]["calibration_ready"] != false
        || !record["revision_id"].as_str().is_some_and(valid_id)
    {
        return Err("CALIBRATION_EXPORT_RECORD_INVALID".into());
    }
    let a: Artifact =
        serde_json::from_value(record["receipt"]["dataset"].clone()).map_err(|e| e.to_string())?;
    if a.role != "calibration_dataset"
        || a.media_type != "application/json"
        || !valid_digest(&a.digest)
        || a.bytes == 0
        || a.bytes > 2 * 1024 * 1024
    {
        return Err("CALIBRATION_EXPORT_RECORD_INVALID".into());
    }
    Ok(a)
}
fn expected(
    dataset: &CalibrationDataset,
    descriptor: &Artifact,
    revision: Option<&Revision>,
) -> Result<BTreeMap<String, u64>, String> {
    dataset.validate()?;
    let mut files = BTreeMap::new();
    for a in std::iter::once(descriptor)
        .chain(std::iter::once(&dataset.process))
        .chain(dataset.specimens.iter().map(|s| &s.measurement))
        .chain(dataset.additional_streams.iter().map(|s| &s.measurement))
        .chain(dataset.supporting_documents.iter())
        .chain(
            revision
                .into_iter()
                .flat_map(|r| [&r.source, &r.surface, &r.face_map]),
        )
    {
        if !valid_digest(&a.digest) || a.bytes == 0 || a.bytes > MAX_ARTIFACT as u64 {
            return Err("CALIBRATION_EXPORT_ARTIFACT_INVALID".into());
        }
        if let Some(old) = files.insert(a.digest.clone(), a.bytes)
            && old != a.bytes
        {
            return Err("CALIBRATION_EXPORT_SIZE_CONFLICT".into());
        }
    }
    Ok(files)
}
fn check_revision(
    revision: &Revision,
    project: &str,
    record: &Value,
    dataset: &CalibrationDataset,
) -> Result<(), String> {
    if revision.schema_version != 1
        || revision.study.project_id != project
        || record["revision_id"] != revision.revision_id
        || digest(&canonical(&revision.study.process_profile)?) != dataset.process.digest
    {
        return Err("CALIBRATION_EXPORT_REVISION_MISMATCH".into());
    }
    if revision.source.role != "source_cad"
        || revision.source.media_type != "application/vnd.solidcraft+json"
        || revision.surface.role != "engineering_surface"
        || revision.surface.media_type != "model/3mf"
        || revision.face_map.role != "region_map"
        || revision.face_map.media_type != "application/json"
    {
        return Err("CALIBRATION_EXPORT_REVISION_ARTIFACT_INVALID".into());
    }
    Ok(())
}
fn read_checked(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > max {
        return Err("CALIBRATION_EXPORT_FILE_INVALID".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max {
        return Err("CALIBRATION_EXPORT_FILE_INVALID".into());
    }
    Ok(bytes)
}
/// Download an explicitly unverified record and its digest-addressed files.
/// Destination is exclusively created; on failure it can contain a partial export.
pub fn export<F: FnMut(Request) -> Result<Value, String>>(
    project: &str,
    dataset_id: &str,
    dest: &Path,
    mut request: F,
) -> Result<Value, String> {
    if !valid_id(project) || !valid_id(dataset_id) {
        return Err("CALIBRATION_EXPORT_IDENTITY_INVALID".into());
    }
    let export_descriptor = request(Request::CalibrationExportDescriptor {
        project_id: project.into(),
        dataset_id: dataset_id.into(),
    })?;
    if export_descriptor["schema_version"] != 1
        || export_descriptor["project_id"] != project
        || export_descriptor["calibration_ready"] != false
        || export_descriptor["status"] != "unverified_calibration_export_descriptor"
    {
        return Err("CALIBRATION_EXPORT_DESCRIPTOR_INVALID".into());
    }
    let record = export_descriptor["record"].clone();
    let revision: Revision =
        serde_json::from_value(export_descriptor["revision"].clone()).map_err(|e| e.to_string())?;
    let descriptor = dataset_descriptor(&record, dataset_id)?;
    let dataset_bytes = fetch(project, &descriptor.digest, descriptor.bytes, &mut request)?;
    let dataset: CalibrationDataset =
        serde_json::from_slice(&dataset_bytes).map_err(|e| e.to_string())?;
    if dataset.dataset_id != dataset_id || canonical(&dataset)? != dataset_bytes {
        return Err("CALIBRATION_EXPORT_DATASET_INVALID".into());
    }
    check_revision(&revision, project, &record, &dataset)?;
    let files = expected(&dataset, &descriptor, Some(&revision))?;
    fs::create_dir(dest).map_err(|e| format!("CALIBRATION_EXPORT_DESTINATION: {e}"))?;
    fs::create_dir(dest.join("blobs")).map_err(|e| e.to_string())?;
    for (hash, size) in &files {
        let bytes = if *hash == descriptor.digest {
            dataset_bytes.clone()
        } else {
            fetch(project, hash, *size, &mut request)?
        };
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest.join("blobs").join(hash))
            .map_err(|e| e.to_string())?;
        output.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    let manifest = json!({"schema_version":3,"kind":"unverified_calibration_export","project_id":project,"dataset_id":dataset_id,"record":record,"revision":revision,"files":files,"calibration_ready":false});
    let bytes = canonical(&manifest)?;
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest.join("manifest.json"))
        .map_err(|e| e.to_string())?;
    output.write_all(&bytes).map_err(|e| e.to_string())?;
    verify(dest)
}
/// Check bundle contents and identities; does not authenticate any source.
pub fn verify(root: &Path) -> Result<Value, String> {
    if !fs::symlink_metadata(root)
        .map_err(|e| e.to_string())?
        .is_dir()
        || !fs::symlink_metadata(root.join("blobs"))
            .map_err(|e| e.to_string())?
            .is_dir()
    {
        return Err("CALIBRATION_EXPORT_FILE_INVALID".into());
    }
    let bytes = read_checked(&root.join("manifest.json"), 2 * 1024 * 1024)?;
    let manifest: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let project = manifest["project_id"]
        .as_str()
        .filter(|v| valid_id(v))
        .ok_or("CALIBRATION_EXPORT_IDENTITY_INVALID")?;
    let id = manifest["dataset_id"]
        .as_str()
        .filter(|v| valid_id(v))
        .ok_or("CALIBRATION_EXPORT_IDENTITY_INVALID")?;
    let version = manifest["schema_version"]
        .as_u64()
        .ok_or("CALIBRATION_EXPORT_MANIFEST_INVALID")?;
    if !(1..=3).contains(&version)
        || manifest["kind"] != "unverified_calibration_export"
        || manifest["calibration_ready"] != false
    {
        return Err("CALIBRATION_EXPORT_MANIFEST_INVALID".into());
    }
    let descriptor = dataset_descriptor(&manifest["record"], id)?;
    let dataset_bytes = read_checked(
        &root.join("blobs").join(&descriptor.digest),
        2 * 1024 * 1024,
    )?;
    if dataset_bytes.len() as u64 != descriptor.bytes || digest(&dataset_bytes) != descriptor.digest
    {
        return Err("CALIBRATION_EXPORT_DATASET_INVALID".into());
    }
    let dataset: CalibrationDataset =
        serde_json::from_slice(&dataset_bytes).map_err(|e| e.to_string())?;
    if dataset.dataset_id != id || canonical(&dataset)? != dataset_bytes {
        return Err("CALIBRATION_EXPORT_DATASET_INVALID".into());
    }
    let revision = if version >= 2 {
        let revision: Revision =
            serde_json::from_value(manifest["revision"].clone()).map_err(|e| e.to_string())?;
        check_revision(&revision, project, &manifest["record"], &dataset)?;
        Some(revision)
    } else {
        None
    };
    let files = expected(
        &dataset,
        &descriptor,
        if version >= 3 {
            revision.as_ref()
        } else {
            None
        },
    )?;
    let declared: BTreeMap<String, u64> =
        serde_json::from_value(manifest["files"].clone()).map_err(|e| e.to_string())?;
    if declared != files {
        return Err("CALIBRATION_EXPORT_FILE_LIST_INVALID".into());
    }
    let mut supporting = BTreeMap::new();
    for (hash, size) in &files {
        let bytes = read_checked(&root.join("blobs").join(hash), *size)?;
        if bytes.len() as u64 != *size || digest(&bytes) != *hash {
            return Err("CALIBRATION_EXPORT_ARTIFACT_CORRUPT".into());
        }
        if dataset
            .supporting_documents
            .iter()
            .any(|d| d.role == "reference_provenance_json" && d.digest == *hash)
            && !serde_json::from_slice::<Value>(&bytes).is_ok_and(|v| v.is_object())
        {
            return Err("CALIBRATION_PROVENANCE_DOCUMENT_INVALID".into());
        }
        if *hash == dataset.process.digest {
            let profile: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            if !profile.is_object() || canonical(&profile)? != bytes {
                return Err("CALIBRATION_EXPORT_PROCESS_INVALID".into());
            }
        }
        if let Some(revision) = revision.as_ref().filter(|_| version >= 3) {
            if *hash == revision.source.digest {
                let mut source: Value =
                    serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                let study = source
                    .as_object_mut()
                    .ok_or("CALIBRATION_EXPORT_SOURCE_INVALID")?
                    .remove("gendesign_study")
                    .ok_or("CALIBRATION_EXPORT_SOURCE_INVALID")?;
                if canonical(&study)? != canonical(&revision.study)?
                    || digest(&canonical(&source)?) != revision.geometry_fingerprint
                {
                    return Err("CALIBRATION_EXPORT_SOURCE_INVALID".into());
                }
            }
            if *hash == revision.face_map.digest {
                let map: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                if !map.is_object() || canonical(&map)? != bytes {
                    return Err("CALIBRATION_EXPORT_FACE_MAP_INVALID".into());
                }
            }
        }
        if dataset.mapping_scheme.is_some()
            && dataset
                .supporting_documents
                .iter()
                .any(|d| &d.digest == hash)
        {
            supporting.insert(hash.clone(), bytes);
        }
    }
    let mapping_checked = crate::calibration_dataset::validate_mapping(&dataset, &supporting)?;
    if mapping_checked && manifest["record"]["receipt"]["mapping_consistency_checked"] != true {
        return Err("CALIBRATION_EXPORT_RECORD_INVALID".into());
    }
    let provenance = dataset.supporting_documents.iter().find(|d| d.role == "reference_provenance_json")
        .map_or_else(|| json!({"status":"not_present"}), |d| json!({"status":"digest_and_json_shape_checked","sha256":d.digest,"bytes":d.bytes,"source_and_contents":"unverified"}));
    Ok(
        json!({"project_id":project,"dataset_id":id,"dataset_schema_version":dataset.schema_version,"additional_stream_count":dataset.additional_streams.len(),"revision_id":manifest["record"]["revision_id"],"blob_count":files.len(),"revision_process_checked":version>=2,"captured_artifacts_checked":version>=3,"mapping_consistency_checked":mapping_checked,"reference_provenance":provenance,"calibration_ready":false,"status":"integrity_checked_unverified","limitations":["source, measurement and review not authenticated","additional stream associations and synchronization are caller claims","CSV values beyond specimen label, raw digest and test status are not verified",if version>=2 {"captured revision is not independently authenticated"} else {"revision process relationship relies on the exporting service"},"no physical calibration or applicability decision"]}),
    )
}
