//! Build a calibration registration request from an explicit manifest and raw files.
use gendesign_contracts::{Request, calibration::CalibrationDataset, canonical, valid_id};
use std::{collections::BTreeMap, fs, io::Read, path::Path};

pub fn registration(
    project: &str,
    revision: &str,
    manifest: &Path,
    raw_dir: &Path,
) -> Result<Request, String> {
    if !valid_id(project) || !valid_id(revision) {
        return Err("CALIBRATION_PROJECT_OR_REVISION_INVALID".into());
    }
    let mut metadata = Vec::new();
    fs::File::open(manifest)
        .map_err(|e| e.to_string())?
        .take(2 * 1024 * 1024 + 1)
        .read_to_end(&mut metadata)
        .map_err(|e| e.to_string())?;
    if metadata.len() > 2 * 1024 * 1024 {
        return Err("CALIBRATION_DATASET_METADATA_LIMIT".into());
    }
    let dataset: CalibrationDataset =
        serde_json::from_slice(&metadata).map_err(|e| e.to_string())?;
    dataset.validate()?;
    // Count the canonical JSON representation before allocating its expanded byte arrays.
    // Dataset validation guarantees each key is a lowercase 64-character digest.
    let empty = Request::CalibrationRegister {
        project_id: project.into(),
        revision_id: revision.into(),
        dataset: Box::new(dataset.clone()),
        raw: BTreeMap::new(),
    };
    let mut encoded_size = canonical(&empty)?.len();
    let mut raw = BTreeMap::new();
    for specimen in &dataset.specimens {
        let hash = &specimen.measurement.digest;
        if !raw.contains_key(hash) {
            let mut bytes = Vec::new();
            fs::File::open(raw_dir.join(hash))
                .map_err(|e| format!("CALIBRATION_RAW_READ {hash}: {e}"))?
                .take(gendesign_contracts::MAX_ARTIFACT as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            specimen.check_measurement(&bytes)?;
            encoded_size = encoded_size
                .checked_add(encoded_entry_size(&bytes))
                .and_then(|n| n.checked_add(usize::from(!raw.is_empty())))
                .ok_or("REQUEST_LIMIT")?;
            if encoded_size > gendesign_contracts::MAX_REQUEST {
                return Err("REQUEST_LIMIT".into());
            }
            raw.insert(hash.clone(), bytes);
        }
    }
    for stream in &dataset.additional_streams {
        let hash = &stream.measurement.digest;
        if !raw.contains_key(hash) {
            let mut bytes = Vec::new();
            fs::File::open(raw_dir.join(hash))
                .map_err(|e| format!("CALIBRATION_RAW_READ {hash}: {e}"))?
                .take(gendesign_contracts::MAX_ARTIFACT as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            stream.check_measurement(&bytes)?;
            encoded_size = encoded_size
                .checked_add(encoded_entry_size(&bytes))
                .and_then(|n| n.checked_add(usize::from(!raw.is_empty())))
                .ok_or("REQUEST_LIMIT")?;
            if encoded_size > gendesign_contracts::MAX_REQUEST {
                return Err("REQUEST_LIMIT".into());
            }
            raw.insert(hash.clone(), bytes);
        }
    }
    for document in &dataset.supporting_documents {
        let mut bytes = Vec::new();
        fs::File::open(raw_dir.join(&document.digest))
            .map_err(|e| format!("CALIBRATION_DOCUMENT_READ {}: {e}", document.digest))?
            .take(2 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 != document.bytes
            || gendesign_contracts::digest(&bytes) != document.digest
        {
            return Err("CALIBRATION_DOCUMENT_DIGEST_MISMATCH".into());
        }
        encoded_size = encoded_size
            .checked_add(encoded_entry_size(&bytes))
            .and_then(|n| n.checked_add(usize::from(!raw.is_empty())))
            .ok_or("REQUEST_LIMIT")?;
        if encoded_size > gendesign_contracts::MAX_REQUEST {
            return Err("REQUEST_LIMIT".into());
        }
        raw.insert(document.digest.clone(), bytes);
    }
    gendesign_artifacts::calibration_dataset::validate_mapping(&dataset, &raw)?;
    gendesign_artifacts::calibration_dataset::validate_reference_provenance(&dataset, &raw)?;
    Ok(Request::CalibrationRegister {
        project_id: project.into(),
        revision_id: revision.into(),
        dataset: Box::new(dataset),
        raw,
    })
}

// A JSON object entry is a quoted 64-byte hash, colon, and array brackets;
// each raw byte is represented as one to three decimal digits plus separators.
fn encoded_entry_size(bytes: &[u8]) -> usize {
    69 + bytes.len().saturating_sub(1)
        + bytes
            .iter()
            .map(|x| {
                if *x < 10 {
                    1
                } else if *x < 100 {
                    2
                } else {
                    3
                }
            })
            .sum::<usize>()
}

fn compare_draft_card(
    draft: &gendesign_contracts::material_evidence::MaterialEvidenceDraft,
    revision: Option<&gendesign_contracts::Revision>,
) -> Result<serde_json::Value, String> {
    use gendesign_contracts::material_evidence::ElasticConstant as C;
    let Some(revision) = revision else {
        return Ok(serde_json::json!({"status":"revision_unavailable"}));
    };
    let Some(card) = revision.study.material_card.as_ref() else {
        return Ok(serde_json::json!({"status":"captured_material_missing"}));
    };
    let card_hash = gendesign_contracts::digest(&canonical(card)?);
    let process = canonical(&revision.study.process_profile)?;
    let profile = gendesign_analysis::profile::AnalysisProfile {
        schema_version: 1,
        material_card: card.clone(),
        material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        process_sha256: gendesign_contracts::digest(&process),
        calibration: None,
    };
    let assessment = match profile.assess(
        &process,
        None,
        revision.study.service_temperature_k,
        revision.study.load_duration_s,
    ) {
        Ok(a) => a,
        Err(e) => {
            return Ok(
                serde_json::json!({"status":"captured_material_not_comparable","captured_material_sha256":card_hash,"reason":e}),
            );
        }
    };
    let m = assessment.material;
    let captured = [
        (C::E1, m.young_moduli_pa[0]),
        (C::E2, m.young_moduli_pa[1]),
        (C::E3, m.young_moduli_pa[2]),
        (C::G12, m.shear_moduli_pa[0]),
        (C::G23, m.shear_moduli_pa[1]),
        (C::G31, m.shear_moduli_pa[2]),
        (C::Nu12, m.poisson_ratios[0]),
        (C::Nu23, m.poisson_ratios[1]),
        (C::Nu31, m.poisson_ratios[2]),
    ];
    let mut matched = Vec::new();
    let mut differences = Vec::new();
    let mut missing = Vec::new();
    for (constant, expected) in captured {
        let claim = draft
            .constants
            .iter()
            .find(|c| c.constant == constant)
            .ok_or("MATERIAL_EVIDENCE_CONSTANT_SET_INVALID")?;
        let name = serde_json::to_value(constant).map_err(|e| e.to_string())?;
        match claim.value {
            None => missing.push(name),
            Some(value) if value == expected => matched.push(name),
            Some(value) => differences
                .push(serde_json::json!({"constant":name,"captured":expected,"draft":value})),
        }
    }
    let status = if !differences.is_empty() {
        "values_differ"
    } else if !missing.is_empty() {
        "incomplete"
    } else {
        "values_match"
    };
    Ok(
        serde_json::json!({"status":status,"captured_material_sha256":card_hash,"comparison":"exact_f64_values_after_captured_card_interpretation","matched":matched,"differences":differences,"unknown":missing,"limitations":["material axes and specimen orientations are not checked","matching values do not authenticate measurements or establish applicability","isotropic captured cards derive shear from Young modulus and Poisson ratio"]}),
    )
}

/// Check user-entered per-constant claims against an integrity-checked export.
/// Fit digests are references only and are not replayed by this operation.
pub fn check_material_claims(
    export: &std::path::Path,
    draft_path: &std::path::Path,
) -> Result<serde_json::Value, String> {
    use gendesign_contracts::material_evidence::{
        ConstantBasis, ElasticConstant, MaterialEvidenceDraft,
    };
    let checked = gendesign_artifacts::calibration_export::verify(export)?;
    let metadata = std::fs::symlink_metadata(draft_path).map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > 2 * 1024 * 1024 {
        return Err("MATERIAL_EVIDENCE_FILE_INVALID".into());
    }
    let bytes = std::fs::read(draft_path).map_err(|e| e.to_string())?;
    let draft: MaterialEvidenceDraft = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let manifest: serde_json::Value = serde_json::from_slice(
        &std::fs::read(export.join("manifest.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let dataset_hash = manifest["record"]["receipt"]["dataset"]["digest"]
        .as_str()
        .ok_or("CALIBRATION_EXPORT_DATASET_INVALID")?;
    if !gendesign_contracts::valid_digest(dataset_hash) {
        return Err("CALIBRATION_EXPORT_DATASET_INVALID".into());
    }
    let dataset_bytes =
        std::fs::read(export.join("blobs").join(dataset_hash)).map_err(|e| e.to_string())?;
    if gendesign_contracts::digest(&dataset_bytes) != dataset_hash {
        return Err("CALIBRATION_EXPORT_DATASET_INVALID".into());
    }
    let dataset: gendesign_contracts::calibration::CalibrationDataset =
        serde_json::from_slice(&dataset_bytes).map_err(|e| e.to_string())?;
    draft.validate(&dataset, dataset_hash)?;
    let mut measured = Vec::new();
    let mut inferred = Vec::new();
    let mut unknown = Vec::new();
    for c in &draft.constants {
        let name = serde_json::to_value(c.constant).map_err(|e| e.to_string())?;
        match c.basis {
            ConstantBasis::Measured { .. } => measured.push(name),
            ConstantBasis::Inferred { .. } => inferred.push(name),
            ConstantBasis::Unknown => unknown.push(name),
        }
    }
    let tensor_status = if unknown.is_empty() {
        let value = |key| {
            draft
                .constants
                .iter()
                .find(|c| c.constant == key)
                .and_then(|c| c.value)
                .ok_or("MATERIAL_EVIDENCE_CONSTANT_SET_INVALID".to_string())
        };
        let tensor = gendesign_analysis::OrthotropicElastic {
            young_moduli_pa: [
                value(ElasticConstant::E1)?,
                value(ElasticConstant::E2)?,
                value(ElasticConstant::E3)?,
            ],
            shear_moduli_pa: [
                value(ElasticConstant::G12)?,
                value(ElasticConstant::G23)?,
                value(ElasticConstant::G31)?,
            ],
            poisson_ratios: [
                value(ElasticConstant::Nu12)?,
                value(ElasticConstant::Nu23)?,
                value(ElasticConstant::Nu31)?,
            ],
            material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        };
        tensor.part_stiffness()?;
        "positive_definite_checked"
    } else {
        "incomplete_not_checked"
    };
    let revision = if manifest["schema_version"].as_u64().is_some_and(|v| v >= 2) {
        Some(
            serde_json::from_value::<gendesign_contracts::Revision>(manifest["revision"].clone())
                .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    let comparison = compare_draft_card(&draft, revision.as_ref())?;
    Ok(
        serde_json::json!({"status":"unverified_material_evidence_draft","analysis_admitted":false,"calibration_ready":false,"dataset_id":draft.dataset_id,"dataset_sha256":dataset_hash,"process_sha256":draft.process_sha256,"draft_sha256":gendesign_contracts::digest(&bytes),"revision_id":checked["revision_id"],"measured_claims":measured,"inferred_claims":inferred,"unknown_claims":unknown,"tensor_status":tensor_status,"captured_material_comparison":comparison,"limitations":["fit digests are claims; fit packages and computed values are not verified","measurements, specimen axes, origin and review are not authenticated","inferred values and test conditions require independent review","no service-envelope or physical applicability decision","integrity checks assume no concurrent changes"]}),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use gendesign_contracts::{digest, id};
    use serde_json::json;

    #[test]
    fn draft_comparison_reports_missing_matching_differing_and_invalid_card() {
        use gendesign_contracts::{
            Artifact, Objective, Revision, Study,
            material_evidence::{
                ConstantBasis, ConstantClaim, ElasticConstant as C, MaterialEvidenceDraft,
            },
        };
        let artifact = || Artifact {
            digest: "a".repeat(64),
            role: "fixture".into(),
            media_type: "application/json".into(),
            bytes: 1,
        };
        let card = json!({"schema_version":1,"family":"polymer","sources":[{"id":"s"}],"properties":[{"source_id":"s","data":{"kind":"elasticity","model":{"symmetry":"orthotropic","axes":"material123","young_moduli_pa":[2e9,2e9,2e9],"shear_moduli_pa":[0.8e9,0.8e9,0.8e9],"poisson_ratios":[0.25,0.25,0.25]}}}]});
        let mut revision = Revision {
            schema_version: 1,
            revision_id: id(),
            study: Study {
                schema_version: 1,
                project_id: id(),
                study_id: id(),
                title: "fixture".into(),
                regions: vec![],
                load_cases: vec![],
                process_profile: json!({}),
                material_card: Some(card),
                objective: Objective {
                    kind: "minimum_compliance".into(),
                    material_fraction: 0.5,
                },
                service_temperature_k: 293.15,
                load_duration_s: 1.,
                build_rotation: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                generation: None,
            },
            host_commit: "fixture".into(),
            source: artifact(),
            surface: artifact(),
            face_map: artifact(),
            geometry_fingerprint: "a".repeat(64),
            source_units: "millimeter".into(),
            source_to_analysis_scale: 0.001,
            analysis_units: "meter".into(),
        };
        let entries = [
            (C::E1, 2e9),
            (C::E2, 2e9),
            (C::E3, 2e9),
            (C::G12, 0.8e9),
            (C::G23, 0.8e9),
            (C::G31, 0.8e9),
            (C::Nu12, 0.25),
            (C::Nu23, 0.25),
            (C::Nu31, 0.25),
        ];
        let mut draft = MaterialEvidenceDraft {
            schema_version: 1,
            dataset_id: id(),
            dataset_sha256: "a".repeat(64),
            process_sha256: "b".repeat(64),
            constants: entries
                .into_iter()
                .map(|(constant, value)| ConstantClaim {
                    constant,
                    value: Some(value),
                    basis: ConstantBasis::Inferred {
                        rationale: "fixture".into(),
                    },
                })
                .collect(),
        };
        assert_eq!(
            compare_draft_card(&draft, Some(&revision)).unwrap()["status"],
            "values_match"
        );
        draft.constants[0].value = Some(3e9);
        assert_eq!(
            compare_draft_card(&draft, Some(&revision)).unwrap()["status"],
            "values_differ"
        );
        draft.constants[0].value = None;
        assert_eq!(
            compare_draft_card(&draft, Some(&revision)).unwrap()["status"],
            "incomplete"
        );
        revision.study.material_card = None;
        assert_eq!(
            compare_draft_card(&draft, Some(&revision)).unwrap()["status"],
            "captured_material_missing"
        );
        revision.study.material_card = Some(json!({}));
        assert_eq!(
            compare_draft_card(&draft, Some(&revision)).unwrap()["status"],
            "captured_material_not_comparable"
        );
        assert_eq!(
            compare_draft_card(&draft, None).unwrap()["status"],
            "revision_unavailable"
        );
    }

    #[test]
    fn reads_exact_files_and_rejects_changed_measurements() {
        let root = std::env::temp_dir().join(format!("gendesign-calibration-{}", id()));
        fs::create_dir(&root).unwrap();
        let bytes = b"instrument bytes\n";
        let hash = digest(bytes);
        let process = digest(b"{}");
        let specimen_id = id();
        let specimen = json!({"schema_version":1,"specimen_id":specimen_id,"process_sha256":process,
            "measurement":{"digest":hash,"role":"raw_measurements","media_type":"text/plain","bytes":bytes.len()},
            "origin":"original_instrument_file","original_sha256":hash,"source_title":"synthetic fixture","source_reference":null,"source_license":null,"test_method":"fixture",
            "dimensions_m":null,"mass_kg":null,"specimen_to_material":null,"specimen_age_s":null,"test_temperature_k":null,"relative_humidity_fraction":null,"strain_rate_per_s":null,"force_uncertainty_n":null,"displacement_uncertainty_m":null,"instrument_description":null,"conditioning_description":null,"known_issues":[]});
        let dataset = json!({"schema_version":1,"dataset_id":id(),"process":{"digest":process,"role":"process_profile","media_type":"application/json","bytes":2},"specimens":[specimen]});
        let manifest = root.join("dataset.json");
        fs::write(&manifest, serde_json::to_vec(&dataset).unwrap()).unwrap();
        fs::write(root.join(&hash), bytes).unwrap();
        let request = registration(&id(), &id(), &manifest, &root).unwrap();
        if let Request::CalibrationRegister {
            project_id,
            revision_id,
            dataset,
            raw,
        } = &request
        {
            let empty = Request::CalibrationRegister {
                project_id: project_id.clone(),
                revision_id: revision_id.clone(),
                dataset: dataset.clone(),
                raw: BTreeMap::new(),
            };
            let predicted = canonical(&empty).unwrap().len()
                + raw.values().map(|v| encoded_entry_size(v)).sum::<usize>()
                + raw.len().saturating_sub(1);
            assert_eq!(predicted, canonical(&request).unwrap().len());
        }
        assert!(matches!(&request, Request::CalibrationRegister { .. }));
        if let Request::CalibrationRegister { raw, .. } = request {
            assert_eq!(raw[&hash], bytes);
        }
        fs::write(root.join(&hash), b"changed").unwrap();
        assert!(
            registration(&id(), &id(), &manifest, &root)
                .unwrap_err()
                .contains("DIGEST_MISMATCH")
        );
        assert!(registration("invalid", &id(), &manifest, &root).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
