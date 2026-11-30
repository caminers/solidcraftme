//! Real in-process numerics with synthetic supervision; process proof is separate.
#![allow(clippy::unwrap_used, clippy::panic)]
use super::*;
use gendesign_artifacts::analysis_bundle;
use gendesign_contracts::{
    analysis_bundle::AnalysisBundle, analysis_contract::AnalysisRun, digest,
};
use serde_json::Value;
use std::{fs, path::Path};

fn complete(
    s: &Service,
    q: &gendesign_contracts::analysis_contract::AnalysisRequest,
    input: &[u8],
    profile: &[u8],
) -> String {
    let registered = s
        .analysis_register(&q.project_id, q.clone(), input, profile)
        .unwrap();
    let run = registered["run"]["run_id"].as_str().unwrap().to_owned();
    s.analysis_cancel(&q.project_id, &run, 1).unwrap();
    s.analysis_retry(&q.project_id, &run, 1).unwrap();
    let (c, root) = setup(s, &q.project_id, &run);
    let verified = gendesign_artifacts::analysis_output::verify_and_import(
        &s.store,
        &root.join("input"),
        &root.join("output"),
    )
    .unwrap();
    let observation = receipt(&c, verified.output.clone(), false);
    s.analysis_publish_verified(&c, verified, observation, &AtomicBool::new(false))
        .unwrap();
    run
}
fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
fn copy(source: &Path, target: &Path) {
    fs::create_dir(target).unwrap();
    for e in fs::read_dir(source).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_dir() {
            copy(&e.path(), &target.join(e.file_name()));
        } else {
            fs::copy(e.path(), target.join(e.file_name())).unwrap();
        }
    }
}
#[test]
fn exact_history_export_offline_reopen_and_no_clobber() {
    let (dir, s, q, input, profile) = fixture();
    let run = complete(&s, &q, &input, &profile);
    let before = s.analysis_status(&q.project_id, &run).unwrap();
    let count = refs(&s);
    let a = dir.path().join("bundle-a");
    let b = dir.path().join("bundle-b");
    let first = analysis_bundle::export(&q.project_id, &run, &a, |r| s.handle(r)).unwrap();
    assert_eq!(first["generation"], 2);
    assert_eq!(first["history_records"], 5);
    assert_eq!(first["analysis_admitted"], false);
    assert_eq!(
        analysis_bundle::export(&q.project_id, &run, &a, |_| panic!(
            "no network for existing destination"
        ))
        .unwrap_err(),
        "ANALYSIS_BUNDLE_DESTINATION_EXISTS"
    );
    assert_eq!(s.analysis_status(&q.project_id, &run).unwrap(), before);
    assert_eq!(refs(&s), count);
    drop(s);
    let reopened = Service::open(dir.path()).unwrap();
    analysis_bundle::export(&q.project_id, &run, &b, |r| reopened.handle(r)).unwrap();
    drop(reopened);
    assert_eq!(
        fs::read(a.join("manifest.json")).unwrap(),
        fs::read(b.join("manifest.json")).unwrap()
    );
    assert_eq!(analysis_bundle::inspect(&a).unwrap(), first);
}
#[test]
fn incomplete_wrong_project_and_missing_project_reference_refused() {
    let (dir, s, q, input, profile) = fixture();
    let registered = s
        .analysis_register(&q.project_id, q.clone(), &input, &profile)
        .unwrap();
    let queued = registered["run"]["run_id"].as_str().unwrap();
    assert_eq!(
        s.analysis_export_descriptor(&q.project_id, queued)
            .unwrap_err(),
        "ANALYSIS_RUN_NOT_COMPLETED"
    );
    let run = complete(&s, &q, &input, &profile);
    assert_eq!(
        s.analysis_export_descriptor(&gendesign_contracts::id(), &run)
            .unwrap_err(),
        "ANALYSIS_RUN_NOT_FOUND"
    );
    let dest = dir.path().join("wrong-project");
    let descriptor = s.analysis_export_descriptor(&q.project_id, &run).unwrap();
    assert_eq!(
        analysis_bundle::export(&gendesign_contracts::id(), &run, &dest, |_| Ok(
            descriptor.clone()
        ))
        .unwrap_err(),
        "ANALYSIS_BUNDLE_IDENTITY_INVALID"
    );
    assert!(!dest.exists());
    let hash = descriptor["blobs"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap();
    s.db()
        .unwrap()
        .execute(
            "DELETE FROM refs WHERE project=?1 AND digest=?2",
            params![q.project_id, hash],
        )
        .unwrap();
    assert!(s.analysis_export_descriptor(&q.project_id, &run).is_err());
}
#[test]
fn damaged_missing_extra_and_symlinked_bundle_bytes_refused() {
    let (dir, s, q, input, profile) = fixture();
    let run = complete(&s, &q, &input, &profile);
    let original = dir.path().join("original");
    analysis_bundle::export(&q.project_id, &run, &original, |r| s.handle(r)).unwrap();
    let manifest = read(&original.join("manifest.json"));
    let hash = manifest["blobs"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap();
    for variant in [
        "corrupt",
        "missing",
        "extra",
        "index-extra",
        "symlink",
        "root-extra",
        "history",
    ] {
        let dest = dir.path().join(variant);
        copy(&original, &dest);
        let path = dest.join("blobs").join(hash);
        match variant {
            "corrupt" => {
                fs::write(path, b"bad").unwrap();
            }
            "missing" => {
                fs::remove_file(path).unwrap();
            }
            "extra" => {
                fs::write(dest.join("blobs/extra"), b"bad").unwrap();
            }
            "index-extra" => {
                let bytes = b"unreferenced";
                let h = digest(bytes);
                fs::write(dest.join("blobs").join(&h), bytes).unwrap();
                let mut m = manifest.clone();
                m["blobs"][h] = json!(bytes.len());
                fs::write(dest.join("manifest.json"), canonical(&m).unwrap()).unwrap();
            }
            "symlink" => {
                fs::remove_file(&path).unwrap();
                std::os::unix::fs::symlink(original.join("blobs").join(hash), path).unwrap();
            }
            "root-extra" => {
                fs::write(dest.join("extra"), b"bad").unwrap();
            }
            "history" => {
                let mut m = manifest.clone();
                m["history"].as_array_mut().unwrap().remove(0);
                fs::write(dest.join("manifest.json"), canonical(&m).unwrap()).unwrap();
            }
            _ => panic!("bad variant"),
        }
        assert!(analysis_bundle::inspect(&dest).is_err(), "{variant}");
    }
}
/// Replace one JSON blob and its descriptor, retaining a coherent digest graph.
fn replace(root: &Path, b: &mut AnalysisBundle, a: &mut Artifact, value: &Value) {
    b.blobs.remove(&a.digest);
    fs::remove_file(root.join("blobs").join(&a.digest)).unwrap();
    let bytes = canonical(value).unwrap();
    a.digest = digest(&bytes);
    a.bytes = bytes.len() as u64;
    fs::write(root.join("blobs").join(&a.digest), &bytes).unwrap();
    b.blobs.insert(a.digest.clone(), a.bytes);
}
#[test]
fn coherently_rehashed_numerical_receipt_claim_is_independently_refused() {
    let (dir, s, q, input, profile) = fixture();
    let run = complete(&s, &q, &input, &profile);
    let root = dir.path().join("forged");
    analysis_bundle::export(&q.project_id, &run, &root, |r| s.handle(r)).unwrap();
    let mut b: AnalysisBundle = serde_json::from_value(read(&root.join("manifest.json"))).unwrap();
    let mut head: AnalysisRun = serde_json::from_value(read(
        &root.join("blobs").join(&b.history.last().unwrap().digest),
    ))
    .unwrap();
    let RunState::Completed { evidence, .. } = &mut head.state else {
        panic!("completed");
    };
    let mut result: AnalysisEvidence =
        serde_json::from_value(read(&root.join("blobs").join(&evidence.digest))).unwrap();
    let case = &mut result.cases[0];
    let mut wrapper: SupervisedCase = serde_json::from_value(read(
        &root.join("blobs").join(&case.numerical_receipt.digest),
    ))
    .unwrap();
    let mut numeric = read(&root.join("blobs").join(&wrapper.verification.digest));
    numeric["checks"] = json!(["all_claimed_passed_without_verification"]);
    replace(&root, &mut b, &mut wrapper.verification, &numeric);
    replace(
        &root,
        &mut b,
        &mut case.numerical_receipt,
        &serde_json::to_value(&wrapper).unwrap(),
    );
    replace(
        &root,
        &mut b,
        evidence,
        &serde_json::to_value(&result).unwrap(),
    );
    let mut last = b.history.pop().unwrap();
    replace(
        &root,
        &mut b,
        &mut last,
        &serde_json::to_value(&head).unwrap(),
    );
    b.history.push(last);
    fs::write(root.join("manifest.json"), canonical(&b).unwrap()).unwrap();
    assert_eq!(
        analysis_bundle::inspect(&root).unwrap_err(),
        "ANALYSIS_BUNDLE_NUMERICAL_RECEIPT_MISMATCH"
    );
}

#[test]
fn coherent_wrong_field_values_fail_offline_numerics() {
    let (dir, s, q, input, profile) = fixture();
    let run = complete(&s, &q, &input, &profile);
    let original = dir.path().join("original-fields");
    analysis_bundle::export(&q.project_id, &run, &original, |r| s.handle(r)).unwrap();
    for field in ["stress", "displacement"] {
        let root = dir.path().join(format!("forged-{field}"));
        copy(&original, &root);
        let mut b: AnalysisBundle =
            serde_json::from_value(read(&root.join("manifest.json"))).unwrap();
        let mut head: AnalysisRun = serde_json::from_value(read(
            &root.join("blobs").join(&b.history.last().unwrap().digest),
        ))
        .unwrap();
        let RunState::Completed { evidence, .. } = &mut head.state else {
            panic!("completed");
        };
        let mut result: AnalysisEvidence =
            serde_json::from_value(read(&root.join("blobs").join(&evidence.digest))).unwrap();
        let case = &mut result.cases[0];
        let mut wrapper: SupervisedCase = serde_json::from_value(read(
            &root.join("blobs").join(&case.numerical_receipt.digest),
        ))
        .unwrap();
        let mut supervision: SupervisionReceipt =
            serde_json::from_value(read(&root.join("blobs").join(&wrapper.supervision.digest)))
                .unwrap();
        let mut output: gendesign_contracts::analysis_contract::AnalysisWorkerOutput =
            serde_json::from_value(read(&root.join("blobs").join(&supervision.output.digest)))
                .unwrap();
        let child_hash = output.cases[0].manifest_sha256.clone();
        let mut child = read(&root.join("blobs").join(&child_hash));
        let descriptor = if field == "stress" {
            &mut case.stress
        } else {
            &mut case.displacement
        };
        let mut manifest = read(&root.join("blobs").join(&descriptor.digest));
        let hash = manifest["chunks"][0]["sha256"].as_str().unwrap().to_owned();
        let mut bytes = fs::read(root.join("blobs").join(&hash)).unwrap();
        if field == "stress" {
            let raw: [u8; 8] = bytes[..8].try_into().unwrap();
            let value = f64::from_le_bytes(raw) + 1.;
            bytes[..8].copy_from_slice(&value.to_le_bytes());
        } else {
            bytes.fill(0);
        }
        b.blobs.remove(&hash);
        fs::remove_file(root.join("blobs").join(&hash)).unwrap();
        let new_hash = digest(&bytes);
        b.blobs.insert(new_hash.clone(), bytes.len() as u64);
        fs::write(root.join("blobs").join(&new_hash), bytes).unwrap();
        manifest["chunks"][0]["sha256"] = json!(new_hash);
        replace(&root, &mut b, descriptor, &manifest);
        child["chunked_fields"][field]["sha256"] = json!(descriptor.digest);
        let mut child_descriptor = Artifact {
            digest: child_hash,
            bytes: canonical(&child).unwrap().len() as u64,
            role: "analysis_case_manifest".into(),
            media_type: "application/json".into(),
        };
        replace(&root, &mut b, &mut child_descriptor, &child);
        output.cases[0].manifest_sha256 = child_descriptor.digest;
        replace(
            &root,
            &mut b,
            &mut supervision.output,
            &serde_json::to_value(&output).unwrap(),
        );
        let mut numeric = read(&root.join("blobs").join(&wrapper.verification.digest));
        numeric["fields"][field] = serde_json::to_value(descriptor).unwrap();
        replace(&root, &mut b, &mut wrapper.verification, &numeric);
        replace(
            &root,
            &mut b,
            &mut wrapper.supervision,
            &serde_json::to_value(&supervision).unwrap(),
        );
        replace(
            &root,
            &mut b,
            &mut case.numerical_receipt,
            &serde_json::to_value(&wrapper).unwrap(),
        );
        replace(
            &root,
            &mut b,
            evidence,
            &serde_json::to_value(&result).unwrap(),
        );
        let mut last = b.history.pop().unwrap();
        replace(
            &root,
            &mut b,
            &mut last,
            &serde_json::to_value(&head).unwrap(),
        );
        b.history.push(last);
        let described = analysis_bundle::describe(b.clone(), |h| {
            Ok(fs::read(root.join("blobs").join(h)).unwrap())
        })
        .unwrap();
        assert_eq!(described.blobs, b.blobs, "fully coherent graph");
        fs::write(root.join("manifest.json"), canonical(&b).unwrap()).unwrap();
        let error = analysis_bundle::inspect(&root).unwrap_err();
        assert!(error.contains("MULTICASE_"), "{field}: {error}");
    }
}
#[test]
fn field_inspection_reports_exact_values_units_and_mesh_entity() {
    let (dir, s, q, input, profile) = fixture();
    let run = complete(&s, &q, &input, &profile);
    let root = dir.path().join("field-inspection");
    analysis_bundle::export(&q.project_id, &run, &root, |r| s.handle(r)).unwrap();
    drop(s);
    for (quantity, record, components, units, kind) in [
        ("displacement", 7, 3, "m", "mesh_node"),
        ("reaction", 0, 3, "N", "mesh_node"),
        ("stress", 7, 6, "Pa", "mesh_integration_point"),
        ("strain", 0, 6, "dimensionless", "mesh_integration_point"),
    ] {
        let v = analysis_bundle::inspect_field(&root, "synthetic", quantity, record).unwrap();
        assert_eq!(v["field"]["values"].as_array().unwrap().len(), components);
        assert_eq!(v["field"]["units"], units);
        assert_eq!(v["field"]["mesh_entity"]["kind"], kind);
        assert!(
            v["field"]["values"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v.as_f64().unwrap() != 0.)
        );
        assert_eq!(v["analysis_admitted"], false);
    }
    assert!(analysis_bundle::inspect_field(&root, "synthetic", "stress", 8).is_err());
    assert!(analysis_bundle::inspect_field(&root, "unknown", "stress", 0).is_err());
    assert!(analysis_bundle::inspect_field(&root, "synthetic", "pressure", 0).is_err());
}
#[test]
fn changed_download_bytes_and_incomplete_descriptor_never_publish_destination() {
    let (dir, s, q, input, profile) = fixture();
    let run = complete(&s, &q, &input, &profile);
    let dest = dir.path().join("bad-download");
    let error = analysis_bundle::export(&q.project_id, &run, &dest, |r| {
        let is_blob = matches!(r, gendesign_contracts::Request::Artifact { .. });
        let mut v = s.handle(r)?;
        if is_blob {
            v["bytes"] = json!([1, 2, 3]);
        }
        Ok(v)
    })
    .unwrap_err();
    assert_eq!(error, "ANALYSIS_BUNDLE_DOWNLOAD_CORRUPT");
    assert!(!dest.exists());
    let dest = dir.path().join("bad-descriptor");
    let error = analysis_bundle::export(&q.project_id, &run, &dest, |r| {
        let is_descriptor = matches!(
            r,
            gendesign_contracts::Request::AnalysisExportDescriptor { .. }
        );
        let mut v = s.handle(r)?;
        if is_descriptor {
            let key = v["blobs"]
                .as_object()
                .unwrap()
                .keys()
                .next()
                .unwrap()
                .clone();
            v["blobs"].as_object_mut().unwrap().remove(&key);
        }
        Ok(v)
    })
    .unwrap_err();
    assert!(!error.is_empty());
    assert!(!dest.exists());
}
