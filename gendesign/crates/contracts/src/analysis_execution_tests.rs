#![allow(clippy::unwrap_used)]
use super::*;
use crate::{analysis_contract::AnalysisEvidence, digest};
use serde_json::{Value, json};

fn fixture() -> Value {
    serde_json::from_str(include_str!("../testdata/analysis-execution.json")).unwrap()
}
fn check(v: &Value) -> Result<(), String> {
    let request: AnalysisRequest = serde_json::from_value(v["request"].clone()).unwrap();
    let run: AnalysisRun = serde_json::from_value(v["run"].clone()).unwrap();
    let plan: ExecutionRecord = serde_json::from_value(v["plan"].clone()).unwrap();
    let evidence: AnalysisEvidence = serde_json::from_value(v["evidence"].clone()).unwrap();
    let supervision: SupervisionReceipt = serde_json::from_value(v["supervision"].clone()).unwrap();
    let wrapper: SupervisedCase = serde_json::from_value(v["wrapper"].clone()).unwrap();
    evidence.bind_completed(&request, &run)?;
    plan.bind_run(&request, &run, &canonical(&v["order"])?)?;
    supervision.bind_execution(&plan, &evidence.execution)?;
    wrapper.bind_case(&request, &run, &evidence.cases[0])
}
#[test]
fn retained_real_execution_preserves_canonical_artifact_identities() {
    let v = fixture();
    check(&v).unwrap();
    for (name, expected) in [
        ("plan", &v["evidence"]["execution"]),
        ("order", &v["plan"]["work_order"]),
        ("supervision", &v["wrapper"]["supervision"]),
        ("wrapper", &v["evidence"]["cases"][0]["numerical_receipt"]),
    ] {
        let bytes = canonical(&v[name]).unwrap();
        assert_eq!(digest(&bytes), expected["digest"]);
        assert_eq!(bytes.len() as u64, expected["bytes"]);
    }
}
#[test]
fn detached_run_order_and_case_bindings_are_refused() {
    for (section, field, value) in [
        ("plan", "project_id", json!(crate::id())),
        ("plan", "run_id", json!(crate::id())),
        ("plan", "generation", json!(2)),
        ("plan", "request_sha256", json!("f".repeat(64))),
        ("order", "generation", json!(2)),
        ("wrapper", "case_name", json!("off_axis")),
        ("wrapper", "mesh_sha256", json!("f".repeat(64))),
        ("wrapper", "schema_version", json!(1)),
    ] {
        let mut v = fixture();
        v[section][field] = value;
        assert!(check(&v).is_err(), "{section}.{field}");
    }
}
#[test]
fn successful_exit_requires_matching_image_caps_and_sample_interval() {
    for (field, value) in [
        ("exit_code", json!(17)),
        ("pid", json!(0)),
        ("generation", json!(2)),
        ("schema_version", json!(2)),
        ("run_id", json!(crate::id())),
        ("observed_worker_sha256", json!("f".repeat(64))),
        ("finished_at_ms", json!(0)),
    ] {
        let mut v = fixture();
        v["supervision"][field] = value;
        assert!(check(&v).is_err(), "{field}");
    }
    for sample in [0, u64::MAX] {
        let mut v = fixture();
        v["supervision"]["observed_limits"]["sampled_at_ms"] = json!(sample);
        assert!(check(&v).is_err());
    }
    for pair in [
        json!({"soft":null,"hard":120}),
        json!({"soft":121,"hard":120}),
        json!({"soft":120,"hard":119}),
        json!({"soft":120,"hard":null}),
    ] {
        let mut v = fixture();
        v["supervision"]["observed_limits"]["cpu_seconds"] = pair;
        assert!(check(&v).is_err());
    }
}
#[test]
fn strict_models_refuse_unknown_fields_and_false_authentication() {
    let v = fixture();
    let mut plan = v["plan"].clone();
    plan["unexpected"] = json!(true);
    assert!(serde_json::from_value::<ExecutionRecord>(plan).is_err());
    let mut receipt = v["supervision"].clone();
    receipt["unexpected"] = json!(true);
    assert!(serde_json::from_value::<SupervisionReceipt>(receipt).is_err());
    let mut wrapper = v["wrapper"].clone();
    wrapper["unexpected"] = json!(true);
    assert!(serde_json::from_value::<SupervisedCase>(wrapper).is_err());
    let mut v = v;
    v["plan"]["worker_observation"]["authenticated"] = json!(true);
    assert!(check(&v).is_err());
}
#[test]
fn published_schemas_preserve_wrapper_version_and_limit_ranges() {
    let schemas = crate::analysis_contract::schemas();
    assert_eq!(
        schemas["analysis_supervised_case"]["properties"]["schema_version"]["const"],
        2
    );
    assert_eq!(
        schemas["analysis_execution_record"]["properties"]["schema_version"]["const"],
        1
    );
    assert_eq!(
        schemas["analysis_limits"]["properties"]["wall_ms"]["maximum"],
        86400000
    );
    assert_eq!(
        schemas["analysis_limits"]["properties"]["virtual_bytes"]["minimum"],
        67108864
    );
}
