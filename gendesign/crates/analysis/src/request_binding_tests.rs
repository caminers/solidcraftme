#![allow(clippy::unwrap_used)]
use super::*;
use crate::{
    fem::{Constraint, HexMesh, NodalForce},
    multicase::NamedHexCase,
    profile::CalibrationProvenance,
};
use gendesign_contracts::{
    Artifact,
    analysis_contract::{AnalysisCaseBinding, AnalysisPurpose, OperatingConditions, Solver},
};
use serde_json::json;

fn descriptor(bytes: &[u8], role: &str) -> Artifact {
    Artifact {
        digest: digest(bytes),
        bytes: bytes.len() as u64,
        role: role.into(),
        media_type: "application/json".into(),
    }
}
fn fixture() -> (AnalysisRequest, Revision, HexStudy, AnalysisProfile) {
    let revision: Revision = serde_json::from_value(json!({
        "schema_version":1,"revision_id":gendesign_contracts::id(),"host_commit":"a".repeat(40),
        "study":{"schema_version":1,"project_id":gendesign_contracts::id(),"study_id":gendesign_contracts::id(),"title":"synthetic binding fixture",
        "regions":[{"name":"load","body":"body","face":"top","role":"load"},{"name":"support","body":"body","face":"bottom","role":"support"}],
        "load_cases":[{"name":"load","region":"load","force_n":[0,-10,0],"fixed_dofs":[false,false,false]},
        {"name":"support","region":"support","force_n":[0,0,0],"fixed_dofs":[true,true,true]}],
        "process_profile":{"schema_version":1,"synthetic":true},
        "material_card":{"schema_version":1,"family":"other","sources":[{"id":"synthetic"}],
        "properties":[{"source_id":"synthetic","data":{"kind":"elasticity","model":{"symmetry":"isotropic","young_modulus_pa":2e9,"poisson_ratio":0.25}}}]},
        "objective":{"kind":"minimum_compliance","material_fraction":0.5},"service_temperature_k":293.15,"load_duration_s":1,
        "build_rotation":[[1,0,0],[0,1,0],[0,0,1]]},
        "source":{"digest":"b".repeat(64),"bytes":1,"role":"source_cad","media_type":"application/vnd.solidcraft+json"},
        "surface":{"digest":"c".repeat(64),"bytes":1,"role":"engineering_surface","media_type":"model/3mf"},
        "face_map":{"digest":"d".repeat(64),"bytes":1,"role":"region_map","media_type":"application/json"},
        "geometry_fingerprint":"e".repeat(64),"source_units":"meter","source_to_analysis_scale":1,
        "analysis_units":"m,kg,s,N,Pa,K; right-handed Z-up"
    })).unwrap();
    let profile = AnalysisProfile {
        schema_version: 1,
        material_card: revision.study.material_card.clone().unwrap(),
        material_to_part: revision.study.build_rotation,
        process_sha256: digest(&canonical(&revision.study.process_profile).unwrap()),
        calibration: None,
    };
    let material = profile
        .assess(
            &canonical(&revision.study.process_profile).unwrap(),
            None,
            293.15,
            1.,
        )
        .unwrap()
        .material;
    let study = HexStudy {
        schema_version: 1,
        mesh: HexMesh {
            nodes_m: vec![
                [0., 0., 0.],
                [1., 0., 0.],
                [1., 1., 0.],
                [0., 1., 0.],
                [0., 0., 1.],
                [1., 0., 1.],
                [1., 1., 1.],
                [0., 1., 1.],
            ],
            cells: vec![[0, 1, 2, 3, 4, 5, 6, 7]],
        },
        material,
        cases: ["first", "second"]
            .into_iter()
            .map(|name| NamedHexCase {
                name: name.into(),
                constraints: (0..4)
                    .flat_map(|node| {
                        (0..3).map(move |axis| Constraint {
                            node,
                            axis,
                            displacement_m: 0.,
                        })
                    })
                    .collect(),
                forces: (4..8)
                    .map(|node| NodalForce {
                        node,
                        force_n: [0., -2.5, 0.],
                    })
                    .collect(),
            })
            .collect(),
    };
    let request = AnalysisRequest {
        schema_version: 1,
        request_id: gendesign_contracts::id(),
        project_id: revision.study.project_id.clone(),
        study_id: revision.study.study_id.clone(),
        revision_id: revision.revision_id.clone(),
        revision_sha256: digest(&canonical(&revision).unwrap()),
        process_sha256: profile.process_sha256.clone(),
        solver: Solver::RustHex8V1,
        purpose: AnalysisPurpose::NumericalVerification,
        input: descriptor(&canonical(&study).unwrap(), "analysis_input"),
        material_profile: descriptor(&canonical(&profile).unwrap(), "analysis_material_profile"),
        mesh_sha256: digest(&serde_json::to_vec(&study.mesh).unwrap()),
        material_to_part: profile.material_to_part,
        cases: study
            .cases
            .iter()
            .map(|c| AnalysisCaseBinding {
                name: c.name.clone(),
                load_case_name: "load".into(),
                support_case_name: "support".into(),
            })
            .collect(),
        conditions: OperatingConditions {
            schema_version: 1,
            temperature_k: 293.15,
            load_duration_s: 1.,
            strain_rate_per_s: None,
            relative_humidity_fraction: None,
        },
        geometry_evidence: None,
        material_evidence: None,
        boundary_evidence: None,
        native_refinement: None,
    };
    (request, revision, study, profile)
}
fn check(
    request: &AnalysisRequest,
    revision: &Revision,
    study: &HexStudy,
    profile: &AnalysisProfile,
) -> Result<InputBindingReport, String> {
    inspect(request, revision, &canonical(study)?, &canonical(profile)?)
}
fn rehash(request: &mut AnalysisRequest, study: &HexStudy, profile: &AnalysisProfile) {
    request.input = descriptor(&canonical(study).unwrap(), "analysis_input");
    request.material_profile =
        descriptor(&canonical(profile).unwrap(), "analysis_material_profile");
}

