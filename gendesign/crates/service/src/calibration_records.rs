//! Internal calibration dataset intake. This is not an authenticated review or
//! calibrated analysis admission. The service protocol exposes record intake and retrieval.
use super::{Result, Service, err, now};
use gendesign_analysis::profile::{AnalysisProfile, CalibrationProvenance};
use gendesign_contracts::{
    Artifact,
    calibration::{CalibrationDataset, ClaimedCalibrationEnvelope},
    canonical, digest,
};
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Summarize recorded metadata associated with the selected raw bytes. Reported
/// temperatures are individual test conditions, not a derived service envelope.
fn selected_measurement_context(
    dataset: &CalibrationDataset,
    claim: &ClaimedCalibrationEnvelope,
) -> Result<Value> {
    let selected: Vec<_> = dataset
        .specimens
        .iter()
        .filter(|s| s.measurement.digest == claim.raw_sha256)
        .collect();
    if selected.is_empty() {
        return Err("CALIBRATION_RAW_NOT_IN_DATASET".into());
    }
    let mut entries = Vec::with_capacity(selected.len());
    let mut within = 0usize;
    let mut outside = 0usize;
    let mut unknown = 0usize;
    for specimen in &selected {
        let streams: Vec<_> = dataset.additional_streams.iter().filter(|s| s.specimen_id == specimen.specimen_id).map(|s| json!({"channel":s.channel,"sha256":s.measurement.digest,"bytes":s.measurement.bytes,"media_type":s.measurement.media_type,"origin":s.origin,"original_sha256":s.original_sha256})).collect();
        let temperature_status = match specimen.test_temperature_k {
            None => {
                unknown += 1;
                "unknown"
            }
            Some(t) if t < claim.temperature_min_k || t > claim.temperature_max_k => {
                outside += 1;
                "outside_caller_claim"
            }
            Some(_) => {
                within += 1;
                "inside_caller_claim"
            }
        };
        entries.push(json!({"specimen_id":specimen.specimen_id,"measurement_origin":specimen.origin,"original_sha256":specimen.original_sha256,
            "reported_test_temperature_k":specimen.test_temperature_k,"temperature_vs_caller_claim":temperature_status,
            "reported_strain_rate_per_s":specimen.strain_rate_per_s,"specimen_to_material":specimen.specimen_to_material,"additional_streams":streams,
            "missing_evidence":specimen.missing_evidence()?,"known_issues":specimen.known_issues}));
    }
    Ok(
        json!({"status":"reported_metadata_unverified","selected_specimen_count":selected.len(),"raw_digest_shared_by_multiple_specimens":selected.len()>1,
        "temperature_counts":{"inside_caller_claim":within,"outside_caller_claim":outside,"unknown":unknown},"specimens":entries,
        "limitations":["reported test temperatures are individual observations, not a validated temperature envelope","hash identity does not authenticate measurement origin or associate material properties with a fit","additional stream association, channel and synchronization are unverified caller claims","test duration and strain-rate applicability are not established"]}),
    )
}

