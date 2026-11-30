#![allow(clippy::unwrap_used)]
use super::*;
use gendesign_analysis::{
    fem::{Constraint, HexMesh, NodalForce},
    multicase::NamedHexCase,
    profile::AnalysisProfile,
};
use gendesign_contracts::{
    Capture, Revision,
    analysis_contract::{AnalysisRequest, AnalysisWorkOrder},
};
use serde_json::{Value, json};

fn a(bytes: &[u8], role: &str, media: &str) -> Artifact {
    Artifact {
        digest: digest(bytes),
        bytes: bytes.len() as u64,
        role: role.into(),
        media_type: media.into(),
    }
}
fn fixture(root: &Path) -> (PathBuf, PathBuf) {
    let capture: Capture = serde_json::from_slice(include_bytes!(
        "../../service/testdata/analysis-capture.json"
    ))
    .unwrap();
    let revision = Revision {
        schema_version: 1,
        revision_id: gendesign_contracts::id(),
        study: capture.study,
        host_commit: capture.host_commit,
        source: a(
            &capture.source.bytes,
            "source_cad",
            &capture.source.media_type,
        ),
        surface: a(
            &capture.surface.bytes,
            "engineering_surface",
            &capture.surface.media_type,
        ),
        face_map: a(
            &canonical(&capture.face_map).unwrap(),
            "region_map",
            "application/json",
        ),
        geometry_fingerprint: capture.geometry_fingerprint,
        source_units: capture.source_units,
        source_to_analysis_scale: capture.source_to_analysis_scale,
        analysis_units: "m,kg,s,N,Pa,K; right-handed Z-up".into(),
    };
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
            .enumerate()
            .map(|(i, name)| NamedHexCase {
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
                        force_n: [0., -2.5 * (i + 1) as f64, 0.],
                    })
                    .collect(),
            })
            .collect(),
    };
    let input = canonical(&study).unwrap();
    let profile_bytes = canonical(&profile).unwrap();
    let request:AnalysisRequest=serde_json::from_value(json!({"schema_version":1,"request_id":gendesign_contracts::id(),"project_id":revision.study.project_id,"study_id":revision.study.study_id,"revision_id":revision.revision_id,"revision_sha256":digest(&canonical(&revision).unwrap()),"process_sha256":profile.process_sha256,"solver":"rust_hex8_v1","purpose":"numerical_verification","input":a(&input,"analysis_input","application/json"),"material_profile":a(&profile_bytes,"analysis_material_profile","application/json"),"mesh_sha256":digest(&serde_json::to_vec(&study.mesh).unwrap()),"material_to_part":profile.material_to_part,"cases":[{"name":"first","load_case_name":"load","support_case_name":"support"},{"name":"second","load_case_name":"load","support_case_name":"support"}],"conditions":{"schema_version":1,"temperature_k":293.15,"load_duration_s":1,"strain_rate_per_s":null,"relative_humidity_fraction":null},"geometry_evidence":null,"material_evidence":null,"boundary_evidence":null})).unwrap();
    let work = AnalysisWorkOrder {
        schema_version: 1,
        run_id: gendesign_contracts::id(),
        generation: 1,
        request_sha256: request.content_sha256().unwrap(),
    };
    let input_dir = root.join("inputs");
    fs::create_dir(&input_dir).unwrap();
    for (name, bytes) in [
        ("request.json", canonical(&request).unwrap()),
        ("revision.json", canonical(&revision).unwrap()),
        ("input.json", input),
        ("material-profile.json", profile_bytes),
        ("work-order.json", canonical(&work).unwrap()),
    ] {
        write_new(&input_dir.join(name), &bytes).unwrap();
    }
    let output = root.join("output");
    gendesign_analysis::analysis_worker::run(&input_dir, &output).unwrap();
    (input_dir, output)
}
fn tree(source: &Path, target: &Path) {
    fs::create_dir(target).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let target = target.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            tree(&entry.path(), &target)
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}
fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
fn rewrite(path: &Path, value: &Value) {
    fs::write(path, canonical(value).unwrap()).unwrap();
}
fn rehash_child(output: &Path) {
    let hash = digest(&fs::read(output.join("case-0000/manifest.json")).unwrap());
    let mut top = read(&output.join("manifest.json"));
    top["cases"][0]["manifest_sha256"] = json!(hash);
    rewrite(&output.join("manifest.json"), &top);
}
fn rehash_field(output: &Path, name: &str) {
    let child = output.join("case-0000");
    let chunk = child.join(format!("{name}-000000.bin"));
    let mut field = read(&child.join(format!("{name}.manifest.json")));
    field["chunks"][0]["sha256"] = json!(digest(&fs::read(chunk).unwrap()));
    rewrite(&child.join(format!("{name}.manifest.json")), &field);
    let mut manifest = read(&child.join("manifest.json"));
    manifest["chunked_fields"][name]["sha256"] = json!(digest(
        &fs::read(child.join(format!("{name}.manifest.json"))).unwrap()
    ));
    rewrite(&child.join("manifest.json"), &manifest);
    rehash_child(output);
}