#[test]
fn isotropic_binding_is_exact_and_does_not_admit() {
    let (request, revision, study, profile) = fixture();
    let report = check(&request, &revision, &study, &profile).unwrap();
    assert!(!report.analysis_admitted);
    assert_eq!(report.qualification, "not_evaluated");
    assert_eq!(report.case_names, vec!["first", "second"]);
    assert_eq!(report.calibration_applicability, "provisional");
    assert!(
        report
            .material_limitations
            .iter()
            .any(|s| s == "calibration_not_supplied")
    );
}
#[test]
fn rotated_orthotropic_material_binds_all_parameters_and_axes() {
    let (mut request, mut revision, mut study, mut profile) = fixture();
    profile.material_card["properties"][0]["data"]["model"] = json!({"symmetry":"orthotropic","axes":"material123","young_moduli_pa":[2e9,1.5e9,1e9],"shear_moduli_pa":[7e8,5e8,6e8],"poisson_ratios":[0.2,0.15,0.1]});
    profile.material_to_part = [[0., -1., 0.], [1., 0., 0.], [0., 0., 1.]];
    revision.study.material_card = Some(profile.material_card.clone());
    request.revision_sha256 = digest(&canonical(&revision).unwrap());
    request.material_to_part = profile.material_to_part;
    study.material = profile
        .assess(
            &canonical(&revision.study.process_profile).unwrap(),
            None,
            293.15,
            1.,
        )
        .unwrap()
        .material;
    rehash(&mut request, &study, &profile);
    check(&request, &revision, &study, &profile).unwrap();
    for i in 0..4 {
        let mut bad = study.clone();
        match i {
            0 => bad.material.young_moduli_pa[1] *= 1.01,
            1 => bad.material.shear_moduli_pa[2] *= 1.01,
            2 => bad.material.poisson_ratios[0] += 0.01,
            _ => bad.material.material_to_part = revision.study.build_rotation,
        }
        rehash(&mut request, &bad, &profile);
        assert_eq!(
            check(&request, &revision, &bad, &profile).unwrap_err(),
            "ANALYSIS_INPUT_MATERIAL_MISMATCH"
        );
    }
}
#[test]
fn stale_artifact_bytes_lengths_roles_and_duplicate_generic_keys_are_refused() {
    let (request, revision, study, profile) = fixture();
    let input = canonical(&study).unwrap();
    let bytes = canonical(&profile).unwrap();
    let mut modified = input.clone();
    modified.push(b' ');
    assert!(inspect(&request, &revision, &modified, &bytes).is_err());
    for i in 0..3 {
        let mut bad = request.clone();
        match i {
            0 => bad.input.bytes += 1,
            1 => bad.material_profile.digest = "f".repeat(64),
            _ => bad.input.role = "research_study_input".into(),
        }
        assert!(inspect(&bad, &revision, &input, &bytes).is_err());
    }
    let duplicate = String::from_utf8(bytes).unwrap().replace(
        "\"family\":\"other\"",
        "\"family\":\"other\",\"family\":\"other\"",
    );
    let mut bad = request;
    bad.material_profile = descriptor(duplicate.as_bytes(), "analysis_material_profile");
    assert!(
        inspect(&bad, &revision, &input, duplicate.as_bytes())
            .unwrap_err()
            .contains("ANALYSIS_JSON_DUPLICATE_KEY")
    );
}
#[test]
fn coherent_rehashed_mesh_cases_tensor_and_profile_substitution_is_refused() {
    let (request, revision, study, profile) = fixture();
    for i in 0..6 {
        let mut bad_request = request.clone();
        let mut bad_study = study.clone();
        let mut bad_profile = profile.clone();
        let expected = match i {
            0 => {
                bad_study.mesh.nodes_m[4][2] = 1.01;
                "ANALYSIS_INPUT_MESH_MISMATCH"
            }
            1 => {
                bad_study.cases.reverse();
                "ANALYSIS_INPUT_CASE_ORDER_MISMATCH"
            }
            2 => {
                bad_study.material.young_moduli_pa[0] *= 1.01;
                "ANALYSIS_INPUT_MATERIAL_MISMATCH"
            }
            3 => {
                bad_profile.process_sha256 = "f".repeat(64);
                "ANALYSIS_PROFILE_BINDING_MISMATCH"
            }
            4 => {
                bad_profile.material_card["family"] = json!("polymer");
                "ANALYSIS_PROFILE_BINDING_MISMATCH"
            }
            _ => {
                bad_profile.material_to_part = [[0., -1., 0.], [1., 0., 0.], [0., 0., 1.]];
                "ANALYSIS_PROFILE_BINDING_MISMATCH"
            }
        };
        rehash(&mut bad_request, &bad_study, &bad_profile);
        assert_eq!(
            check(&bad_request, &revision, &bad_study, &bad_profile).unwrap_err(),
            expected
        );
    }
}
#[test]
fn coherent_rehashed_numerical_defects_are_refused_before_scheduling() {
    let (request, revision, study, profile) = fixture();
    for i in 0..4 {
        let mut bad = request.clone();
        let mut input = study.clone();
        match i {
            0 => input.cases[0].constraints.clear(),
            1 => input.cases[1].forces[0].node = 99,
            2 => {
                let duplicate = input.cases[1].constraints[0].clone();
                input.cases[1].constraints.push(duplicate);
            }
            _ => input.mesh.cells[0].swap(0, 1),
        }
        rehash(&mut bad, &input, &profile);
        bad.mesh_sha256 = digest(&serde_json::to_vec(&input.mesh).unwrap());
        assert!(check(&bad, &revision, &input, &profile).is_err());
    }
}
#[test]
fn recorded_outside_envelope_is_refused_and_claimed_review_stays_provisional() {
    let (mut request, revision, study, mut profile) = fixture();
    profile.calibration = Some(CalibrationProvenance {
        process_sha256: profile.process_sha256.clone(),
        raw_sha256: "a".repeat(64),
        temperature_min_k: 290.,
        temperature_max_k: 300.,
        max_load_duration_s: 2.,
        inferred_constants: vec![],
        review_id: Some("caller-review-label".into()),
    });
    rehash(&mut request, &study, &profile);
    let report = check(&request, &revision, &study, &profile).unwrap();
    assert_eq!(report.calibration_applicability, "provisional");
    assert!(!report.analysis_admitted);
    assert!(
        report
            .material_limitations
            .iter()
            .any(|s| s == "raw_data_not_available")
    );
    profile.calibration.as_mut().unwrap().temperature_max_k = 292.;
    rehash(&mut request, &study, &profile);
    assert_eq!(
        check(&request, &revision, &study, &profile).unwrap_err(),
        "ANALYSIS_PROFILE_OUTSIDE_RECORDED_ENVELOPE"
    );
}