impl Service {
    /// Screen an explicitly unverified caller claim against frozen conditions.
    pub fn calibration_preflight(
        &self,
        project: &str,
        revision_id: &str,
        dataset_id: &str,
        material_to_part: [[f64; 3]; 3],
        claim: &ClaimedCalibrationEnvelope,
    ) -> Result<Value> {
        let revision = self.revision(project, revision_id)?;
        self.check_inputs(&revision)?;
        let record = self.calibration_record(project, dataset_id)?;
        if record["revision_id"] != revision_id {
            return Err("CALIBRATION_REVISION_MISMATCH".into());
        }
        let descriptor: Artifact =
            serde_json::from_value(record["receipt"]["dataset"].clone()).map_err(err)?;
        let dataset: CalibrationDataset =
            serde_json::from_slice(&self.store.read(&descriptor.digest)?).map_err(err)?;
        let specimens: Vec<_> = dataset
            .specimens
            .iter()
            .filter(|s| s.measurement.digest == claim.raw_sha256)
            .map(|s| s.specimen_id.clone())
            .collect();
        if specimens.is_empty() {
            return Err("CALIBRATION_RAW_NOT_IN_DATASET".into());
        }
        let process = canonical(&revision.study.process_profile)?;
        let profile = AnalysisProfile {
            schema_version: 1,
            material_card: revision
                .study
                .material_card
                .clone()
                .ok_or("MATERIAL_MISSING")?,
            material_to_part,
            process_sha256: digest(&process),
            calibration: Some(CalibrationProvenance {
                process_sha256: dataset.process.digest.clone(),
                raw_sha256: claim.raw_sha256.clone(),
                temperature_min_k: claim.temperature_min_k,
                temperature_max_k: claim.temperature_max_k,
                max_load_duration_s: claim.max_load_duration_s,
                inferred_constants: claim.inferred_constants.clone(),
                review_id: None,
            }),
        };
        let raw = self.store.read(&claim.raw_sha256)?;
        let mut assessment = profile.assess(
            &process,
            Some(&raw),
            revision.study.service_temperature_k,
            revision.study.load_duration_s,
        )?;
        let measurement_context = selected_measurement_context(&dataset, claim)?;
        if measurement_context["temperature_counts"]["outside_caller_claim"]
            .as_u64()
            .unwrap_or(0)
            > 0
        {
            assessment
                .reasons
                .push("caller_claim_excludes_reported_test_temperature".into());
        }
        if measurement_context["raw_digest_shared_by_multiple_specimens"] == true {
            assessment
                .reasons
                .push("selected_raw_digest_has_multiple_specimen_records".into());
        }
        for reason in &mut assessment.reasons {
            if reason == "conditions_outside_recorded_envelope" {
                *reason = "conditions_outside_caller_claimed_envelope".into();
            }
        }
        let material_card_sha256 = digest(&canonical(&profile.material_card)?);
        Ok(
            json!({"schema_version":1,"project_id":project,"revision_id":revision_id,"dataset_id":dataset_id,"dataset_sha256":descriptor.digest,"material_card_sha256":material_card_sha256,"process_sha256":profile.process_sha256,"raw_sha256":claim.raw_sha256,"specimen_ids":specimens,"measurement_context":measurement_context,"material_to_part":material_to_part,"service_conditions":{"temperature_k":revision.study.service_temperature_k,"load_duration_s":revision.study.load_duration_s},"claimed_envelope":claim,"assessment":assessment,"envelope_basis":"caller_claim_not_verified_or_derived","measurement_provenance":"unverified","analysis_available":false,"admitted":false,"status":"claim_screen_only"}),
        )
    }
    /// Stage exact raw files, then atomically publish their project references
    /// and immutable dataset record. A failure may leave unreferenced blobs.
    pub fn calibration_register(
        &self,
        project: &str,
        revision: &str,
        dataset: &CalibrationDataset,
        raw: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Value> {
        let r = self.revision(project, revision)?;
        self.check_inputs(&r)?;
        let process = canonical(&r.study.process_profile)?;
        if dataset.process.digest != digest(&process) {
            return Err("CALIBRATION_PROCESS_REVISION_MISMATCH".into());
        }
        let receipt =
            gendesign_artifacts::calibration_dataset::stage(&self.store, dataset, &process, raw)?;
        let mut arts: Vec<Artifact> =
            serde_json::from_value(receipt["artifacts"].clone()).map_err(err)?;
        arts.push(serde_json::from_value(receipt["dataset"].clone()).map_err(err)?);
        let record = json!({"schema_version":1,"dataset_id":dataset.dataset_id,"revision_id":revision,"calibration_ready":false,"status":"recorded_unverified","receipt":receipt});
        let bytes = canonical(&record)?;
        let record_digest = digest(&bytes);
        let text = String::from_utf8(bytes).map_err(err)?;
        let mut db = self.db()?;
        let tx = db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(err)?;
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM calibration_datasets WHERE id=?1)",
                params![dataset.dataset_id],
                |row| row.get(0),
            )
            .map_err(err)?;
        if exists {
            return Err("CALIBRATION_DATASET_EXISTS".into());
        }
        tx.execute("INSERT INTO calibration_datasets(id,project,revision,data,digest,created) VALUES(?1,?2,?3,?4,?5,?6)",params![dataset.dataset_id,project,revision,text,record_digest,now()]).map_err(err)?;
        for a in arts {
            tx.execute(
                "INSERT OR IGNORE INTO refs VALUES(?1,?2)",
                params![project, a.digest],
            )
            .map_err(err)?;
        }
        tx.commit().map_err(err)?;
        Ok(record)
    }
    /// Read a project-owned dataset and verify all referenced immutable bytes.
    pub fn calibration_record(&self, project: &str, dataset_id: &str) -> Result<Value> {
        let row: Option<(String, String, String)> = self
            .db()?
            .query_row(
                "SELECT revision,data,digest FROM calibration_datasets WHERE project=?1 AND id=?2",
                params![project, dataset_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(err)?;
        let (revision, text, expected) = row.ok_or("CALIBRATION_DATASET_NOT_FOUND")?;
        if digest(text.as_bytes()) != expected {
            return Err("CALIBRATION_RECORD_CORRUPT".into());
        }
        let value: Value = serde_json::from_str(&text).map_err(err)?;
        if value["dataset_id"] != dataset_id
            || value["revision_id"] != revision
            || value["status"] != "recorded_unverified"
            || value["calibration_ready"] != false
        {
            return Err("CALIBRATION_RECORD_INVALID".into());
        }
        let r = self.revision(project, &revision)?;
        self.check_inputs(&r)?;
        let descriptor: Artifact =
            serde_json::from_value(value["receipt"]["dataset"].clone()).map_err(err)?;
        let bytes = self.store.read(&descriptor.digest)?;
        if bytes.len() as u64 != descriptor.bytes {
            return Err("CALIBRATION_RECORD_CORRUPT".into());
        }
        let dataset: CalibrationDataset = serde_json::from_slice(&bytes).map_err(err)?;
        dataset.validate()?;
        if descriptor.role != "calibration_dataset"
            || descriptor.media_type != "application/json"
            || canonical(&dataset)? != bytes
            || value["receipt"]["status"] != "staged_unpublished_unverified"
            || value["receipt"]["calibration_ready"] != false
        {
            return Err("CALIBRATION_RECORD_INVALID".into());
        }
        let mut verified_raw = std::collections::BTreeSet::new();
        for specimen in &dataset.specimens {
            if verified_raw.insert(&specimen.measurement.digest) {
                specimen.check_measurement(&self.store.read(&specimen.measurement.digest)?)?;
            }
        }
        for stream in &dataset.additional_streams {
            stream.check_measurement(&self.store.read(&stream.measurement.digest)?)?;
        }
        if dataset.dataset_id != dataset_id
            || dataset.process.digest != digest(&canonical(&r.study.process_profile)?)
        {
            return Err("CALIBRATION_RECORD_INVALID".into());
        }
        let mut artifacts: Vec<Artifact> =
            serde_json::from_value(value["receipt"]["artifacts"].clone()).map_err(err)?;
        let expected_raw: std::collections::BTreeSet<_> = dataset
            .specimens
            .iter()
            .map(|s| s.measurement.digest.as_str())
            .chain(
                dataset
                    .additional_streams
                    .iter()
                    .map(|s| s.measurement.digest.as_str()),
            )
            .collect();
        let actual_raw: std::collections::BTreeSet<_> = artifacts
            .iter()
            .filter(|a| a.role == "raw_measurements")
            .map(|a| a.digest.as_str())
            .collect();
        let process: Vec<_> = artifacts
            .iter()
            .filter(|a| a.role == "process_profile")
            .collect();
        if expected_raw != actual_raw
            || artifacts.len() != expected_raw.len() + dataset.supporting_documents.len() + 1
            || process.len() != 1
            || process[0].digest != dataset.process.digest
            || process[0].bytes != dataset.process.bytes
        {
            return Err("CALIBRATION_RECORD_INVALID".into());
        }
        for document in &dataset.supporting_documents {
            if artifacts
                .iter()
                .filter(|a| {
                    a.role == document.role
                        && a.digest == document.digest
                        && a.bytes == document.bytes
                        && a.media_type == document.media_type
                })
                .count()
                != 1
            {
                return Err("CALIBRATION_RECORD_INVALID".into());
            }
        }
        if dataset.mapping_scheme.is_some() {
            let mut documents = BTreeMap::new();
            for document in &dataset.supporting_documents {
                documents.insert(document.digest.clone(), self.store.read(&document.digest)?);
            }
            if !gendesign_artifacts::calibration_dataset::validate_mapping(&dataset, &documents)?
                || value["receipt"]["mapping_consistency_checked"] != true
            {
                return Err("CALIBRATION_RECORD_INVALID".into());
            }
        }
        artifacts.push(descriptor);
        for a in artifacts {
            let visible: bool = self
                .db()?
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM refs WHERE project=?1 AND digest=?2)",
                    params![project, a.digest],
                    |row| row.get(0),
                )
                .map_err(err)?;
            if !visible || self.store.read(&a.digest)?.len() as u64 != a.bytes {
                return Err("CALIBRATION_RECORD_CORRUPT".into());
            }
        }
        Ok(value)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod measurement_context_tests {
    use super::*;
    use gendesign_contracts::id;
    #[test]
    fn preserves_shared_file_and_unknown_and_conflicting_temperatures() {
        let process = digest(b"process");
        let raw = digest(b"measurement");
        let specimen = |temperature: Option<f64>| {
            json!({"schema_version":1,"specimen_id":id(),"process_sha256":process,
            "measurement":{"digest":raw,"role":"raw_measurements","media_type":"text/csv","bytes":11},
            "origin":"converted_measurement_file","source_title":"test","test_method":"test",
            "test_temperature_k":temperature,"known_issues":["unresolved identity"]})
        };
        let dataset: CalibrationDataset = serde_json::from_value(json!({"schema_version":1,"dataset_id":id(),
            "process":{"digest":process,"role":"process_profile","media_type":"application/json","bytes":7},
            "specimens":[specimen(Some(293.15)),specimen(None),specimen(Some(310.))]})).unwrap();
        dataset.validate().unwrap();
        let claim = ClaimedCalibrationEnvelope {
            raw_sha256: raw,
            temperature_min_k: 290.,
            temperature_max_k: 300.,
            max_load_duration_s: 1.,
            inferred_constants: vec![],
        };
        let result = selected_measurement_context(&dataset, &claim).unwrap();
        assert_eq!(result["raw_digest_shared_by_multiple_specimens"], true);
        assert_eq!(
            result["temperature_counts"],
            json!({"inside_caller_claim":1,"outside_caller_claim":1,"unknown":1})
        );
        assert_eq!(
            result["specimens"][1]["temperature_vs_caller_claim"],
            "unknown"
        );
        assert_eq!(
            result["specimens"][0]["known_issues"][0],
            "unresolved identity"
        );
        let mut wrong = claim;
        wrong.raw_sha256 = digest(b"other");
        assert!(selected_measurement_context(&dataset, &wrong).is_err());
    }
    #[test]
    fn reports_only_streams_for_selected_specimens() {
        let process = digest(b"process");
        let primary = digest(b"primary");
        let other = digest(b"other");
        let stream = digest(b"optical");
        let selected = id();
        let unrelated = id();
        let make_specimen = |id: &str, hash: &str| json!({"schema_version":1,"specimen_id":id,"process_sha256":process,"measurement":{"digest":hash,"role":"raw_measurements","media_type":"text/csv","bytes":7},"origin":"converted_measurement_file","source_title":"synthetic","test_method":"test","known_issues":[]});
        let dataset:CalibrationDataset=serde_json::from_value(json!({"schema_version":3,"dataset_id":id(),"process":{"digest":process,"role":"process_profile","media_type":"application/json","bytes":7},"specimens":[make_specimen(&selected,&primary),make_specimen(&unrelated,&other)],"additional_streams":[{"specimen_id":selected,"channel":"optical_strain","measurement":{"digest":stream,"role":"raw_measurements","media_type":"text/csv","bytes":7},"origin":"converted_measurement_file","original_sha256":null},{"specimen_id":unrelated,"channel":"not_selected","measurement":{"digest":other,"role":"raw_measurements","media_type":"text/csv","bytes":7},"origin":"converted_measurement_file","original_sha256":null}]})).unwrap();
        dataset.validate().unwrap();
        let claim = ClaimedCalibrationEnvelope {
            raw_sha256: primary,
            temperature_min_k: 290.,
            temperature_max_k: 300.,
            max_load_duration_s: 1.,
            inferred_constants: vec![],
        };
        let result = selected_measurement_context(&dataset, &claim).unwrap();
        assert_eq!(result["selected_specimen_count"], 1);
        let selected_streams = result["specimens"][0]["additional_streams"]
            .as_array()
            .unwrap();
        assert_eq!(selected_streams.len(), 1);
        assert_eq!(selected_streams[0]["channel"], "optical_strain");
        assert_eq!(selected_streams[0]["sha256"], stream);
        assert_eq!(selected_streams[0]["origin"], "converted_measurement_file");
    }
}