#[test]
fn versioned_worker_roundtrip_stages_ordered_verified_fields_without_admission() {
    let dir = tempfile::tempdir().unwrap();
    let (input, output) = fixture(dir.path());
    let store = Store::open(&dir.path().join("store")).unwrap();
    let checked = verify_and_import(&store, &input, &output).unwrap();
    assert_eq!(
        checked
            .cases
            .iter()
            .map(|c| c.case_name.as_str())
            .collect::<Vec<_>>(),
        vec!["first", "second"]
    );
    for case in checked.cases {
        let receipt = read(&store.path(&case.numerical_receipt.digest).unwrap());
        assert_eq!(receipt["analysis_admitted"], false);
        assert_eq!(receipt["qualification"], "numerical_consistency_only");
        assert_eq!(receipt["checks"].as_array().unwrap().len(), 6);
    }
    assert!(
        fs::read_dir(&store.root)
            .unwrap()
            .all(|e| e.unwrap().file_type().unwrap().is_file())
    );
    assert!(gendesign_analysis::analysis_worker::run(&input, &output).is_err());
}
#[test]
fn output_identity_and_structural_tampering_publish_no_blobs() {
    let dir = tempfile::tempdir().unwrap();
    let (input, original) = fixture(dir.path());
    for change in 0..10 {
        let output = dir.path().join(format!("bad-{change}"));
        tree(&original, &output);
        match change {
            0 => {
                let mut top = read(&output.join("manifest.json"));
                top["generation"] = json!(2);
                rewrite(&output.join("manifest.json"), &top);
            }
            1 => {
                let mut top = read(&output.join("manifest.json"));
                top["cases"].as_array_mut().unwrap().reverse();
                rewrite(&output.join("manifest.json"), &top);
            }
            2 => {
                fs::write(output.join("case-0000/stress-000000.bin"), b"corrupt").unwrap();
            }
            3 => {
                fs::write(output.join("case-0000/extra.json"), b"{}").unwrap();
            }
            4 => {
                let path = output.join("case-0000/manifest.json");
                let mut child = read(&path);
                child["mesh_sha256"] = json!("a".repeat(64));
                rewrite(&path, &child);
                rehash_child(&output);
            }
            5 => {
                let path = output.join("case-0000/strain.manifest.json");
                let mut field = read(&path);
                field["case_id"] = json!("second");
                rewrite(&path, &field);
                let mut child = read(&output.join("case-0000/manifest.json"));
                child["chunked_fields"]["strain"]["sha256"] =
                    json!(digest(&fs::read(path).unwrap()));
                rewrite(&output.join("case-0000/manifest.json"), &child);
                rehash_child(&output);
            }
            6 => {
                let path = output.join("case-0000/manifest.json");
                let s = fs::read_to_string(&path).unwrap().replace(
                    "\"schema_version\":1",
                    "\"schema_version\":1,\"schema_version\":1",
                );
                fs::write(path, s).unwrap();
                rehash_child(&output);
            }
            7 => {
                fs::remove_file(output.join("manifest.json")).unwrap();
            }
            9 => {
                fs::write(
                    output.join("case-0001/stress-000000.bin"),
                    b"damaged second case after valid first case",
                )
                .unwrap();
            }
            _ => {
                let mut top = read(&output.join("manifest.json"));
                top["analysis_admitted"] = json!(true);
                rewrite(&output.join("manifest.json"), &top);
            }
        }
        let store = Store::open(&dir.path().join(format!("store-{change}"))).unwrap();
        assert!(
            verify_and_import(&store, &input, &output).is_err(),
            "change {change}"
        );
        assert_eq!(fs::read_dir(&store.root).unwrap().count(), 0);
    }
}
#[test]
fn coherently_rehashed_wrong_stress_and_displacement_are_numerically_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (input, original) = fixture(dir.path());
    for field in ["stress", "displacement"] {
        let output = dir.path().join(format!("changed-{field}"));
        tree(&original, &output);
        let path = output.join(format!("case-0000/{field}-000000.bin"));
        let mut bytes = fs::read(&path).unwrap();
        if field == "stress" {
            let mut raw = [0; 8];
            raw.copy_from_slice(&bytes[..8]);
            let value = f64::from_le_bytes(raw) + 1.;
            bytes[..8].copy_from_slice(&value.to_le_bytes());
        } else {
            bytes.fill(0);
        }
        fs::write(path, bytes).unwrap();
        rehash_field(&output, field);
        let store = Store::open(&dir.path().join(format!("store-{field}"))).unwrap();
        let error = verify_and_import(&store, &input, &output).err().unwrap();
        assert!(error.contains("MULTICASE_"), "{field}: {error}");
        assert_eq!(fs::read_dir(&store.root).unwrap().count(), 0);
    }
}
#[cfg(unix)]
#[test]
fn symlinked_case_directories_and_field_files_are_refused() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let (input, original) = fixture(dir.path());
    for leaf in [true, false] {
        let output = dir.path().join(format!("links-{leaf}"));
        tree(&original, &output);
        if leaf {
            let target = output.join("case-0000/stress-000000.bin");
            fs::remove_file(&target).unwrap();
            symlink(original.join("case-0000/stress-000000.bin"), target).unwrap();
        } else {
            let target = output.join("case-0000");
            fs::remove_dir_all(&target).unwrap();
            symlink(original.join("case-0000"), target).unwrap();
        }
        let store = Store::open(&dir.path().join(format!("store-links-{leaf}"))).unwrap();
        assert!(verify_and_import(&store, &input, &output).is_err());
        assert_eq!(fs::read_dir(&store.root).unwrap().count(), 0);
    }
}

