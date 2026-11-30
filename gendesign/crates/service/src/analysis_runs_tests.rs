#![allow(clippy::unwrap_used)]
use super::*;
use gendesign_analysis::{
    fem::{Constraint, HexMesh, NodalForce},
    multicase::{HexStudy, NamedHexCase},
    profile::AnalysisProfile,
};
use gendesign_contracts::{
    Capture, Request, Revision,
    analysis_contract::{AnalysisCaseBinding, OperatingConditions, Solver},
};

fn a(bytes: &[u8], role: &str) -> Artifact {
    Artifact {
        digest: digest(bytes),
        bytes: bytes.len() as u64,
        role: role.into(),
        media_type: "application/json".into(),
    }
}
pub(crate) fn fixture() -> (
    tempfile::TempDir,
    Service,
    AnalysisRequest,
    Vec<u8>,
    Vec<u8>,
) {
    let dir = tempfile::tempdir().unwrap();
    let service = Service::open(dir.path()).unwrap();
    let capture: Capture =
        serde_json::from_slice(include_bytes!("../testdata/analysis-capture.json")).unwrap();
    let revision: Revision = serde_json::from_value(
        service
            .handle(Request::Capture {
                capture: Box::new(capture),
            })
            .unwrap(),
    )
    .unwrap();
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
    // Deliberately synthetic cube input: the lifecycle does not qualify its CAD correspondence.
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
        cases: vec![NamedHexCase {
            name: "synthetic".into(),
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
        }],
    };
    let input = canonical(&study).unwrap();
    let profile_bytes = canonical(&profile).unwrap();
    let request = AnalysisRequest {
        schema_version: 1,
        request_id: id(),
        project_id: revision.study.project_id.clone(),
        study_id: revision.study.study_id.clone(),
        revision_id: revision.revision_id.clone(),
        revision_sha256: digest(&canonical(&revision).unwrap()),
        process_sha256: profile.process_sha256.clone(),
        solver: Solver::RustHex8V1,
        purpose: AnalysisPurpose::NumericalVerification,
        input: a(&input, "analysis_input"),
        material_profile: a(&profile_bytes, "analysis_material_profile"),
        mesh_sha256: digest(&serde_json::to_vec(&study.mesh).unwrap()),
        material_to_part: profile.material_to_part,
        cases: vec![AnalysisCaseBinding {
            name: "synthetic".into(),
            load_case_name: "load".into(),
            support_case_name: "support".into(),
        }],
        conditions: OperatingConditions {
            schema_version: 1,
            temperature_k: revision.study.service_temperature_k,
            load_duration_s: revision.study.load_duration_s,
            strain_rate_per_s: None,
            relative_humidity_fraction: None,
        },
        geometry_evidence: None,
        material_evidence: None,
        boundary_evidence: None,
        native_refinement: None,
    };
    (dir, service, request, input, profile_bytes)
}
fn register(s: &Service, r: &AnalysisRequest, input: &[u8], profile: &[u8]) -> Value {
    s.analysis_register(&r.project_id, r.clone(), input, profile)
        .unwrap()
}
fn blob_count(s: &Service) -> usize {
    std::fs::read_dir(s.root.join("blobs")).unwrap().count()
}
pub(crate) fn start_for_recovery(s: &Service, project: &str, run_id: &str) -> Loaded {
    let mut db = s.db().unwrap();
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    let prior = s.analysis_load(&tx, project, run_id).unwrap();
    let order = gendesign_contracts::analysis_contract::AnalysisWorkOrder {
        schema_version: 1,
        run_id: run_id.into(),
        generation: prior.run.generation,
        request_sha256: prior.run.request_sha256.clone(),
    };
    let work_order = s
        .store
        .put(
            "analysis_work_order",
            "application/json",
            &canonical(&order).unwrap(),
        )
        .unwrap();
    tx.execute(
        "INSERT OR IGNORE INTO refs(project,digest) VALUES(?1,?2)",
        params![project, work_order.digest],
    )
    .unwrap();
    let plan = crate::analysis_execution::ExecutionRecord {
        schema_version: 1,
        project_id: project.into(),
        run_id: run_id.into(),
        generation: prior.run.generation,
        request_sha256: prior.run.request_sha256.clone(),
        work_order,
        limits: crate::AnalysisLimits::default(),
        worker_observation: json!({"status":"sealed_elf_snapshot","sha256":"a".repeat(64),"bytes":128,"authenticated":false,"execution_binding":"linux_sealed_memfd","launcher":{"sha256":"b".repeat(64),"bytes":128}}),
    };
    let execution = s
        .store
        .put(
            "analysis_execution_record",
            "application/json",
            &canonical(&plan).unwrap(),
        )
        .unwrap();
    tx.execute(
        "INSERT OR IGNORE INTO refs(project,digest) VALUES(?1,?2)",
        params![project, execution.digest],
    )
    .unwrap();
    let mut next = prior.run.clone();
    next.state = RunState::Running { execution };
    next.recorded_at_ms = now().max(next.recorded_at_ms);
    s.analysis_append(&tx, &prior, &next).unwrap();
    let loaded = s.analysis_load(&tx, project, run_id).unwrap();
    tx.commit().unwrap();
    loaded
}