#[test]
fn invalid_captured_material_is_refused_even_with_coherent_descriptors() {
    let (mut request, mut revision, study, mut profile) = fixture();
    profile.material_card["properties"][0]["data"]["model"]["young_modulus_pa"] = json!(-2e9);
    revision.study.material_card = Some(profile.material_card.clone());
    request.revision_sha256 = digest(&canonical(&revision).unwrap());
    rehash(&mut request, &study, &profile);
    assert_eq!(
        check(&request, &revision, &study, &profile).unwrap_err(),
        "MATERIAL_ISOTROPIC_INVALID"
    );
}

#[test]
fn only_a_declared_swept_method_selects_raised_block_limits() {
    let (mut request, ..) = fixture();
    assert_eq!(block_limits(&request), BlockLimits::DEFAULT);
    for (method, expected) in [
        ("uniform_hex_dyadic_v1", BlockLimits::DEFAULT),
        ("unverified", BlockLimits::DEFAULT),
        ("swept_triangle_median_v1", BlockLimits::SWEPT_V1),
    ] {
        request.native_refinement =
            Some(gendesign_contracts::analysis_contract::NativeRefinement {
                schema_version: 1,
                method: method.into(),
                level: 1,
            });
        assert_eq!(block_limits(&request), expected);
    }
}