#[test]
fn worker_refuses_changed_orders_inputs_and_engineering_labels_before_output_creation() {
    let dir = tempfile::tempdir().unwrap();
    let (original, _) = fixture(dir.path());
    for change in 0..5 {
        let input = dir.path().join(format!("invalid-input-{change}"));
        tree(&original, &input);
        let mut order: AnalysisWorkOrder =
            serde_json::from_slice(&fs::read(input.join("work-order.json")).unwrap()).unwrap();
        match change {
            0 => {
                order.generation = 0;
                fs::write(input.join("work-order.json"), canonical(&order).unwrap()).unwrap();
            }
            1 => {
                fs::write(input.join("input.json"), b"{}").unwrap();
            }
            2 => {
                let path = input.join("work-order.json");
                let mut value = read(&path);
                value["analysis_admitted"] = json!(true);
                rewrite(&path, &value);
            }
            3 => {
                let mut request: AnalysisRequest =
                    serde_json::from_slice(&fs::read(input.join("request.json")).unwrap()).unwrap();
                request.purpose =
                    gendesign_contracts::analysis_contract::AnalysisPurpose::EngineeringPrediction;
                request.conditions.strain_rate_per_s = Some(0.01);
                request.conditions.relative_humidity_fraction = Some(0.5);
                request.geometry_evidence =
                    Some(a(b"{}", "analysis_geometry_evidence", "application/json"));
                request.material_evidence =
                    Some(a(b"{}", "analysis_material_evidence", "application/json"));
                request.boundary_evidence =
                    Some(a(b"{}", "analysis_boundary_evidence", "application/json"));
                order.request_sha256 = request.content_sha256().unwrap();
                fs::write(input.join("request.json"), canonical(&request).unwrap()).unwrap();
                fs::write(input.join("work-order.json"), canonical(&order).unwrap()).unwrap();
            }
            _ => {
                let path = input.join("material-profile.json");
                let text = fs::read_to_string(&path).unwrap().replace(
                    "\"family\":\"other\"",
                    "\"family\":\"other\",\"family\":\"other\"",
                );
                assert!(text.contains("\"family\":\"other\",\"family\":\"other\""));
                fs::write(&path, &text).unwrap();
                let mut request: AnalysisRequest =
                    serde_json::from_slice(&fs::read(input.join("request.json")).unwrap()).unwrap();
                request.material_profile = a(
                    text.as_bytes(),
                    "analysis_material_profile",
                    "application/json",
                );
                order.request_sha256 = request.content_sha256().unwrap();
                fs::write(input.join("request.json"), canonical(&request).unwrap()).unwrap();
                fs::write(input.join("work-order.json"), canonical(&order).unwrap()).unwrap();
            }
        }
        let output = dir.path().join(format!("invalid-output-{change}"));
        let error = gendesign_analysis::analysis_worker::run(&input, &output).unwrap_err();
        assert!(!output.exists());
        if change == 3 {
            assert_eq!(error, "ANALYSIS_WORKER_ENGINEERING_ADMISSION_UNAVAILABLE");
        }
    }
}

#[test]
#[allow(clippy::panic, clippy::unreachable)]
fn native_registration_reads_exact_files_and_refuses_changed_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let (input, _) = fixture(dir.path());
    let revision: gendesign_contracts::Revision =
        serde_json::from_slice(&fs::read(input.join("revision.json")).unwrap()).unwrap();
    let load = || {
        crate::analysis_client::registration(
            &input.join("request.json"),
            &input.join("input.json"),
            &input.join("material-profile.json"),
            &revision,
        )
    };
    let command = load().unwrap();
    let gendesign_contracts::Request::AnalysisRegister {
        request,
        input: bytes,
        material_profile,
        ..
    } = command
    else {
        unreachable!("registration");
    };
    assert_eq!(bytes, fs::read(input.join("input.json")).unwrap());
    assert_eq!(
        material_profile,
        fs::read(input.join("material-profile.json")).unwrap()
    );
    assert_eq!(request.project_id, revision.study.project_id);
    let original = fs::read(input.join("input.json")).unwrap();
    fs::write(input.join("input.json"), b"changed").unwrap();
    assert!(load().is_err());
    fs::write(input.join("input.json"), original).unwrap();
    let mut changed = revision.clone();
    changed.revision_id = gendesign_contracts::id();
    assert!(
        crate::analysis_client::registration(
            &input.join("request.json"),
            &input.join("input.json"),
            &input.join("material-profile.json"),
            &changed
        )
        .is_err()
    );
}
