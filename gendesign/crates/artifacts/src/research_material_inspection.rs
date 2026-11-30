//! Compare a frozen research tensor with a captured material card, without admission.
use crate::{Store, research_multicase_bundle};
use gendesign_analysis::{OrthotropicElastic, profile::AnalysisProfile};
use gendesign_contracts::{Revision, canonical, digest};
use serde_json::{Value, json};
use std::path::Path;

/// Express explicitly supplied material axes in the captured build frame.
/// Equal frames do not establish the physical raster or specimen axes.
fn frame_comparison(revision: &Revision, material: &OrthotropicElastic) -> Result<Value, String> {
    revision.study.validate()?;
    material.part_stiffness()?;
    let build = revision.study.build_rotation;
    let material_frame = material.material_to_part;
    let relative: [[f64; 3]; 3] = std::array::from_fn(|i| {
        std::array::from_fn(|j| (0..3).map(|k| build[k][i] * material_frame[k][j]).sum())
    });
    if relative.iter().flatten().any(|x| !x.is_finite()) {
        return Err("RESEARCH_MATERIAL_FRAME_INVALID".into());
    }
    let max_difference = relative
        .iter()
        .enumerate()
        .flat_map(|(i, row)| {
            row.iter()
                .enumerate()
                .map(move |(j, v)| (v - if i == j { 1.0 } else { 0.0 }).abs())
        })
        .fold(0.0_f64, f64::max);
    Ok(
        json!({"build_to_part":build,"material_to_part":material_frame,"material_to_build":relative,"identity_max_abs_difference":max_difference,"aligned_within_1e_minus_8":max_difference<=1e-8,"status":"supplied_frame_comparison_only","limitations":["comparison does not verify raster, material axes, or specimen orientation","alignment tolerance is a numerical diagnostic, not an applicability criterion"]}),
    )
}