#[test]
fn registration_is_exact_idempotent_project_scoped_and_survives_reopen() {
    let (dir, s, r, input, profile) = fixture();
    let first = register(&s, &r, &input, &profile);
    let run_id = first["run"]["run_id"].as_str().unwrap();
    let blobs = blob_count(&s);
    assert_eq!(first["execution_available"], false);
    assert_eq!(first["analysis_admitted"], false);
    assert_eq!(first["run"]["generation"], 1);
    let second = register(&s, &r, &input, &profile);
    assert_eq!(second["deduplicated"], true);
    assert_eq!(first["run"], second["run"]);
    assert_eq!(blob_count(&s), blobs);
    let mut changed = r.clone();
    changed.conditions.relative_humidity_fraction = Some(0.5);
    assert_eq!(
        s.analysis_register(&r.project_id, changed, &input, &profile)
            .unwrap_err(),
        "ANALYSIS_REQUEST_ID_CONFLICT"
    );
    assert_eq!(blob_count(&s), blobs);
    assert_eq!(
        s.analysis_status(&id(), run_id).unwrap_err(),
        "ANALYSIS_RUN_NOT_FOUND"
    );
    assert_eq!(
        s.analysis_register(&id(), r.clone(), &input, &profile)
            .unwrap_err(),
        "ANALYSIS_PROJECT_MISMATCH"
    );
    let reopened = Service::open(dir.path()).unwrap();
    assert_eq!(
        reopened.analysis_status(&r.project_id, run_id).unwrap()["run_record"],
        first["run_record"]
    );
    assert_eq!(
        s.handle(Request::Capabilities {}).unwrap()["analysis_runs"],
        "versioned_registration_no_execution"
    );
}
#[test]
fn cancellation_retry_and_concurrent_callers_preserve_generation_and_history() {
    let (_dir, s, r, input, profile) = fixture();
    let registered = register(&s, &r, &input, &profile);
    let run = registered["run"]["run_id"].as_str().unwrap().to_owned();
    let barrier = std::sync::Barrier::new(3);
    std::thread::scope(|scope| {
        let a = scope.spawn(|| {
            barrier.wait();
            s.analysis_cancel(&r.project_id, &run, 1)
        });
        let b = scope.spawn(|| {
            barrier.wait();
            s.analysis_cancel(&r.project_id, &run, 1)
        });
        barrier.wait();
        a.join().unwrap().unwrap();
        b.join().unwrap().unwrap();
    });
    assert_eq!(
        s.analysis_status(&r.project_id, &run).unwrap()["history"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let barrier = std::sync::Barrier::new(3);
    let results = std::thread::scope(|scope| {
        let a = scope.spawn(|| {
            barrier.wait();
            s.analysis_retry(&r.project_id, &run, 1)
        });
        let b = scope.spawn(|| {
            barrier.wait();
            s.analysis_retry(&r.project_id, &run, 1)
        });
        barrier.wait();
        [a.join().unwrap(), b.join().unwrap()]
    });
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert!(results.iter().any(|r| {
        r.as_ref()
            .is_err_and(|e| e == "ANALYSIS_EXPECTED_GENERATION_MISMATCH")
    }));
    let status = s.analysis_status(&r.project_id, &run).unwrap();
    assert_eq!(status["run"]["generation"], 2);
    assert_eq!(status["run"]["state"]["kind"], "queued");
    assert_eq!(status["history"].as_array().unwrap().len(), 3);
    assert_eq!(
        s.analysis_cancel(&r.project_id, &run, 1).unwrap_err(),
        "ANALYSIS_EXPECTED_GENERATION_MISMATCH"
    );
    assert!(s.analysis_retry(&r.project_id, &run, 2).is_err());
}
#[test]
fn recovery_preserves_interrupted_generation_and_fences_late_worker_state() {
    let (dir, s, r, input, profile) = fixture();
    let registered = register(&s, &r, &input, &profile);
    let run = registered["run"]["run_id"].as_str().unwrap();
    let running = start_for_recovery(&s, &r.project_id, run);
    let reopened = Service::open(dir.path()).unwrap();
    reopened.recover().unwrap();
    let status = reopened.analysis_status(&r.project_id, run).unwrap();
    assert_eq!(status["run"]["generation"], 1);
    assert_eq!(status["run"]["state"]["code"], "SERVICE_RESTART");
    assert_eq!(status["history"].as_array().unwrap().len(), 3);
    reopened.recover().unwrap();
    assert_eq!(
        reopened.analysis_status(&r.project_id, run).unwrap(),
        status
    );
    let mut db = reopened.db().unwrap();
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    let mut late = running.run.clone();
    late.state = RunState::Failed {
        code: "LATE".into(),
        detail: "stale worker".into(),
    };
    assert_eq!(
        reopened.analysis_append(&tx, &running, &late).unwrap_err(),
        "ANALYSIS_RUN_FENCE_INVALID"
    );
    drop(tx);
    assert_eq!(
        reopened.analysis_retry(&r.project_id, run, 1).unwrap()["run"]["generation"],
        2
    );
}
#[test]
fn engineering_purpose_cannot_register_using_caller_supplied_evidence_labels() {
    let (_dir, s, mut r, input, profile) = fixture();
    let before = blob_count(&s);
    r.purpose = AnalysisPurpose::EngineeringPrediction;
    r.conditions.strain_rate_per_s = Some(0.01);
    r.conditions.relative_humidity_fraction = Some(0.5);
    r.geometry_evidence = Some(a(b"{}", "analysis_geometry_evidence"));
    r.material_evidence = Some(a(b"{}", "analysis_material_evidence"));
    r.boundary_evidence = Some(a(b"{}", "analysis_boundary_evidence"));
    r.validate().unwrap();
    assert_eq!(
        s.analysis_register(&r.project_id, r.clone(), &input, &profile)
            .unwrap_err(),
        "ANALYSIS_ENGINEERING_ADMISSION_UNAVAILABLE"
    );
    assert_eq!(blob_count(&s), before);
    assert_eq!(
        s.db()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM analysis_requests", [], |r| r
                .get::<_, u64>(0))
            .unwrap(),
        0
    );
}
#[test]
fn immutable_catalog_records_and_old_history_corruption_are_refused() {
    let (_dir, s, r, input, profile) = fixture();
    let first = register(&s, &r, &input, &profile);
    let run = first["run"]["run_id"].as_str().unwrap();
    s.analysis_cancel(&r.project_id, run, 1).unwrap();
    let db = s.db().unwrap();
    for sql in [
        "UPDATE analysis_requests SET request_id='changed'",
        "DELETE FROM analysis_requests",
        "UPDATE analysis_run_records SET sequence=sequence",
        "DELETE FROM analysis_run_records",
    ] {
        assert!(db.execute(sql, []).is_err());
    }
    let hash = first["run_record"]["digest"].as_str().unwrap();
    let path = s.store.path(hash).unwrap();
    let original = std::fs::read(&path).unwrap();
    std::fs::write(&path, b"corrupt old record").unwrap();
    assert_eq!(
        s.analysis_status(&r.project_id, run).unwrap_err(),
        "ARTIFACT_CORRUPT"
    );
    std::fs::write(&path, original).unwrap();
    db.execute(
        "UPDATE analysis_run_heads SET record_digest=?1",
        params![r.input.digest],
    )
    .unwrap();
    assert_eq!(
        s.analysis_status(&r.project_id, run).unwrap_err(),
        "ANALYSIS_HEAD_MISMATCH"
    );
}
#[test]
fn missing_project_refs_and_corrupt_registered_input_cannot_return_valid_status() {
    let (_dir, s, r, input, profile) = fixture();
    let first = register(&s, &r, &input, &profile);
    let run = first["run"]["run_id"].as_str().unwrap();
    let path = s.store.path(&r.input.digest).unwrap();
    std::fs::write(&path, b"corrupt input").unwrap();
    assert_eq!(
        s.analysis_status(&r.project_id, run).unwrap_err(),
        "ARTIFACT_CORRUPT"
    );
    std::fs::write(&path, &input).unwrap();
    s.db()
        .unwrap()
        .execute(
            "DELETE FROM refs WHERE project=?1 AND digest=?2",
            params![r.project_id, r.material_profile.digest],
        )
        .unwrap();
    assert_eq!(
        s.analysis_status(&r.project_id, run).unwrap_err(),
        "ANALYSIS_ARTIFACT_NOT_REFERENCED"
    );
}

#[test]
fn descriptor_only_completion_is_refused_and_exact_record_repeats_do_not_append() {
    let (_dir, s, r, input, profile) = fixture();
    let first = register(&s, &r, &input, &profile);
    let run = first["run"]["run_id"].as_str().unwrap();
    let running = start_for_recovery(&s, &r.project_id, run);
    let before = blob_count(&s);
    let mut db = s.db().unwrap();
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    s.analysis_append(&tx, &running, &running.run).unwrap();
    let mut completed = running.run.clone();
    assert!(matches!(running.run.state, RunState::Running { .. }));
    let RunState::Running { execution } = &running.run.state else {
        return;
    };
    completed.state = RunState::Completed {
        execution: execution.clone(),
        evidence: a(b"{}", "analysis_result_evidence"),
    };
    assert_eq!(
        s.analysis_append(&tx, &running, &completed).unwrap_err(),
        "ANALYSIS_ARTIFACT_NOT_REFERENCED"
    );
    tx.commit().unwrap();
    assert_eq!(blob_count(&s), before);
    assert_eq!(
        s.analysis_status(&r.project_id, run).unwrap()["history"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn history_limit_leaves_a_valid_terminal_record_and_refuses_more_work() {
    let (_dir, s, r, input, profile) = fixture();
    let first = register(&s, &r, &input, &profile);
    let run = first["run"]["run_id"].as_str().unwrap();
    for generation in 1..=255 {
        s.analysis_cancel(&r.project_id, run, generation).unwrap();
        if generation < 255 {
            s.analysis_retry(&r.project_id, run, generation).unwrap();
        }
    }
    let before = blob_count(&s);
    assert_eq!(
        s.analysis_retry(&r.project_id, run, 255).unwrap_err(),
        "ANALYSIS_HISTORY_LIMIT"
    );
    assert_eq!(blob_count(&s), before);
    let status = s.analysis_status(&r.project_id, run).unwrap();
    assert_eq!(status["history"].as_array().unwrap().len(), 510);
    assert_eq!(status["run"]["state"]["kind"], "cancelled");
    s.recover().unwrap();
    assert_eq!(s.analysis_status(&r.project_id, run).unwrap(), status);
}

#[test]
fn project_registration_limit_refuses_before_publishing_more_blobs() {
    let (_dir, s, mut r, input, profile) = fixture();
    for _ in 0..MAX_RUNS_PER_PROJECT {
        r.request_id = id();
        register(&s, &r, &input, &profile);
    }
    let before = blob_count(&s);
    r.request_id = id();
    assert_eq!(
        s.analysis_register(&r.project_id, r.clone(), &input, &profile)
            .unwrap_err(),
        "ANALYSIS_REGISTRATION_LIMIT"
    );
    assert_eq!(blob_count(&s), before);
}
