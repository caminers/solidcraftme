//! Stage 3 M4 headless host generation run; requires a separately running gendesign service
//! (`GENDESIGN_SOCKET`). Usage: generation_workflow OUTPUT_DIR SPEC_JSON [--cancel-at N]
//! [--threads N]. The spec's mesh bodies are inserted as design bodies, the study takes its
//! setup from the spec (`study.generation_from_spec`), faces are also picked on the inserted
//! bodies to compare their selectors with the spec's, and the run is captured, generated,
//! (cancelled and resumed), listed, imported and exported through study commands.
use gendesign_contracts::{Objective, Study, VERSION};
use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_gendesign_client as study_client;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

fn call(s: &mut Session, id: &str, p: Value) -> Result<Value, String> {
    s.execute(id, &p).map_err(|e| format!("{id}: {e}"))
}
fn wait(s: &mut Session, id: &str, p: Value, limit: Duration) -> Result<Value, String> {
    let ticket = call(s, id, p)?["ticket"].as_str().ok_or("Missing ticket")?.to_owned();
    let start = Instant::now();
    loop {
        let result = call(s, "study.poll", json!({"ticket":ticket}))?;
        if result["pending"] == false {
            if result["superseded"] == true {
                return Err(format!("{id}: reply superseded"));
            }
            return Ok(result["result"].clone());
        }
        if start.elapsed() > limit {
            return Err(format!("{id}: host request timed out"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
/// Poll progress until the job is terminal; cancel once the iteration reaches `cancel_at`.
fn follow(s: &mut Session, job: &str, cancel_at: Option<u64>, log: &mut Vec<Value>) -> Result<Value, String> {
    let start = Instant::now();
    let mut cancelled = false;
    loop {
        let p = wait(s, "study.generation_progress", json!({"job_id":job}), Duration::from_secs(60))?;
        let state = p["job"]["state"].as_str().unwrap_or("").to_owned();
        let it = p["progress"]["iteration"].as_u64();
        if log.last().is_none_or(|l: &Value| l["iteration"] != json!(it) || l["state"] != json!(state)) {
            log.push(
                json!({"t_s": start.elapsed().as_secs_f64(), "state": state, "iteration": it, "previews": p["previews"].as_array().map(Vec::len)}),
            );
        }
        if matches!(state.as_str(), "completed" | "failed" | "cancelled" | "interrupted") {
            return Ok(p);
        }
        if let (Some(n), Some(it)) = (cancel_at, it)
            && it >= n
            && !cancelled
        {
            wait(s, "study.cancel", json!({"job_id":job}), Duration::from_secs(60))?;
            cancelled = true;
        }
        if start.elapsed() > Duration::from_secs(3 * 3600) {
            return Err("generation timed out".into());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn main() -> Result<(), String> {
    solidcraft_engine_app::install();
    study_client::install();
    let args: Vec<String> = std::env::args().collect();
    let out = PathBuf::from(args.get(1).ok_or("Usage: generation_workflow OUTPUT_DIR SPEC_JSON [--cancel-at N] [--threads N]")?);
    let spec_path = PathBuf::from(args.get(2).ok_or("SPEC_JSON required")?);
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<u64>().ok());
    let cancel_at = flag("--cancel-at");
    let threads = flag("--threads").unwrap_or(8);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let spec: Value = serde_json::from_slice(&std::fs::read(&spec_path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let dir = spec_path.parent().unwrap_or(Path::new("."));
    let mut s = Session::default();
    let mut evidence = json!({"spec": spec_path, "threads": threads, "cancel_at": cancel_at});
    for key in ["mesh_design_space", "mesh_preserve", "mesh_obstacles"] {
        for b in spec[key].as_array().cloned().unwrap_or_default() {
            let file = dir.join(b["file"].as_str().ok_or("mesh body file")?);
            call(&mut s, "file.insert_mesh", json!({"path": file.to_string_lossy()}))?;
        }
    }
    let names: Vec<String> = s.world_state().map_err(|e| e.to_string())?.bodies.iter().map(|b| b.name.clone()).collect();
    evidence["design_bodies"] = json!(names);
    let study = Study {
        schema_version: VERSION,
        project_id: gendesign_contracts::id(),
        study_id: gendesign_contracts::id(),
        title: spec["name"].as_str().unwrap_or("part").into(),
        regions: vec![],
        load_cases: vec![],
        process_profile: json!({"schema_version":1,"provisional":true,"printer":null,"material":null,"slicer":null}),
        material_card: None,
        objective: Objective { kind: "minimum_compliance".into(), material_fraction: 0.5 },
        service_temperature_k: 293.15,
        load_duration_s: 0.,
        build_rotation: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        generation: None,
    };
    call(&mut s, "study.create", json!({"study": study}))?;
    call(&mut s, "study.generation_from_spec", json!({"path": spec_path.to_string_lossy()}))?;
    // Picks on the inserted mesh bodies, compared with the spec's selectors.
    let mut picks = Vec::new();
    for (region, body, point) in [
        ("foot_underside", "foot", [0.0, 20.0, 0.0]),
        ("mating_face", "motor_plate", [0.0, 0.0, 45.0]),
        ("m3_wall_0", "motor_plate", [-15.5 + 1.7, 2.5, 45.5]),
        ("pilot_bore", "motor_plate", [0.0, 2.5, 61.0 - 11.5]),
        ("m5_wall_0", "foot", [-20.0 + 2.75, 22.0, 2.5]),
    ] {
        let name = format!("picked {region}");
        let sel = call(&mut s, "select.set", json!({"items":[{"type":"face","body":body,"point":point}]}));
        let bound = sel.and_then(|_| call(&mut s, "study.generation_face", json!({"use":"interface","name":name})));
        let setup = s.doc.gendesign_study.as_ref().and_then(|st| st.generation.clone()).ok_or("setup")?;
        let picked = setup.faces.iter().find(|f| f.name == name).map(|f| f.selector.clone());
        let expected = spec["regions"][region].clone();
        picks.push(
            json!({"region": region, "body": body, "point": point, "ok": bound.is_ok(), "error": bound.err(), "picked": picked, "spec": expected}),
        );
        if setup.faces.iter().any(|f| f.name == name) {
            call(&mut s, "study.generation_remove", json!({"face": name}))?;
        }
    }
    call(&mut s, "select.clear", json!({}))?;
    evidence["picks"] = json!(picks);
    let chord = spec["chord_mm"].as_f64().unwrap_or(0.005);
    let captured = wait(&mut s, "study.capture", json!({"tessellation_tolerance_mm": chord}), Duration::from_secs(120))?;
    evidence["revision_id"] = captured["revision_id"].clone();
    evidence["historical_after_capture"] = call(&mut s, "study.inspect", json!({}))?["historical"].clone();
    let request = call(&mut s, "study.generation_request", json!({}))?;
    evidence["historical_after_request"] = call(&mut s, "study.inspect", json!({}))?["historical"].clone();
    std::fs::write(out.join("generation-request.json"), serde_json::to_vec_pretty(&request).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let limits = json!({"threads": threads, "wall_s": 7200, "virtual_bytes": 16u64 << 30, "file_bytes": 1u64 << 30});
    let submitted = wait(&mut s, "study.generate", json!({"limits": limits}), Duration::from_secs(60))?;
    let job = submitted["job_id"].as_str().ok_or("job id")?.to_owned();
    evidence["job_id"] = json!(job);
    let mut log = Vec::new();
    let mut last = follow(&mut s, &job, cancel_at, &mut log)?;
    if cancel_at.is_some() {
        evidence["cancelled"] = last.clone();
        if last["job"]["state"] != "cancelled" {
            return Err(format!("expected a cancelled job: {}", last["job"]));
        }
        wait(&mut s, "study.generation_resume", json!({"job_id":job}), Duration::from_secs(60))?;
        last = follow(&mut s, &job, None, &mut log)?;
    }
    evidence["progress_log"] = json!(log);
    evidence["final_progress"] =
        json!({"job": last["job"], "progress": last["progress"], "previews": last["previews"], "work_dir": last["work_dir"]});
    if last["job"]["state"] != "completed" {
        std::fs::write(out.join("host-generation-evidence.json"), serde_json::to_vec_pretty(&evidence).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        return Err(format!("generation did not complete: {}", last["job"]));
    }
    wait(&mut s, "study.status", json!({"operation":"jobs"}), Duration::from_secs(60))?;
    let result = wait(&mut s, "study.results", json!({"job_id":job}), Duration::from_secs(60))?;
    evidence["outcome"] = result["candidate"]["generation"].clone();
    let before = s.world_state().map_err(|e| e.to_string())?.bodies.len();
    wait(&mut s, "study.import_candidate", json!({"job_id":job}), Duration::from_secs(120))?;
    let after = s.world_state().map_err(|e| e.to_string())?.bodies.len();
    call(&mut s, "edit.undo", json!({}))?;
    let undone = s.world_state().map_err(|e| e.to_string())?.bodies.len();
    call(&mut s, "edit.redo", json!({}))?;
    evidence["import"] = json!({"bodies_before": before, "after": after, "after_undo": undone});
    if after <= before || undone != before {
        return Err("import / undo did not change the body count as expected".into());
    }
    let export = out.join("export");
    wait(&mut s, "study.export", json!({"path": export.to_string_lossy()}), Duration::from_secs(120))?;
    evidence["export"] = json!(export);
    evidence["passed"] = json!(true);
    std::fs::write(out.join("host-generation-evidence.json"), serde_json::to_vec_pretty(&evidence).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    println!("{}", serde_json::to_string_pretty(&evidence["outcome"]).unwrap_or_default());
    Ok(())
}
