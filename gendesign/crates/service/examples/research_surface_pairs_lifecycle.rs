//! In-process protocol exercise for a captured-surface pair diagnostic.
use gendesign_contracts::{Request, Revision, canonical, digest, id};
use gendesign_service::Service;
use serde_json::{Value, json};
use std::{env, fs};

fn run() -> Result<(), String> {
    let input = env::args().nth(1).ok_or("capture path required")?;
    let bytes = fs::read(input).map_err(|e| e.to_string())?;
    let request: Request = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let Request::Capture { capture } = request else {
        return Err("CAPTURE_REQUIRED".into());
    };
    let object = capture.face_map["bindings"]
        .as_array()
        .and_then(|b| b.first())
        .and_then(|b| b["object_id"].as_u64())
        .ok_or("OBJECT_MISSING")?;
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let service = Service::open(root.path())?;
    let revision: Revision = serde_json::from_value(service.handle(Request::Capture { capture })?)
        .map_err(|e| e.to_string())?;
    let project = revision.study.project_id.clone();
    let pairs = |project_id: String, revision_id: String, object_id: u64, work_budget: u64| {
        Request::ResearchSurfacePairs {
            project_id,
            revision_id,
            object_id,
            work_budget,
        }
    };
    let request = pairs(
        project.clone(),
        revision.revision_id.clone(),
        object,
        40_000_000,
    );
    let wire = canonical(&request)?;
    let decoded: Request = serde_json::from_slice(&wire).map_err(|e| e.to_string())?;
    let reply = service.handle(decoded)?;
    let report: Value = serde_json::from_slice(&canonical(&reply)?).map_err(|e| e.to_string())?;
    if report["analysis_admitted"] != false
        || report["diagnostic"]["analysis_ready"] != false
        || report["qualification"] != "research_only_unqualified"
        || report["project_id"] != project
        || report["revision_id"] != revision.revision_id
        || report["source_surface_sha256"] != revision.surface.digest
        || report["face_map_sha256"] != revision.face_map.digest
        || report["object_id"] != object
        || report["work_budget"] != 40_000_000
    {
        return Err("PAIR_RESPONSE_INVALID".into());
    }
    let preflight = service.handle(Request::AnalysisPreflight {
        project_id: project.clone(),
        revision_id: revision.revision_id.clone(),
        material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
    })?;
    if preflight["admitted"] != false
        || preflight["surface_pair_diagnostic_available"] != true
        || !preflight["blockers"].as_array().is_some_and(|items| {
            items
                .iter()
                .any(|x| x == "SURFACE_SELF_INTERSECTION_NOT_CHECKED")
        })
    {
        return Err("PREFLIGHT_SCOPE_INVALID".into());
    }
    for bad in [
        pairs(id(), revision.revision_id.clone(), object, 100),
        pairs(project.clone(), id(), object, 100),
        pairs(project.clone(), revision.revision_id.clone(), u64::MAX, 100),
        pairs(project.clone(), revision.revision_id.clone(), object, 0),
        pairs(
            project.clone(),
            revision.revision_id.clone(),
            object,
            40_000_001,
        ),
        pairs(project.clone(), revision.revision_id.clone(), object, 1),
    ] {
        if service.handle(bad).is_ok() {
            return Err("PAIR_REFUSAL_FAILED".into());
        }
    }
    let reopened = Service::open(root.path())?;
    if reopened.handle(pairs(
        project.clone(),
        revision.revision_id.clone(),
        object,
        40_000_000,
    ))? != report
    {
        return Err("PAIR_REOPEN_MISMATCH".into());
    }
    let history_request = || Request::ResearchSurfacePairsHistory {
        project_id: project.clone(),
        revision_id: revision.revision_id.clone(),
    };
    let history = reopened.handle(history_request())?;
    let records = history["records"]
        .as_array()
        .ok_or("PAIR_HISTORY_MISSING")?;
    let hash = report["record_sha256"]
        .as_str()
        .ok_or("PAIR_RECORD_DIGEST_MISSING")?;
    if records.len() != 1
        || records[0]["record_sha256"] != hash
        || records[0]["recorded_at_ms"].as_u64().is_none_or(|t| t == 0)
        || records[0]["record"]["result"]["diagnostic"] != report["diagnostic"]
        || history["analysis_admitted"] != false
    {
        return Err("PAIR_HISTORY_INVALID".into());
    }
    let raw = reopened.handle(Request::Artifact {
        project_id: project.clone(),
        digest: hash.to_owned(),
    })?;
    let record_bytes: Vec<u8> =
        serde_json::from_value(raw["bytes"].clone()).map_err(|e| e.to_string())?;
    if digest(&record_bytes) != hash
        || serde_json::from_slice::<Value>(&record_bytes).map_err(|e| e.to_string())?
            != records[0]["record"]
    {
        return Err("PAIR_RECORD_BYTES_INVALID".into());
    }
    if reopened
        .handle(Request::ResearchSurfacePairsHistory {
            project_id: id(),
            revision_id: revision.revision_id.clone(),
        })
        .is_ok()
        || reopened
            .handle(Request::Artifact {
                project_id: id(),
                digest: hash.to_owned(),
            })
            .is_ok()
    {
        return Err("PAIR_HISTORY_PROJECT_ISOLATION_FAILED".into());
    }
    let mut capacity_checked = false;
    if report["diagnostic"]["triangle_count"]
        .as_u64()
        .is_some_and(|n| n <= 12)
    {
        let db = rusqlite::Connection::open(root.path().join("catalog.sqlite"))
            .map_err(|e| e.to_string())?;
        for n in 0..127 {
            db.execute("INSERT INTO surface_pair_records(project,revision,digest,created) VALUES(?1,?2,?3,0)",rusqlite::params![project,revision.revision_id,format!("{n:064x}")]).map_err(|e|e.to_string())?;
        }
        let refs_before: u64 = db
            .query_row(
                "SELECT COUNT(*) FROM refs WHERE project=?1",
                rusqlite::params![project],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if reopened.handle(pairs(
            project.clone(),
            revision.revision_id.clone(),
            object,
            40_000_000,
        ))? != report
        {
            return Err("PAIR_CAP_IDEMPOTENCE_FAILED".into());
        }
        let refusal = reopened
            .handle(pairs(
                project.clone(),
                revision.revision_id.clone(),
                object,
                39_999_999,
            ))
            .err()
            .ok_or("PAIR_CAP_ACCEPTED")?;
        if refusal != "SURFACE_PAIR_RECORD_LIMIT" {
            return Err("PAIR_CAP_REFUSAL_FAILED".into());
        }
        let refs_after: u64 = db
            .query_row(
                "SELECT COUNT(*) FROM refs WHERE project=?1",
                rusqlite::params![project],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if refs_before != refs_after {
            return Err("PAIR_CAP_REFERENCE_LEAK".into());
        }
        db.execute(
            "DELETE FROM surface_pair_records WHERE project=?1 AND revision=?2 AND digest!=?3",
            rusqlite::params![project, revision.revision_id, hash],
        )
        .map_err(|e| e.to_string())?;
        capacity_checked = true;
    }
    fs::write(reopened.store.path(hash)?, b"corrupt").map_err(|e| e.to_string())?;
    if reopened.handle(history_request()).is_ok()
        || reopened
            .handle(Request::Artifact {
                project_id: project,
                digest: hash.to_owned(),
            })
            .is_ok()
    {
        return Err("PAIR_RECORD_CORRUPTION_ACCEPTED".into());
    }
    println!(
        "{}",
        json!({"status":"passed","capture_sha256":digest(&bytes),"request_sha256":digest(&wire),"preflight":preflight,"report":report,"record":records[0]["record"],"reopen_verified":true,"record_retrieval_and_idempotence_verified":true,"record_project_isolation_verified":true,"record_corruption_refused":true,"record_capacity_checked":capacity_checked,"wrong_project_revision_object_and_budgets_refused":true,"scope":"in_process_protocol_only"})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
