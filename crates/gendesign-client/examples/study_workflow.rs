//! Real headless Stage 1 acceptance exercise; requires a separately running gendesign service.
use gendesign_contracts::{LoadCase, Objective, Region, RegionRole, Study, VERSION};
use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_gendesign_client as study_client;
use std::{
    path::Path,
    time::{Duration, Instant},
};

fn call(s: &mut Session, id: &str, p: Value) -> Result<Value, String> {
    s.execute(id, &p).map_err(|e| e.to_string())
}
fn wait(s: &mut Session, id: &str, p: Value) -> Result<Value, String> {
    let ticket = call(s, id, p)?["ticket"].as_str().ok_or("Missing ticket")?.to_owned();
    let start = Instant::now();
    loop {
        let result = call(s, "study.poll", json!({"ticket":ticket}))?;
        if result["pending"] == false {
            return Ok(result["result"].clone());
        }
        if start.elapsed() > Duration::from_secs(40) {
            return Err("Host request timed out".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn require(condition: bool, message: &str) -> Result<(), String> {
    if condition { Ok(()) } else { Err(message.into()) }
}
fn main() -> Result<(), String> {
    solidcraft_engine_app::install();
    study_client::install();
    let folder = std::env::args().nth(1).ok_or("Usage: study_workflow OUTPUT_DIR")?;
    let out = Path::new(&folder);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut s = Session::default();
    let script: Value = serde_json::from_str(include_str!("../../../examples/bracket.json")).map_err(|e| e.to_string())?;
    s.run_script(&script).map_err(|e| e.to_string())?;
    let face_reply = call(&mut s, "model.faces", json!({"body":"Bracket"}))?;
    let faces: Vec<_> = face_reply["faces"].as_array().ok_or("Missing faces")?.iter().filter(|f| f["exact"] == true).collect();
    let support = faces.first().and_then(|f| f["name"].as_str()).ok_or("Missing exact support face")?;
    let load = faces.get(1).and_then(|f| f["name"].as_str()).ok_or("Missing exact load face")?;
    let study = Study {
        schema_version: VERSION,
        project_id: gendesign_contracts::id(),
        study_id: gendesign_contracts::id(),
        title: "Stage 1 bracket fixture".into(),
        regions: vec![
            Region { name: "support".into(), body: "Bracket".into(), face: support.into(), role: RegionRole::Support },
            Region { name: "load".into(), body: "Bracket".into(), face: load.into(), role: RegionRole::Load },
        ],
        load_cases: vec![
            LoadCase { name: "mount".into(), region: "support".into(), force_n: [0.; 3], fixed_dofs: [true; 3] },
            LoadCase { name: "service".into(), region: "load".into(), force_n: [0., -10., 0.], fixed_dofs: [false; 3] },
        ],
        process_profile: json!({"schema_version":1,"provisional":true,"printer":{"id":"reference-fixture"},"material":{"id":"synthetic-not-design-data"},"slicer":null}),
        material_card: None,
        objective: Objective { kind: "minimum_compliance".into(), material_fraction: 0.5 },
        service_temperature_k: 293.15,
        load_duration_s: 1.,
        build_rotation: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        generation: None,
    };
    call(&mut s, "study.create", json!({"study":study}))?;
    let saved = out.join("bracket.solidcraft");
    call(&mut s, "file.save_as", json!({"path":saved.to_str(),"format":"json"}))?;
    let revision = wait(&mut s, "study.capture", json!({}))?;
    let submitted = wait(&mut s, "study.solve", json!({"idempotency_key":"headless-stage1","delay_ms":500}))?;
    let duplicate = wait(&mut s, "study.solve", json!({"idempotency_key":"headless-stage1","delay_ms":500}))?;
    require(submitted["job_id"] == duplicate["job_id"], "Submission duplicated")?;
    let start = Instant::now();
    loop {
        let state = wait(&mut s, "study.status", json!({}))?;
        if state["state"] == "completed" {
            break;
        }
        if state["state"] == "failed" || start.elapsed() > Duration::from_secs(20) {
            return Err(format!("Job failed: {state}"));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let outcome = wait(&mut s, "study.results", json!({}))?;
    require(outcome["candidate"]["evidence"]["numerical"] == "not_run", "Mock claimed analysis")?;
    let mut edited = study.clone();
    edited.title = "Edited after capture".into();
    call(&mut s, "study.edit", json!({"study":edited}))?;
    require(call(&mut s, "study.inspect", json!({}))?["historical"] == true, "Historical result not marked")?;
    let later = wait(&mut s, "study.capture", json!({}))?;
    require(later["revision_id"] != revision["revision_id"], "New capture replaced an immutable revision")?;
    wait(&mut s, "study.results", json!({}))?;
    require(call(&mut s, "study.inspect", json!({}))?["historical"] == true, "A newer capture hid the outcome's historical inputs")?;
    wait(&mut s, "study.export", json!({"path":out.join("exact-export").to_str()}))?;
    let body_count = s.world_state().map_err(|e| e.to_string())?.bodies.len();
    wait(&mut s, "study.import_candidate", json!({}))?;
    require(s.world_state().map_err(|e| e.to_string())?.bodies.len() > body_count, "Candidate was not imported")?;
    call(&mut s, "edit.undo", json!({}))?;
    require(s.world_state().map_err(|e| e.to_string())?.bodies.len() == body_count, "Import undo failed")?;
    call(&mut s, "edit.redo", json!({}))?;
    require(s.world_state().map_err(|e| e.to_string())?.bodies.len() > body_count, "Import redo failed")?;
    let mut reopened = Session::default();
    call(&mut reopened, "doc.open", json!({"path":saved.to_str()}))?;
    require(reopened.doc.gendesign_study.as_ref() == Some(&study), "Saved study did not reopen")?;
    wait(&mut reopened, "study.status", json!({"operation":"jobs"}))?;
    wait(&mut reopened, "study.status", json!({"operation":"revisions"}))?;
    let reconnected = wait(&mut reopened, "study.results", json!({}))?;
    require(outcome["candidate"]["candidate_id"] == reconnected["candidate"]["candidate_id"], "Reconnect changed candidate")?;
    let report = json!({"host_commit":gendesign_contracts::HOST_COMMIT,"study":study,"revision":revision,"job":submitted,"candidate":outcome["candidate"],"import_undo_redo":true,"historical_inputs":true,"saved_study_reopened":true,"reconnected_same_candidate":true});
    std::fs::write(out.join("headless-evidence.json"), serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!("{}", serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?);
    Ok(())
}
