//! Stage exact calibration records in a content-addressed store, without
//! authentication, project publication or material calibration claims.
use crate::Store;
use gendesign_contracts::{Artifact, calibration::CalibrationDataset, canonical, digest};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SpecimenMapping {
    metadata_sha256: String,
    process_sha256: String,
    specimens: Vec<SpecimenMappingEntry>,
    status: String,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SpecimenMappingEntry {
    label: String,
    specimen_id: String,
    raw_sha256: String,
}

/// Check declared mapping and CSV identity consistency, without authenticating
/// labels, measurements or their physical origin.
pub fn validate_mapping(
    dataset: &CalibrationDataset,
    supplied: &BTreeMap<String, Vec<u8>>,
) -> Result<bool, String> {
    dataset.validate()?;
    if dataset.mapping_scheme.is_none() {
        return Ok(false);
    }
    let metadata = dataset
        .supporting_documents
        .iter()
        .find(|a| a.role == "specimen_metadata_csv")
        .ok_or("CALIBRATION_MAPPING_INVALID")?;
    let mapping = dataset
        .supporting_documents
        .iter()
        .find(|a| a.role == "specimen_label_mapping")
        .ok_or("CALIBRATION_MAPPING_INVALID")?;
    for doc in [metadata, mapping] {
        let bytes = supplied
            .get(&doc.digest)
            .ok_or("CALIBRATION_DOCUMENT_MISSING")?;
        if bytes.len() as u64 != doc.bytes || digest(bytes) != doc.digest {
            return Err("CALIBRATION_DOCUMENT_DIGEST_MISMATCH".into());
        }
    }
    let data: SpecimenMapping = serde_json::from_slice(
        supplied
            .get(&mapping.digest)
            .ok_or("CALIBRATION_DOCUMENT_MISSING")?,
    )
    .map_err(|_| "CALIBRATION_MAPPING_INVALID")?;
    if data.status != "prepared_unverified"
        || data.metadata_sha256 != metadata.digest
        || data.process_sha256 != dataset.process.digest
        || data.specimens.len() != dataset.specimens.len()
    {
        return Err("CALIBRATION_MAPPING_INVALID".into());
    }
    let expected: BTreeMap<_, _> = dataset
        .specimens
        .iter()
        .map(|s| (s.specimen_id.as_str(), s.measurement.digest.as_str()))
        .collect();
    let mut ids = BTreeSet::new();
    let mut labels = BTreeSet::new();
    for entry in &data.specimens {
        if entry.label.trim().is_empty()
            || entry.label.len() > 128
            || entry.label.chars().any(char::is_control)
            || !labels.insert(&entry.label)
            || !ids.insert(&entry.specimen_id)
            || expected.get(entry.specimen_id.as_str()) != Some(&entry.raw_sha256.as_str())
        {
            return Err("CALIBRATION_MAPPING_INVALID".into());
        }
    }
    let metadata_bytes = supplied
        .get(&metadata.digest)
        .ok_or("CALIBRATION_DOCUMENT_MISSING")?;
    let mut reader = csv::ReaderBuilder::new().from_reader(metadata_bytes.as_slice());
    let headers = reader
        .headers()
        .map_err(|_| "CALIBRATION_MAPPING_INVALID")?
        .clone();
    let column = |name: &str| -> Result<usize, String> {
        let mut matches = headers
            .iter()
            .enumerate()
            .filter(|(_, header)| *header == name);
        let index = matches.next().ok_or("CALIBRATION_MAPPING_INVALID")?.0;
        if matches.next().is_some() {
            return Err("CALIBRATION_MAPPING_INVALID".into());
        }
        Ok(index)
    };
    let label_column = column("specimen_id")?;
    let digest_column = column("raw_file_sha256")?;
    let status_column = column("test_status")?;
    let structured = dataset.mapping_scheme.as_deref() == Some("gendesign_specimen_mapping_v2");
    let optional_column = |name: &str| -> Result<Option<usize>, String> {
        let found: Vec<_> = headers
            .iter()
            .enumerate()
            .filter(|(_, h)| *h == name)
            .map(|(i, _)| i)
            .collect();
        if found.len() > 1 {
            return Err("CALIBRATION_MAPPING_INVALID".into());
        }
        Ok(found.first().copied())
    };
    let rate_column = if structured {
        optional_column("strain_rate_per_s")?
    } else {
        None
    };
    let mut frame_columns = Vec::new();
    if structured {
        for i in 1..=3 {
            for j in 1..=3 {
                frame_columns.push(optional_column(&format!("specimen_to_material_{i}{j}"))?);
            }
        }
        if frame_columns.iter().any(Option::is_some) && frame_columns.iter().any(Option::is_none) {
            return Err("CALIBRATION_MAPPING_INVALID".into());
        }
    }
    let expected_rows: BTreeMap<_, _> = data
        .specimens
        .iter()
        .map(|entry| (entry.label.as_str(), entry.raw_sha256.as_str()))
        .collect();
    let mut csv_labels = BTreeSet::new();
    for row in reader.records() {
        let row = row.map_err(|_| "CALIBRATION_MAPPING_INVALID")?;
        let label = row
            .get(label_column)
            .ok_or("CALIBRATION_MAPPING_INVALID")?
            .trim();
        let raw_digest = row
            .get(digest_column)
            .ok_or("CALIBRATION_MAPPING_INVALID")?
            .trim();
        let status = row
            .get(status_column)
            .ok_or("CALIBRATION_MAPPING_INVALID")?
            .trim();
        if !status.eq_ignore_ascii_case("measured")
            || expected_rows.get(label) != Some(&raw_digest)
            || !csv_labels.insert(label.to_owned())
        {
            return Err("CALIBRATION_MAPPING_INVALID".into());
        }
        if structured {
            let entry = data
                .specimens
                .iter()
                .find(|e| e.label == label)
                .ok_or("CALIBRATION_MAPPING_INVALID")?;
            let specimen = dataset
                .specimens
                .iter()
                .find(|s| s.specimen_id == entry.specimen_id)
                .ok_or("CALIBRATION_MAPPING_INVALID")?;
            let read_number = |index: Option<usize>| -> Result<Option<f64>, String> {
                let Some(index) = index else { return Ok(None) };
                let value = row.get(index).ok_or("CALIBRATION_MAPPING_INVALID")?.trim();
                if value.is_empty() {
                    return Ok(None);
                }
                let parsed: f64 = value.parse().map_err(|_| "CALIBRATION_MAPPING_INVALID")?;
                if !parsed.is_finite() {
                    return Err("CALIBRATION_MAPPING_INVALID".into());
                }
                Ok(Some(parsed))
            };
            if read_number(rate_column)? != specimen.strain_rate_per_s {
                return Err("CALIBRATION_MAPPING_INVALID".into());
            }
            let values: Vec<_> = frame_columns
                .iter()
                .map(|c| read_number(*c))
                .collect::<Result<_, _>>()?;
            match specimen.specimen_to_material {
                None if values.iter().all(Option::is_none) => {}
                Some(frame)
                    if values.len() == 9
                        && values
                            .iter()
                            .enumerate()
                            .all(|(i, v)| *v == Some(frame[i / 3][i % 3])) => {}
                _ => return Err("CALIBRATION_MAPPING_INVALID".into()),
            }
        }
    }
    if csv_labels.len() != expected_rows.len() {
        return Err("CALIBRATION_MAPPING_INVALID".into());
    }
    Ok(true)
}

/// Check the shape of retained reference provenance; its claims remain unverified.
pub fn validate_reference_provenance(
    dataset: &CalibrationDataset,
    supplied: &BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    for document in &dataset.supporting_documents {
        if document.role == "reference_provenance_json" {
            let bytes = supplied
                .get(&document.digest)
                .ok_or("CALIBRATION_DOCUMENT_MISSING")?;
            if bytes.len() as u64 != document.bytes || digest(bytes) != document.digest {
                return Err("CALIBRATION_DOCUMENT_DIGEST_MISMATCH".into());
            }
            if !serde_json::from_slice::<Value>(bytes).is_ok_and(|v| v.is_object()) {
                return Err("CALIBRATION_PROVENANCE_DOCUMENT_INVALID".into());
            }
        }
    }
    Ok(())
}

/// Validate all caller-provided data before staging. The process JSON must be
/// canonical so its exact bytes can be compared to a captured process profile.
/// Duplicate raw hashes are reported, not interpreted as independent replicates.
/// A storage failure can leave unreferenced blobs; no project references are created.
pub fn stage(
    store: &Store,
    dataset: &CalibrationDataset,
    process: &[u8],
    raw: &BTreeMap<String, Vec<u8>>,
) -> Result<Value, String> {
    dataset.validate()?;
    if process.len() as u64 != dataset.process.bytes || digest(process) != dataset.process.digest {
        return Err("CALIBRATION_PROCESS_DIGEST_MISMATCH".into());
    }
    let profile: Value =
        serde_json::from_slice(process).map_err(|_| "CALIBRATION_PROCESS_INVALID")?;
    if !profile.is_object() || canonical(&profile)? != process {
        return Err("CALIBRATION_PROCESS_NOT_CANONICAL".into());
    }
    let required: BTreeSet<_> = dataset
        .specimens
        .iter()
        .map(|s| s.measurement.digest.clone())
        .chain(
            dataset
                .additional_streams
                .iter()
                .map(|s| s.measurement.digest.clone()),
        )
        .chain(
            dataset
                .supporting_documents
                .iter()
                .map(|d| d.digest.clone()),
        )
        .collect();
    if raw.keys().cloned().collect::<BTreeSet<_>>() != required {
        return Err("CALIBRATION_RAW_SET_MISMATCH".into());
    }
    let mut counts = BTreeMap::<String, usize>::new();
    let mut missing = Vec::new();
    for specimen in &dataset.specimens {
        let bytes = raw
            .get(&specimen.measurement.digest)
            .ok_or("CALIBRATION_RAW_MISSING")?;
        let count = counts
            .entry(specimen.measurement.digest.clone())
            .or_default();
        if *count == 0 {
            specimen.check_measurement(bytes)?;
        }
        *count += 1;
        missing.push(
            json!({"specimen_id":specimen.specimen_id,"issues":specimen.missing_evidence()?}),
        );
    }
    for stream in &dataset.additional_streams {
        stream.check_measurement(
            raw.get(&stream.measurement.digest)
                .ok_or("CALIBRATION_RAW_MISSING")?,
        )?;
    }
    let duplicates: Vec<_> = counts
        .iter()
        .filter(|(_, n)| **n > 1)
        .map(|(h, n)| json!({"sha256":h,"specimens":n}))
        .collect();
    for document in &dataset.supporting_documents {
        let bytes = raw
            .get(&document.digest)
            .ok_or("CALIBRATION_DOCUMENT_MISSING")?;
        if bytes.len() as u64 != document.bytes || digest(bytes) != document.digest {
            return Err("CALIBRATION_DOCUMENT_DIGEST_MISMATCH".into());
        }
    }
    validate_reference_provenance(dataset, raw)?;
    let mapping_checked = validate_mapping(dataset, raw)?;
    let manifest = canonical(dataset)?;
    if manifest.len() > 2 * 1024 * 1024 {
        return Err("CALIBRATION_DATASET_METADATA_LIMIT".into());
    }
    let mut artifacts: Vec<Artifact> =
        vec![store.put("process_profile", "application/json", process)?];
    for (hash, bytes) in raw.iter().filter(|(hash, _)| {
        !dataset
            .supporting_documents
            .iter()
            .any(|doc| &doc.digest == *hash)
    }) {
        let a = store.put("raw_measurements", "application/octet-stream", bytes)?;
        if &a.digest != hash {
            return Err("CALIBRATION_RAW_DIGEST_MISMATCH".into());
        }
        artifacts.push(a);
    }
    for document in &dataset.supporting_documents {
        let bytes = raw
            .get(&document.digest)
            .ok_or("CALIBRATION_DOCUMENT_MISSING")?;
        artifacts.push(store.put(&document.role, &document.media_type, bytes)?);
    }
    let dataset_artifact = store.put("calibration_dataset", "application/json", &manifest)?;
    Ok(
        json!({"schema_version":1,"status":"staged_unpublished_unverified","calibration_ready":false,"dataset":dataset_artifact,"artifacts":artifacts,"specimens":missing,"duplicate_raw_digests":duplicates,"mapping_consistency_checked":mapping_checked,"limitations":["source, instrument and reviewer not authenticated","CSV values beyond specimen label, raw digest and test status are not verified","not a material fit or applicability assessment","no project references created"]}),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use gendesign_contracts::{
        calibration::{CalibrationSpecimen, MeasurementOrigin},
        id,
    };
    fn specimen(process: &[u8], raw: &[u8]) -> CalibrationSpecimen {
        CalibrationSpecimen {
            schema_version: 1,
            specimen_id: id(),
            process_sha256: digest(process),
            measurement: Artifact {
                digest: digest(raw),
                role: "raw_measurements".into(),
                media_type: "text/csv".into(),
                bytes: raw.len() as u64,
            },
            origin: MeasurementOrigin::OriginalInstrumentFile,
            original_sha256: Some(digest(raw)),
            source_title: "synthetic test".into(),
            source_reference: None,
            source_license: None,
            test_method: "test only".into(),
            dimensions_m: None,
            mass_kg: None,
            specimen_to_material: None,
            specimen_age_s: None,
            test_temperature_k: None,
            relative_humidity_fraction: None,
            strain_rate_per_s: None,
            force_uncertainty_n: None,
            displacement_uncertainty_m: None,
            instrument_description: None,
            conditioning_description: None,
            known_issues: vec![],
        }
    }
    #[test]
    fn stage_preserves_exact_bytes_and_never_claims_calibration() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let process = br#"{"machine":"test"}"#;
        let bytes = b"time,load\n0,1\n";
        let first = specimen(process, bytes);
        let mut second = first.clone();
        second.specimen_id = id();
        let dataset = CalibrationDataset {
            schema_version: 1,
            dataset_id: id(),
            process: Artifact {
                digest: digest(process),
                role: "process_profile".into(),
                media_type: "application/json".into(),
                bytes: process.len() as u64,
            },
            mapping_scheme: None,
            additional_streams: vec![],
            supporting_documents: vec![],
            specimens: vec![first, second],
        };
        let raw = BTreeMap::from([(digest(bytes), bytes.to_vec())]);
        let result = stage(&store, &dataset, process, &raw).unwrap();
        assert_eq!(result["calibration_ready"], false);
        assert_eq!(result["status"], "staged_unpublished_unverified");
        assert_eq!(result["duplicate_raw_digests"].as_array().unwrap().len(), 1);
        assert_eq!(store.read(&digest(bytes)).unwrap(), bytes);
        assert_eq!(store.read(&digest(process)).unwrap(), process);
        let recorded = store
            .read(result["dataset"]["digest"].as_str().unwrap())
            .unwrap();
        assert_eq!(recorded, canonical(&dataset).unwrap());
        let old: serde_json::Value = serde_json::from_slice(&recorded).unwrap();
        assert!(old.get("mapping_scheme").is_none());
        assert!(old.get("supporting_documents").is_none());
        assert!(
            result["specimens"][0]["issues"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "source_and_review_not_authenticated")
        );
    }
    #[test]
    fn versioned_reference_provenance_is_digest_checked_and_unverified() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let process = br#"{"machine":"test"}"#;
        let raw = b"measurement";
        let provenance = br#"{"status":"unverified"}"#;
        let mut dataset = CalibrationDataset {
            schema_version: 1,
            dataset_id: id(),
            process: Artifact {
                digest: digest(process),
                role: "process_profile".into(),
                media_type: "application/json".into(),
                bytes: process.len() as u64,
            },
            specimens: vec![specimen(process, raw)],
            mapping_scheme: None,
            additional_streams: vec![],
            supporting_documents: vec![Artifact {
                digest: digest(provenance),
                role: "reference_provenance_json".into(),
                media_type: "application/json".into(),
                bytes: provenance.len() as u64,
            }],
        };
        let mut supplied = BTreeMap::from([
            (digest(raw), raw.to_vec()),
            (digest(provenance), provenance.to_vec()),
        ]);
        assert!(stage(&store, &dataset, process, &supplied).is_err());
        dataset.schema_version = 2;
        let result = stage(&store, &dataset, process, &supplied).unwrap();
        assert_eq!(result["calibration_ready"], false);
        assert_eq!(store.read(&digest(provenance)).unwrap(), provenance);
        supplied.insert(digest(provenance), b"tampered".to_vec());
        assert!(stage(&store, &dataset, process, &supplied).is_err());
        let invalid = b"[]";
        dataset.supporting_documents[0].digest = digest(invalid);
        dataset.supporting_documents[0].bytes = invalid.len() as u64;
        supplied = BTreeMap::from([
            (digest(raw), raw.to_vec()),
            (digest(invalid), invalid.to_vec()),
        ]);
        assert_eq!(
            stage(&store, &dataset, process, &supplied).unwrap_err(),
            "CALIBRATION_PROVENANCE_DOCUMENT_INVALID"
        );
    }
    #[test]
    fn shared_source_limit_counts_distinct_files_and_rejects_inconsistent_lengths() {
        let process = br#"{"machine":"test"}"#;
        let mut first = specimen(process, b"raw");
        first.measurement.bytes = gendesign_contracts::MAX_ARTIFACT as u64;
        let mut specimens = Vec::new();
        for _ in 0..10 {
            let mut next = first.clone();
            next.specimen_id = id();
            specimens.push(next);
        }
        let mut dataset = CalibrationDataset {
            schema_version: 1,
            dataset_id: id(),
            process: Artifact {
                digest: digest(process),
                role: "process_profile".into(),
                media_type: "application/json".into(),
                bytes: process.len() as u64,
            },
            mapping_scheme: None,
            additional_streams: vec![],
            supporting_documents: vec![],
            specimens,
        };
        dataset.validate().unwrap();
        dataset.specimens[1].measurement.bytes -= 1;
        assert!(dataset.validate().unwrap_err().contains("SIZE_CONFLICT"));
        for (i, specimen) in dataset.specimens.iter_mut().enumerate() {
            specimen.measurement.digest = digest(format!("distinct-{i}").as_bytes());
            specimen.original_sha256 = Some(specimen.measurement.digest.clone());
            specimen.measurement.bytes = gendesign_contracts::MAX_ARTIFACT as u64;
        }
        assert!(dataset.validate().unwrap_err().contains("DATASET_LIMIT"));
    }
    #[test]
    fn invalid_data_rejected_before_staging() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let process = br#"{"machine":"test"}"#;
        let bytes = b"raw";
        let first = specimen(process, bytes);
        let dataset = CalibrationDataset {
            schema_version: 1,
            dataset_id: id(),
            process: Artifact {
                digest: digest(process),
                role: "process_profile".into(),
                media_type: "application/json".into(),
                bytes: process.len() as u64,
            },
            mapping_scheme: None,
            additional_streams: vec![],
            supporting_documents: vec![],
            specimens: vec![first],
        };
        let wrong = BTreeMap::from([(digest(bytes), b"tampered".to_vec())]);
        assert!(stage(&store, &dataset, process, &wrong).is_err());
        assert!(stage(&store, &dataset, process, &BTreeMap::new()).is_err());
        let mut duplicate = dataset.clone();
        duplicate.specimens.push(duplicate.specimens[0].clone());
        assert!(duplicate.validate().is_err());
        let noncanonical = br#"{ "machine": "test" }"#;
        let mut noncanonical_dataset = dataset.clone();
        noncanonical_dataset.process.digest = digest(noncanonical);
        noncanonical_dataset.process.bytes = noncanonical.len() as u64;
        noncanonical_dataset.specimens[0].process_sha256 = digest(noncanonical);
        let correct_raw = BTreeMap::from([(digest(bytes), bytes.to_vec())]);
        assert!(
            stage(&store, &noncanonical_dataset, noncanonical, &correct_raw)
                .unwrap_err()
                .contains("NOT_CANONICAL")
        );
        assert!(std::fs::read_dir(dir.path()).unwrap().next().is_none());
    }
}
