//! Native engine and real in-process service; does not exercise socket or desktop.
use gendesign_contracts::{LoadCase, Objective, Region, RegionRole, Request, Study, VERSION};
use gendesign_service::Service;
use serde_json::{Value, json};
use solidcraft_engine::{
    Session,
    study::{Host, Task},
};
use std::{
    collections::BTreeMap,
    env, fs,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

type Replies = Arc<Mutex<BTreeMap<String, Result<Value, String>>>>;
struct InProcessHost {
    service: Service,
    replies: Replies,
}
impl Host for InProcessHost {
    fn submit(&self, task: Task) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let service = self.service.clone();
        let replies = self.replies.clone();
        std::thread::spawn(move || {
            let result = (|| {
                let req = task()?;
                let encoded = gendesign_contracts::canonical(&req)?;
                if encoded.len() > gendesign_contracts::MAX_REQUEST {
                    return Err("REQUEST_LIMIT".into());
                }
                let req: Request = serde_json::from_slice(&encoded).map_err(|e| e.to_string())?;
                let result = service.handle(req)?;
                serde_json::from_slice(&serde_json::to_vec(&result).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
            })();
            if let Ok(mut map) = replies.lock() {
                map.insert(key, result);
            }
        });
        Ok(ticket)
    }
    fn poll(&self, ticket: &str) -> Option<Result<Value, String>> {
        self.replies.lock().ok()?.remove(ticket)
    }
}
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
fn run() -> Result<(), String> {
    let output = env::args().nth(1).ok_or("new output directory required")?;
    fs::create_dir(&output).map_err(|e| e.to_string())?;
    let service = Service::open(&Path::new(&output).join("service"))?;
    let host = Arc::new(InProcessHost { service: service.clone(), replies: Default::default() });
    let mut s = Session::default();
    s.study.host = Some(host);
    let bracket = serde_json::from_str(include_str!("../../../examples/bracket.json")).map_err(|e| e.to_string())?;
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
    let map_digest = captured["result"]["face_map"]["digest"].as_str().ok_or("missing map")?.to_owned();
    let bytes = service.handle(Request::Artifact { project_id: study.project_id.clone(), digest: map_digest })?;
    let map: Vec<u8> = serde_json::from_value(bytes["bytes"].clone()).map_err(|e| e.to_string())?;
    let map: Value = serde_json::from_slice(&map).map_err(|e| e.to_string())?;
    if map["tessellation"]["tolerance_mm"] != 0.00025 {
        return Err("TOLERANCE_PROVENANCE_MISSING".into());
    }
    let object = map["bindings"].as_array().and_then(|v| v.first()).and_then(|v| v["object_id"].as_u64()).ok_or("object missing")?;
    let start_pairs = Instant::now();
    let pairs = execute(&mut s, "study.research_surface_pairs", json!({"object_id":object,"work_budget":40000000}))?;
    let pairs_dispatch_ms = start_pairs.elapsed().as_secs_f64() * 1000.;
    if execute(&mut s, "study.research_surface_pairs", json!({"object_id":object,"work_budget":40000000})).is_ok() {
        return Err("CONCURRENT_PAIR_ACCEPTED".into());
    }
    let pairs = await_ticket(&mut s, pairs["ticket"].as_str().ok_or("pair ticket")?)?;
    if pairs["result"]["revision_id"] != revision
        || pairs["result"]["source_surface_sha256"] != surface
        || pairs["result"]["analysis_admitted"] != false
        || pairs["result"]["diagnostic"]["analysis_ready"] != false
        || s.study.surface_pairs.as_ref() != Some(&pairs["result"])
    {
        return Err("PAIR_RESULT_INVALID".into());
    }
    let history = execute(&mut s, "study.list_surface_pair_history", json!({}))?;
    let history = await_ticket(&mut s, history["ticket"].as_str().ok_or("history ticket")?)?;
    if history["result"]["records"].as_array().is_none_or(|v| v.len() != 1 || v[0]["record_sha256"] != pairs["result"]["record_sha256"])
        || s.study.surface_pair_history.as_ref() != Some(&history["result"])
    {
        return Err("PAIR_HISTORY_INVALID".into());
    }
    let frame = json!([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);
    let check = execute(&mut s, "study.analysis_preflight", json!({"material_to_part":frame}))?;
    let reply = await_ticket(&mut s, check["ticket"].as_str().ok_or("missing ticket")?)?;
    if reply["result"]["revision_id"] != revision
        || reply["result"]["surface_sha256"] != surface
        || reply["result"]["admitted"] != false
        || reply["result"]["analysis_available"] != false
    {
        return Err("PREFLIGHT_IDENTITY_OR_ADMISSION_INVALID".into());
    }
    let reasons = reply["result"]["material"]["assessment"]["reasons"].as_array().ok_or("MATERIAL_ASSESSMENT_MISSING")?;
    if !reasons.contains(&json!("isotropic_symmetry_assumed")) || !reasons.contains(&json!("shear_modulus_derived_from_young_and_poisson")) {
        return Err("MATERIAL_ASSUMPTIONS_MISSING".into());
    }
    let status = execute(&mut s, "study.status", json!({"operation":"revisions"}))?;
    await_ticket(&mut s, status["ticket"].as_str().ok_or("missing status ticket")?)?;
    if s.study.readiness.as_ref() != Some(&reply["result"]) || s.study.readiness_study_id.as_deref() != Some(&study.study_id) {
        return Err("PREFLIGHT_NOT_RETAINED".into());
    }
    let process = gendesign_contracts::canonical(&study.process_profile)?;
    let raw = b"synthetic fixture, not a physical measurement\n";
    let raw_sha = gendesign_contracts::digest(raw);
    let dataset_id = gendesign_contracts::id();
    let dataset: gendesign_contracts::calibration::CalibrationDataset = serde_json::from_value(json!({
        "schema_version":1,"dataset_id":dataset_id,
        "process":{"digest":gendesign_contracts::digest(&process),"role":"process_profile","media_type":"application/json","bytes":process.len()},
        "specimens":[{"schema_version":1,"specimen_id":gendesign_contracts::id(),"process_sha256":gendesign_contracts::digest(&process),"measurement":{"digest":raw_sha,"role":"raw_measurements","media_type":"text/csv","bytes":raw.len()},"origin":"converted_measurement_file","source_title":"synthetic fixture","test_method":"test only","known_issues":[]}]
    })).map_err(|e|e.to_string())?;
    service.handle(Request::CalibrationRegister {
        project_id: study.project_id.clone(),
        revision_id: revision.clone(),
        dataset: Box::new(dataset),
        raw: BTreeMap::from([(raw_sha.clone(), raw.to_vec())]),
    })?;
    let claim = json!({"raw_sha256":raw_sha,"temperature_min_k":290.,"temperature_max_k":300.,"max_load_duration_s":2.,"inferred_constants":[]});
    let screened =
        execute(&mut s, "study.calibration_preflight", json!({"dataset_id":dataset_id,"material_to_part":frame,"claimed_envelope":claim}))?;
    let screened = await_ticket(&mut s, screened["ticket"].as_str().ok_or("missing ticket")?)?;
    if screened["result"]["assessment"]["calibration_applicability"] != "provisional"
        || screened["result"]["admitted"] != false
        || screened["result"]["dataset_id"] != dataset_id
    {
        return Err("CALIBRATION_SCREEN_INVALID".into());
    }
    let mut outside = claim.clone();
    outside["temperature_min_k"] = json!(310.);
    outside["temperature_max_k"] = json!(320.);
    let screened =
        execute(&mut s, "study.calibration_preflight", json!({"dataset_id":dataset_id,"material_to_part":frame,"claimed_envelope":outside}))?;
    let screened = await_ticket(&mut s, screened["ticket"].as_str().ok_or("missing ticket")?)?;
    if screened["result"]["assessment"]["calibration_applicability"] != "outside_envelope" || screened["result"]["admitted"] != false {
        return Err("CALIBRATION_OUTSIDE_SCREEN_INVALID".into());
    }
    let mut edited = study.clone();
    edited.title = "Edited after capture".into();
    execute(&mut s, "study.edit", json!({"study":edited}))?;
    if execute(&mut s, "study.calibration_preflight", json!({"dataset_id":dataset_id,"material_to_part":frame,"claimed_envelope":claim})).is_ok() {
        return Err("STALE_CALIBRATION_SCREEN_ACCEPTED".into());
    }
    if execute(&mut s, "study.research_surface_pairs", json!({"object_id":object,"work_budget":40000000})).is_ok() {
        return Err("STALE_PAIR_ACCEPTED".into());
    }
    if execute(&mut s, "study.list_surface_pair_history", json!({})).is_ok() {
        return Err("STALE_HISTORY_ACCEPTED".into());
    }
    let history = execute(&mut s, "study.list_surface_pair_history", json!({"revision_id":revision}))?;
    let history = await_ticket(&mut s, history["ticket"].as_str().ok_or("historical history ticket")?)?;
    if history["historical"] != true || history["result"]["records"].as_array().is_none_or(|v| v.len() != 1) {
        return Err("HISTORICAL_PAIR_HISTORY_INVALID".into());
    }
    if execute(&mut s, "study.analysis_preflight", json!({"material_to_part":frame})).is_ok() {
        return Err("STALE_CAPTURE_ACCEPTED".into());
    }
    let historical = execute(&mut s, "study.analysis_preflight", json!({"revision_id":revision,"material_to_part":frame}))?;
    let historical = await_ticket(&mut s, historical["ticket"].as_str().ok_or("missing ticket")?)?;
    if historical["historical"] != true || historical["result"]["revision_id"] != revision {
        return Err("HISTORICAL_RESULT_INVALID".into());
    }
    let reopened = Service::open(&Path::new(&output).join("service"))?;
    let revisions = reopened.handle(Request::Revisions { project_id: study.project_id, study_id: study.study_id })?;
    if revisions["revisions"].as_array().is_none_or(|a| a.len() != 1 || a[0]["revision_id"] != revision) {
        return Err("REVISION_REOPEN_FAILED".into());
    }
    let result = json!({"surface_sha256":surface,"revision_id":revision,"dispatch_milliseconds":dispatch_ms,
        "surface_pairs":pairs["result"],"pair_history_retained":true,"stale_implicit_history_refused":true,"historical_history_retrieved":true,"pair_dispatch_ms":pairs_dispatch_ms,"stale_implicit_pair_refused":true,"capture_and_preflight_async":true,"tolerance_provenance_retained":true,"stale_implicit_revision_refused":true,
        "explicit_historical_revision_inspected":true,"revision_reopened":true,"preflight_admitted":false,"readiness_retained_after_status":true,"isotropic_assumptions_visible":true,"blockers":reply["result"]["blockers"],
        "calibration_screen_in_range_and_outside":true,"calibration_stale_implicit_revision_refused":true,"qualification":"in_process_engine_and_service_only"});
    fs::write(Path::new(&output).join("result.json"), serde_json::to_vec_pretty(&result).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!("{result}");
    Ok(())
}
fn main() -> Result<(), String> {
    solidcraft_engine_app::install();
    run()
}
