#![allow(clippy::unwrap_used, clippy::panic)]
use super::*;
use crate::analysis_runs::tests::{fixture, start_for_recovery};
use serde_json::json;

fn setup(s: &Service, project: &str, run_id: &str) -> (Claimed, PathBuf) {
    let loaded = start_for_recovery(s, project, run_id);
    let RunState::Running { execution } = &loaded.run.state else {
        panic!("expected running test record");
    };
    let plan = s
        .analysis_check_execution(&s.db().unwrap(), &loaded.request, &loaded.run, execution)
        .unwrap();
    let claimed = Claimed {
        execution: execution.clone(),
        plan,
        loaded,
    };
    let root = s.analysis_stage(&claimed).unwrap();
    // Numeric output is real; supervision values below are synthetic shape inputs
    // for transaction tests, not evidence of an actual child process.
    gendesign_analysis::analysis_worker::run(&root.join("input"), &root.join("output")).unwrap();
    (claimed, root)
}
fn receipt(c: &Claimed, output: Artifact, wrong_image: bool) -> SupervisionReceipt {
    SupervisionReceipt {
        schema_version: 1,
        run_id: c.loaded.run.run_id.clone(),
        generation: c.loaded.run.generation,
        execution: c.execution.clone(),
        output,
        pid: 1,
        observed_worker_sha256: if wrong_image {
            "c".repeat(64)
        } else {
            c.plan.worker_observation["sha256"].as_str().unwrap().into()
        },
        observed_limits: json!({"status":"requested_limits_observed_at_sample","sampled_at_ms":1,"cpu_seconds":{"soft":120,"hard":120},"file_bytes":{"soft":67108864,"hard":67108864},"virtual_bytes":{"soft":2147483648u64,"hard":2147483648u64}}),
        exit_code: 0,
        started_at_ms: 1,
        finished_at_ms: 2,
    }
}
fn refs(s: &Service) -> u64 {
    s.db()
        .unwrap()
        .query_row("SELECT COUNT(*) FROM refs", [], |r| r.get(0))
        .unwrap()
}
#[test]
fn verified_old_generation_cannot_publish_after_cancel_or_retry() {
    for retry in [false, true] {
        let (_dir, s, q, input, profile) = fixture();
        let r = s
            .analysis_register(&q.project_id, q.clone(), &input, &profile)
            .unwrap();
        let run = r["run"]["run_id"].as_str().unwrap();
        let (claimed, root) = setup(&s, &q.project_id, run);
        let verified = gendesign_artifacts::analysis_output::verify_and_import(
            &s.store,
            &root.join("input"),
            &root.join("output"),
        )
        .unwrap();
        let observation = receipt(&claimed, verified.output.clone(), false);
        s.analysis_cancel(&q.project_id, run, 1).unwrap();
        if retry {
            s.analysis_retry(&q.project_id, run, 1).unwrap();
        }
        let before = s.analysis_status(&q.project_id, run).unwrap();
        let count = refs(&s);
        assert_eq!(
            s.analysis_publish_verified(&claimed, verified, observation, &AtomicBool::new(false))
                .unwrap_err(),
            "ANALYSIS_RUN_FENCE_INVALID"
        );
        assert_eq!(refs(&s), count);
        assert_eq!(s.analysis_status(&q.project_id, run).unwrap(), before);
    }
}
#[test]
fn invalid_supervision_rolls_back_result_refs_and_head_in_same_transaction() {
    let (_dir, s, q, input, profile) = fixture();
    let r = s
        .analysis_register(&q.project_id, q.clone(), &input, &profile)
        .unwrap();
    let run = r["run"]["run_id"].as_str().unwrap();
    let (claimed, root) = setup(&s, &q.project_id, run);
    let verified = gendesign_artifacts::analysis_output::verify_and_import(
        &s.store,
        &root.join("input"),
        &root.join("output"),
    )
    .unwrap();
    let observation = receipt(&claimed, verified.output.clone(), true);
    let before = s.analysis_status(&q.project_id, run).unwrap();
    let count = refs(&s);
    assert_eq!(
        s.analysis_publish_verified(&claimed, verified, observation, &AtomicBool::new(false))
            .unwrap_err(),
        "ANALYSIS_SUPERVISION_BINDING_INVALID"
    );
    assert_eq!(refs(&s), count);
    assert_eq!(s.analysis_status(&q.project_id, run).unwrap(), before);
}

#[path = "analysis_bundle_tests.rs"]
mod bundle_tests;
