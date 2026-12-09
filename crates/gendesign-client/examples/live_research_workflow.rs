//! Headless native engine, real Unix socket, service and research worker. Synthetic research only.
use gendesign_contracts::{LoadCase, Objective, Region, RegionRole, Study, VERSION};
use serde_json::{Value, json};
use solidcraft_engine::Session;
use solidcraft_gendesign_client as study_client;
use std::{
    env, fs,
    path::Path,
    time::{Duration, Instant},
};
fn execute(s: &mut Session, name: &str, params: Value) -> Result<Value, String> {
    s.execute(name, &params).map_err(|e| e.to_string())
}
fn await_ticket(s: &mut Session, ticket: &str) -> Result<Value, String> {
    let start = Instant::now();
    loop {
        let reply = execute(s, "study.poll", json!({"ticket":ticket}))?;
        if reply["pending"] == false {
            return Ok(reply);
        }
        if start.elapsed() > Duration::from_secs(60) {
            return Err("ASYNC_TIMEOUT".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn call(s: &mut Session, name: &str, params: Value) -> Result<Value, String> {
    let request = execute(s, name, params)?;
    await_ticket(s, request["ticket"].as_str().ok_or("TICKET_MISSING")?)
}
fn run() -> Result<(), String> {
    let output = env::args().nth(1).ok_or("new absolute output directory required")?;
    if !Path::new(&output).is_absolute() {
        return Err("OUTPUT_MUST_BE_ABSOLUTE".into());
    }
    if env::var_os("GENDESIGN_SOCKET").is_none() {
        return Err("GENDESIGN_SOCKET_REQUIRED".into());
    }
    fs::create_dir(&output).map_err(|e| e.to_string())?;
    study_client::install();
    let mut s = Session::default();
    let bracket = json!({"commands":[{"command":"sketch.create","params":{"plane":"XY","name":"Profile"}},{"command":"sketch.line","params":{"points":[[0,0],[10,0],[10,10],[0,10]],"closed":true,"ids":["a","b","c","d"]}},{"command":"sketch.finish","params":{}},{"command":"solid.extrude","params":{"distance":10,"body_name":"Bracket"}}]});
    s.run_script(&bracket).map_err(|e| e.to_string())?;
    let faces = execute(&mut s, "model.faces", json!({"body":"Bracket"}))?;
    let valid: Vec<_> = faces["faces"].as_array().ok_or("missing faces")?.iter().filter(|f| f["exact"] == true).collect();
    let support = valid.first().and_then(|f| f["name"].as_str()).ok_or("support missing")?;
    let load = valid.get(1).and_then(|f| f["name"].as_str()).ok_or("load missing")?;
    let study = Study {
        schema_version: VERSION,
        project_id: gendesign_contracts::id(),
        study_id: gendesign_contracts::id(),
        title: "Preflight exercise".into(),
        regions: vec![
            Region { name: "support".into(), body: "Bracket".into(), face: support.into(), role: RegionRole::Support },
            Region { name: "load".into(), body: "Bracket".into(), face: load.into(), role: RegionRole::Load },
        ],
        load_cases: vec![
            LoadCase { name: "support".into(), region: "support".into(), force_n: [0.; 3], fixed_dofs: [true; 3] },
            LoadCase { name: "load".into(), region: "load".into(), force_n: [0., -10., 0.], fixed_dofs: [false; 3] },
        ],
        process_profile: json!({"schema_version":1,"provisional":true}),
        material_card: Some(
            json!({"schema_version":1,"designation":"synthetic fixture","family":"other","sources":[{"id":"fixture"}],"properties":[{"data":{"kind":"elasticity","model":{"symmetry":"isotropic","young_modulus_pa":2e9,"poisson_ratio":0.25}},"source_id":"fixture"}]}),
        ),
        objective: Objective { kind: "minimum_compliance".into(), material_fraction: 0.5 },
        service_temperature_k: 293.15,
        load_duration_s: 1.,
        build_rotation: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        generation: None,
    };
    execute(&mut s, "study.create", json!({"study":study}))?;
    let start = Instant::now();
    let capture = execute(&mut s, "study.capture", json!({"tessellation_tolerance_mm":0.00025}))?;
    let dispatch_ms = start.elapsed().as_secs_f64() * 1000.;
    let captured = await_ticket(&mut s, capture["ticket"].as_str().ok_or("missing ticket")?)?;
    let revision = captured["result"]["revision_id"].as_str().ok_or("missing revision")?.to_owned();
    let surface = captured["result"]["surface"]["digest"].as_str().ok_or("missing surface")?.to_owned();
    let listed = call(&mut s, "study.list_research_objects", json!({}))?;
    let object = listed["result"]["objects"].as_array().and_then(|v| v.first()).and_then(|v| v["object_id"].as_u64()).ok_or("OBJECT_MISSING")?;
    if listed["result"]["revision_id"] != revision {
        return Err("OBJECT_REVISION_INVALID".into());
    }
    let mesh = Path::new(&output).join("mesh.json");
    let generated = call(&mut s, "study.generate_research_cuboid_mesh", json!({"path":mesh,"object_id":object,"divisions":[2,2,2]}))?;
    if generated["result"]["revision_id"] != revision || generated["result"]["analysis_admitted"] != false {
        return Err("MESH_INVALID".into());
    }
    let spec = Path::new(&output).join("spec.json");
    fs::write(&spec,gendesign_contracts::canonical(&json!({"schema_version":1,"material":{"young_moduli_pa":[2e9,2e9,2e9],"shear_moduli_pa":[8e8,8e8,8e8],"poisson_ratios":[0.25,0.25,0.25],"material_to_part":[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]},"surface_weld_tolerance_m":1e-9,"plane_tolerance_m":1e-9,"moment_origin_m":[0.,0.,0.],"cases":[{"name":"service","load_case_name":"load","support_case_name":"support"}]}))?).map_err(|e|e.to_string())?;
    let input = Path::new(&output).join("input.json");
    let prepared = call(
        &mut s,
        "study.prepare_research_cuboid",
        json!({"mesh":mesh,"source":spec,"destination":input,"mesh_tolerance_m":1e-9,"require_rectilinear_partition":true,"include_captured_cuboid_guard":true}),
    )?;
    if prepared["result"]["revision_id"] != revision
        || prepared["result"]["mesh_screen_policy"]["near_node_tolerance_m"] != 1e-9
        || prepared["result"]["mesh_screen_policy"]["require_rectilinear_partition"] != true
        || prepared["result"]["captured_cuboid_guard"] != true
        || prepared["result"]["analysis_admitted"] != false
    {
        return Err("PREPARATION_INVALID".into());
    }
    let submitted = call(&mut s, "study.research_submit", json!({"path":input,"idempotency_key":gendesign_contracts::id()}))?;
    let job = submitted["result"]["job_id"].as_str().ok_or("JOB_MISSING")?.to_owned();
    let start = Instant::now();
    let status = loop {
        let status = call(&mut s, "study.research_status", json!({"job_id":job}))?;
        match status["result"]["state"].as_str() {
            Some("completed") => break status,
            Some("failed" | "interrupted" | "cancelled") => return Err(format!("JOB_FAILED: {status}")),
            _ => (),
        }
        if start.elapsed() > Duration::from_secs(180) {
            return Err("JOB_TIMEOUT".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    if status["result"]["revision_id"] != revision || status["result"]["analysis_admitted"] != false {
        return Err("STATUS_IDENTITY_INVALID".into());
    }
    let screen = call(&mut s, "study.screen_research_job_mesh", json!({"tolerance_m":1e-9}))?;
    if screen["result"]["screen_passed"] != true || screen["result"]["job_id"] != job || screen["result"]["host_revision_status"] != "current" {
        return Err("SCREEN_INVALID".into());
    }
    let bundle = Path::new(&output).join("bundle");
    let exported = call(&mut s, "study.research_export", json!({"path":bundle}))?;
    if exported["result"]["verified"] != true || exported["result"]["study_id"] != study.study_id {
        return Err("EXPORT_INVALID".into());
    }
    let verified = gendesign_artifacts::research_multicase_bundle::verify_bundle(&bundle)?;
    let summary = call(&mut s, "study.inspect_research_summary", json!({"path":bundle,"case_id":"service"}))?;
    if summary["result"]["revision_id"] != revision
        || summary["result"]["project_id"] != study.project_id
        || summary["result"]["host_revision_status"] != "current"
        || summary["result"]["analysis_admitted"] != false
    {
        return Err("SUMMARY_INVALID".into());
    }
    if summary["result"]["mesh_policy_status"] != "required" || summary["result"]["mesh_screen_policy"]["require_rectilinear_partition"] != true {
        return Err("SUMMARY_POLICY_INVALID".into());
    }
    if summary["result"]["cuboid_guard_status"] != "declared"
        || summary["result"]["cuboid_guard"]["object_id"] != object
        || summary["result"]["cuboid_guard"]["require_complete_boundary_replay"] != true
    {
        return Err("SUMMARY_GUARD_INVALID".into());
    }
    let field = call(&mut s, "study.inspect_research_field", json!({"path":bundle,"case_id":"service","quantity":"stress","record_index":0}))?;
    if field["result"]["quantity"] != "stress"
        || field["result"]["units"] != "Pa"
        || field["result"]["mesh_entity"]["cell_index"] != 0
        || field["result"]["host_revision_status"] != "current"
        || field["result"]["analysis_admitted"] != false
    {
        return Err("FIELD_INVALID".into());
    }
    let mut edited = study.clone();
    edited.title = "Later revision".into();
    execute(&mut s, "study.edit", json!({"study":edited}))?;
    let later = call(&mut s, "study.capture", json!({"tessellation_tolerance_mm":0.00025}))?;
    let later_revision = later["result"]["revision_id"].as_str().ok_or("LATER_REVISION_MISSING")?.to_owned();
    if later_revision == revision {
        return Err("LATER_REVISION_NOT_DISTINCT".into());
    }
    let historical = call(&mut s, "study.inspect_research_summary", json!({"path":bundle,"case_id":"service"}))?;
    let historical_field =
        call(&mut s, "study.inspect_research_field", json!({"path":bundle,"case_id":"service","quantity":"stress","record_index":0}))?;
    if historical["result"]["revision_id"] != revision
        || historical["result"]["host_revision_status"] != "historical_or_changed"
        || historical_field["result"]["revision_id"] != revision
        || historical_field["result"]["host_revision_status"] != "historical_or_changed"
    {
        return Err("HISTORICAL_IDENTITY_INVALID".into());
    }
    let saved = solidcraft_io::write_design(&s.doc).map_err(|e| e.to_string())?;
    let saved_path = Path::new(&output).join("reopened.solidcraft");
    fs::write(&saved_path, &saved).map_err(|e| e.to_string())?;
    let doc = solidcraft_io::read_design(&fs::read(&saved_path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if doc.gendesign_study.as_ref() != s.doc.gendesign_study.as_ref() {
        return Err("STUDY_REOPEN_MISMATCH".into());
    }
    let mut reopened = Session::new(doc);
    reopened.study.host = s.study.host.clone();
    let reopened_summary = call(&mut reopened, "study.inspect_research_summary", json!({"path":bundle,"case_id":"service"}))?;
    if reopened_summary["result"]["revision_id"] != revision
        || reopened_summary["result"]["host_revision_status"] != "unknown"
        || reopened_summary["result"]["mesh_policy_status"] != "required"
        || reopened_summary["result"]["mesh_screen_policy"]["require_rectilinear_partition"] != true
        || reopened_summary["result"]["cuboid_guard_status"] != "declared"
        || reopened_summary["result"]["cuboid_guard"]["require_complete_boundary_replay"] != true
    {
        return Err("REOPENED_SUMMARY_IDENTITY_INVALID".into());
    }
    let reopened_capture = call(&mut reopened, "study.capture", json!({"tessellation_tolerance_mm":0.00025}))?;
    let reopened_revision = reopened_capture["result"]["revision_id"].as_str().ok_or("REOPENED_REVISION_MISSING")?.to_owned();
    if reopened_revision == revision {
        return Err("REOPENED_REVISION_NOT_DISTINCT".into());
    }
    let reopened_historical =
        call(&mut reopened, "study.inspect_research_field", json!({"path":bundle,"case_id":"service","quantity":"stress","record_index":0}))?;
    if reopened_historical["result"]["revision_id"] != revision
        || reopened_historical["result"]["host_revision_status"] != "historical_or_changed"
        || reopened_historical["result"]["values"] != field["result"]["values"]
    {
        return Err("REOPENED_FIELD_IDENTITY_INVALID".into());
    }
    let result = json!({"qualification":"live_socket_headless_research_only","project_id":study.project_id,"study_id":study.study_id,"revision_id":revision,"surface_sha256":surface,"job_id":job,"capture_dispatch_ms":dispatch_ms,"status":status["result"],"screen":screen["result"],"export":exported["result"],"verified_bundle":verified,"summary":summary["result"],"field":field["result"],"later_revision_id":later_revision,"historical_summary":historical["result"],"historical_field":historical_field["result"],"reopened_source_sha256":gendesign_contracts::digest(&saved),"reopened_revision_id":reopened_revision,"reopened_summary":reopened_summary["result"],"reopened_historical_field":reopened_historical["result"]});
    fs::write(Path::new(&output).join("result.json"), gendesign_contracts::canonical(&result)?).map_err(|e| e.to_string())?;
    println!("{}", result);
    Ok(())
}
fn main() -> Result<(), String> {
    solidcraft_engine_app::install();
    run()
}