pub fn compare_captured_material(
    revision: &Revision,
    material: &OrthotropicElastic,
) -> Result<Value, String> {
    material.part_stiffness()?;
    let Some(card) = revision.study.material_card.as_ref() else {
        return Ok(
            json!({"status":"captured_material_missing","captured_material_sha256":null,"differences":[],"assessment":null}),
        );
    };
    let card_sha = digest(&canonical(card)?);
    let process = canonical(&revision.study.process_profile)?;
    let profile = AnalysisProfile {
        schema_version: 1,
        material_card: card.clone(),
        material_to_part: material.material_to_part,
        process_sha256: digest(&process),
        calibration: None,
    };
    let assessment = match profile.assess(
        &process,
        None,
        revision.study.service_temperature_k,
        revision.study.load_duration_s,
    ) {
        Ok(v) => v,
        Err(e) => {
            return Ok(
                json!({"status":"captured_material_not_comparable","captured_material_sha256":card_sha,"reason":e,"differences":[],"assessment":null}),
            );
        }
    };
    let expected = &assessment.material;
    let mut differences = Vec::new();
    for (field, a, b) in [
        (
            "young_moduli_pa",
            expected.young_moduli_pa,
            material.young_moduli_pa,
        ),
        (
            "shear_moduli_pa",
            expected.shear_moduli_pa,
            material.shear_moduli_pa,
        ),
        (
            "poisson_ratios",
            expected.poisson_ratios,
            material.poisson_ratios,
        ),
    ] {
        for i in 0..3 {
            if a[i] != b[i] {
                differences.push(json!({"field":field,"index":i,"captured":a[i],"research":b[i]}));
            }
        }
    }
    let status = if differences.is_empty() {
        "tensor_values_match"
    } else {
        "tensor_values_differ"
    };
    Ok(
        json!({"status":status,"captured_material_sha256":card_sha,"comparison":"exact_f64_values_after_captured_card_interpretation","differences":differences,"assessment":assessment}),
    )
}
/// Verify a retained bundle and compare its explicit material to its captured card.
/// This does not authenticate the bundle or qualify physical applicability.
pub fn inspect(root: &Path) -> Result<Value, String> {
    let manifest = research_multicase_bundle::verify_bundle(root)?;
    let revision: Revision =
        serde_json::from_value(manifest["revision"].clone()).map_err(|e| e.to_string())?;
    let input_hash = manifest["base_input_sha256"]
        .as_str()
        .ok_or("RESEARCH_INPUT_MISSING")?;
    let store = Store::open(&root.join("blobs"))?;
    let input: Value =
        serde_json::from_slice(&store.read(input_hash)?).map_err(|e| e.to_string())?;
    let material: OrthotropicElastic =
        serde_json::from_value(input["study"]["material"].clone()).map_err(|e| e.to_string())?;
    let result = compare_captured_material(&revision, &material)?;
    let frames = frame_comparison(&revision, &material)?;
    Ok(
        json!({"schema_version":1,"revision_id":revision.revision_id,"input_sha256":input_hash,"process_sha256":digest(&canonical(&revision.study.process_profile)?),"research_material_sha256":digest(&canonical(&material)?),"material_comparison":result,"frame_comparison":frames,"analysis_admitted":false,"qualification":"research_only_unqualified","limitations":["bundle identities are integrity checked, not authenticated","frame comparison uses explicitly supplied rotations and does not verify physical axes","matching tensors do not establish calibration, specimen provenance or physical applicability","captured isotropic cards derive shear from Young modulus and Poisson ratio","bundle verification assumes no concurrent modification"]}),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use gendesign_contracts::{Artifact, Objective, Study, id};
    fn revision(card: Option<Value>) -> Revision {
        let artifact = || Artifact {
            digest: "a".repeat(64),
            role: "fixture".into(),
            media_type: "application/json".into(),
            bytes: 1,
        };
        Revision {
            schema_version: 1,
            revision_id: id(),
            study: Study {
                schema_version: 1,
                project_id: id(),
                study_id: id(),
                title: "fixture".into(),
                regions: vec![],
                load_cases: vec![],
                process_profile: json!({"schema_version":1}),
                material_card: card,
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
        }
    }
    #[test]
    fn orthotropic_values_are_compared_and_invalid_cards_remain_unresolved() {
        let card = json!({"schema_version":1,"family":"polymer","sources":[{"id":"fixture"}],"properties":[{"source_id":"fixture","data":{"kind":"elasticity","model":{"symmetry":"orthotropic","axes":"material123","young_moduli_pa":[10e9,5e9,3e9],"shear_moduli_pa":[2e9,1.2e9,1.5e9],"poisson_ratios":[0.2,0.15,0.1]}}}]});
        let material = OrthotropicElastic {
            young_moduli_pa: [10e9, 5e9, 3e9],
            shear_moduli_pa: [2e9, 1.2e9, 1.5e9],
            poisson_ratios: [0.2, 0.15, 0.1],
            material_to_part: [[0., -1., 0.], [1., 0., 0.], [0., 0., 1.]],
        };
        assert_eq!(
            compare_captured_material(&revision(Some(card.clone())), &material).unwrap()["status"],
            "tensor_values_match"
        );
        let mut changed = material.clone();
        changed.poisson_ratios[1] = 0.16;
        let result = compare_captured_material(&revision(Some(card)), &changed).unwrap();
        assert_eq!(result["status"], "tensor_values_differ");
        assert_eq!(result["differences"][0]["field"], "poisson_ratios");
        assert_eq!(
            compare_captured_material(&revision(Some(json!({}))), &material).unwrap()["status"],
            "captured_material_not_comparable"
        );
        assert_eq!(
            compare_captured_material(&revision(None), &material).unwrap()["status"],
            "captured_material_missing"
        );
        changed.material_to_part[0][0] = 2.;
        assert!(compare_captured_material(&revision(None), &changed).is_err());
    }
    #[test]
    fn material_frame_is_expressed_in_captured_build_coordinates() {
        let mut r = revision(None);
        r.study.build_rotation = [[0., -1., 0.], [1., 0., 0.], [0., 0., 1.]];
        let mut material = OrthotropicElastic {
            young_moduli_pa: [2e9; 3],
            shear_moduli_pa: [0.8e9; 3],
            poisson_ratios: [0.25; 3],
            material_to_part: r.study.build_rotation,
        };
        let aligned = frame_comparison(&r, &material).unwrap();
        assert_eq!(
            aligned["material_to_build"],
            json!([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]])
        );
        assert_eq!(aligned["aligned_within_1e_minus_8"], true);
        material.material_to_part = [[1., 0., 0.], [0., 0., -1.], [0., 1., 0.]];
        let rotated = frame_comparison(&r, &material).unwrap();
        assert_eq!(
            rotated["material_to_build"],
            json!([[0., 0., -1.], [-1., 0., 0.], [0., 1., 0.]])
        );
        assert_eq!(rotated["aligned_within_1e_minus_8"], false);
        r.study.build_rotation[0][0] = 2.;
        assert!(frame_comparison(&r, &material).is_err());
    }
}
