//! Real native engine, local service and native bundle adapter; no socket or desktop.
use gendesign_contracts::{LoadCase, Objective, Region, RegionRole, Request, Study, VERSION};
use gendesign_service::Service;
use serde_json::{Value, json};
use solidcraft_engine::{
    Session,
    study::{Host, Task},
};
use solidcraft_gendesign_client as study_client;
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
    fn export_research(&self, project: String, study: String, job: String, destination: String) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let service = self.service.clone();
        let replies = self.replies.clone();
        std::thread::spawn(move || {
            let result = gendesign_artifacts::research_remote_export::export(&project, &job, Some(&study), Path::new(&destination), |request| {
                service.handle(request)
            })
            .map(|mut value| {
                value["path"] = json!(destination);
                value
            });
            if let Ok(mut map) = replies.lock() {
                map.insert(key, result);
            }
        });
        Ok(ticket)
    }
    fn export_research_with_surface(
        &self,
        project: String,
        study: String,
        job: String,
        destination: String,
        record: String,
    ) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let service = self.service.clone();
        let replies = self.replies.clone();
        std::thread::spawn(move || {
            let result = gendesign_artifacts::research_remote_export::export_with_surface_records(
                &project,
                &job,
                Some(&study),
                Path::new(&destination),
                &[record],
                |request| service.handle(request),
            )
            .map(|mut value| {
                value["path"] = json!(destination);
                value
            });
            if let Ok(mut map) = replies.lock() {
                map.insert(key, result);
            }
        });
        Ok(ticket)
    }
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
    let worker = env::args().nth(2).ok_or("direct research worker required")?;
    if !Path::new(&output).is_absolute() || !Path::new(&worker).is_absolute() {
        return Err("ABSOLUTE_PATHS_REQUIRED".into());
    }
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
        material_card: None,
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
    let nodes = vec![[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.], [0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]];
    let constraints: Vec<_> =
        [0, 3, 4, 7].into_iter().flat_map(|node| (0..3).map(move |axis| json!({"node":node,"axis":axis,"displacement_m":0.}))).collect();
    let forces: Vec<_> = [1, 2, 5, 6].into_iter().map(|node| json!({"node":node,"force_n":[25.,0.,0.]})).collect();
    let input = gendesign_contracts::canonical(
        &json!({"schema_version":1,"revision_id":revision,"source_surface_sha256":surface,"process_sha256":reply["result"]["process_sha256"],"experimental_unqualified":true,"study":{"schema_version":1,"mesh":{"nodes_m":nodes,"cells":[[0,1,2,3,4,5,6,7]]},"material":{"young_moduli_pa":[2e9,2e9,2e9],"shear_moduli_pa":[0.8e9,0.8e9,0.8e9],"poisson_ratios":[0.25,0.25,0.25],"material_to_part":[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]},"cases":[{"name":"synthetic","constraints":constraints,"forces":forces}]}}),
    )?;
    let job = service.research_submit_multi(&study.project_id, &revision, &input)?;
    service.research_start(&study.project_id, &job)?;
    let reopened = Service::open(&Path::new(&output).join("service"))?;
    reopened.recover()?;
    let interrupted = execute(&mut s, "study.research_status", json!({"job_id":job}))?;
    let interrupted = await_ticket(&mut s, interrupted["ticket"].as_str().ok_or("status ticket")?)?;
    if interrupted["result"]["state"] != "interrupted" {
        return Err("RESEARCH_INTERRUPTION_MISSING".into());
    }
    let retry = execute(&mut s, "study.research_retry", json!({}))?;
    let retry = await_ticket(&mut s, retry["ticket"].as_str().ok_or("retry ticket")?)?;
    if retry["result"]["state"] != "queued" {
        return Err("RESEARCH_RETRY_FAILED".into());
    }
    service.research_run_multi(&study.project_id, &job, Path::new(&worker))?;
    let status = execute(&mut s, "study.research_status", json!({"job_id":job}))?;
    let status = await_ticket(&mut s, status["ticket"].as_str().ok_or("status ticket")?)?;
    if status["result"]["state"] != "completed" || status["result"]["analysis_admitted"] != false {
        return Err("RESEARCH_STATUS_INVALID".into());
    }
    let request = execute(&mut s, "study.screen_research_job_mesh", json!({"tolerance_m":1e-9}))?;
    let screened = await_ticket(&mut s, request["ticket"].as_str().ok_or("mesh screen ticket")?)?;
    if screened["result"]["screen_passed"] != true
        || screened["result"]["analysis_admitted"] != false
        || screened["result"]["job_id"] != job
        || screened["result"]["host_revision_status"] != "current"
    {
        return Err("STORED_JOB_SCREEN_INVALID".into());
    }
    let request = execute(&mut s, "study.screen_research_job_mesh", json!({"tolerance_m":1.01}))?;
    let near = await_ticket(&mut s, request["ticket"].as_str().ok_or("mesh screen ticket")?)?;
    if near["result"]["screen_passed"] != false {
        return Err("STORED_JOB_SCREEN_NEAR_ACCEPTED".into());
    }
    let surface_export = if env::var_os("GENDESIGN_TEST_HOST_SURFACE_EXPORT").is_some() {
        let object = map["bindings"].as_array().and_then(|v| v.first()).and_then(|v| v["object_id"].as_u64()).ok_or("OBJECT_MISSING")?;
        let request = execute(&mut s, "study.research_surface_pairs", json!({"object_id":object,"work_budget":40000000}))?;
        let pairs = await_ticket(&mut s, request["ticket"].as_str().ok_or("pair ticket")?)?;
        let hash = pairs["result"]["record_sha256"].as_str().ok_or("SURFACE_RECORD_MISSING")?.to_owned();
        let path = Path::new(&output).join("host-surface-export");
        let request = execute(&mut s, "study.research_export", json!({"path":path.to_str().ok_or("path")?,"surface_record_sha256":hash}))?;
        let exported = await_ticket(&mut s, request["ticket"].as_str().ok_or("export ticket")?)?;
        let verified = gendesign_artifacts::research_multicase_bundle::verify_bundle(&path)?;
        if exported["result"]["surface_pair_records"] != json!([hash])
            || verified["surface_pair_records"] != json!([hash])
            || exported["result"]["analysis_admitted"] != false
        {
            return Err("HOST_SURFACE_EXPORT_INVALID".into());
        }
        Some(json!({"record_sha256":hash,"verified":true,"analysis_admitted":false}))
    } else {
        None
    };
    let host_bundle = Path::new(&output).join("host-export");
    let export = execute(&mut s, "study.research_export", json!({"path":host_bundle.to_str().ok_or("path")?}))?;
    let exported = await_ticket(&mut s, export["ticket"].as_str().ok_or("export ticket")?)?;
    if exported["result"]["verified"] != true
        || exported["result"]["study_id"] != study.study_id
        || gendesign_artifacts::research_multicase_bundle::verify_bundle(&host_bundle).is_err()
    {
        return Err("RESEARCH_HOST_EXPORT_INVALID".into());
    }
    let bundle = Path::new(&output).join("bundle");
    service.research_export_multi(&study.project_id, &job, &bundle)?;
    study_client::install();
    s.study.host = Some(solidcraft_engine::study::default_host().ok_or("NATIVE_ADAPTER_NOT_INSTALLED")?);
    let manifest: Value = serde_json::from_slice(&fs::read(bundle.join("manifest.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let input_digest = manifest["base_input_sha256"].as_str().ok_or("INPUT_DIGEST_MISSING")?;
    let stored = gendesign_artifacts::Store::open(&bundle.join("blobs"))?.read(input_digest)?;
    let input: Value = serde_json::from_slice(&stored).map_err(|e| e.to_string())?;
    let mesh_path = Path::new(&output).join("screen-mesh.json");
    fs::write(&mesh_path, serde_json::to_vec(&input["study"]["mesh"]).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let screen = |session: &mut Session, tolerance: f64| -> Result<Value, String> {
        let request = execute(session, "study.screen_research_mesh", json!({"path":mesh_path.to_str().ok_or("path")?,"tolerance_m":tolerance}))?;
        await_ticket(session, request["ticket"].as_str().ok_or("ticket")?)
    };
    let screen_good = screen(&mut s, 1e-9)?;
    if screen_good["result"]["screen_passed"] != true || screen_good["result"]["analysis_admitted"] != false {
        return Err("MESH_SCREEN_VALID_INVALID".into());
    }
    let screen_near = screen(&mut s, 1.01)?;
    if screen_near["result"]["screen_passed"] != false
        || screen_near["result"]["near_nodes"]["nonzero_pairs_within_tolerance"].as_u64().unwrap_or(0) == 0
    {
        return Err("MESH_SCREEN_NEAR_INVALID".into());
    }
    if screen(&mut s, 0.).is_ok() {
        return Err("MESH_SCREEN_TOLERANCE_ACCEPTED".into());
    }
    let inspect = |session: &mut Session| -> Result<Value, String> {
        let ticket = execute(session, "study.inspect_research_summary", json!({"path":bundle.to_str().ok_or("path")?,"case_id":"synthetic"}))?;
        await_ticket(session, ticket["ticket"].as_str().ok_or("ticket")?)
    };
    let first = inspect(&mut s)?;
    if first["result"]["revision_id"] != revision
        || first["result"]["project_id"] != study.project_id
        || first["result"]["host_revision_status"] != "current"
        || first["result"]["analysis_admitted"] != false
    {
        return Err("NATIVE_SUMMARY_IDENTITY_INVALID".into());
    }
    let field = |session: &mut Session| -> Result<Value, String> {
        let ticket = execute(
            session,
            "study.inspect_research_field",
            json!({"path":bundle.to_str().ok_or("path")?,"case_id":"synthetic","quantity":"stress","record_index":0}),
        )?;
        await_ticket(session, ticket["ticket"].as_str().ok_or("ticket")?)
    };
    let field_result = field(&mut s)?;
    if field_result["result"]["quantity"] != "stress"
        || field_result["result"]["units"] != "Pa"
        || field_result["result"]["mesh_entity"]["cell_index"] != 0
        || field_result["result"]["host_revision_status"] != "current"
    {
        return Err("NATIVE_FIELD_IDENTITY_INVALID".into());
    }
    let xyz = field_result["result"]["mesh_entity"]["coordinates_m"].as_array().ok_or("MESH_POSITION_MISSING")?;
    let expected = (1.0 - 1.0 / 3.0_f64.sqrt()) / 2.0;
    if xyz.len() != 3 || xyz.iter().any(|v| v.as_f64().is_none_or(|x| (x - expected).abs() > 1e-14)) {
        return Err("MESH_POSITION_INVALID".into());
    }
    let extrema = |session: &mut Session| -> Result<Value, String> {
        let ticket =
            execute(session, "study.inspect_research_displacement_extrema", json!({"path":bundle.to_str().ok_or("path")?,"case_id":"synthetic"}))?;
        await_ticket(session, ticket["ticket"].as_str().ok_or("ticket")?)
    };
    let maximum = extrema(&mut s)?;
    let raw = fs::read(bundle.join("worker/case-000/displacement-000000.bin")).map_err(|e| e.to_string())?;
    let mut expected_max = (0_usize, -1.0_f64);
    for (i, record) in raw.as_chunks::<24>().0.iter().enumerate() {
        let v: Vec<_> = record.as_chunks::<8>().0.iter().map(|x| f64::from_le_bytes(*x)).collect();
        let magnitude = v[0].hypot(v[1]).hypot(v[2]);
        if magnitude > expected_max.1 {
            expected_max = (i, magnitude);
        }
    }
    if maximum["result"]["record_index"] != expected_max.0
        || maximum["result"]["magnitude_m"].as_f64().is_none_or(|v| (v - expected_max.1).abs() > 1e-15)
        || maximum["result"]["host_revision_status"] != "current"
        || maximum["result"]["analysis_admitted"] != false
    {
        return Err("NATIVE_EXTREMA_INVALID".into());
    }
    let stress_extrema = |session: &mut Session| -> Result<Value, String> {
        let ticket = execute(session, "study.inspect_research_stress_extrema", json!({"path":bundle.to_str().ok_or("path")?,"case_id":"synthetic"}))?;
        await_ticket(session, ticket["ticket"].as_str().ok_or("ticket")?)
    };
    let stress_result = stress_extrema(&mut s)?;
    if stress_result["result"]["host_revision_status"] != "current"
        || stress_result["result"]["analysis_admitted"] != false
        || !stress_result["result"]["maximum_principal"]["principal_stress_pa"].is_array()
        || !stress_result["result"]["minimum_principal"]["mesh_entity"]["coordinates_m"].is_array()
    {
        return Err("NATIVE_STRESS_EXTREMA_INVALID".into());
    }
    let object = map["bindings"].as_array().and_then(|v| v.first()).and_then(|v| v["object_id"].as_u64()).ok_or("OBJECT_MISSING")?;
    let cuboid = |session: &mut Session, id: u64| -> Result<Value, String> {
        let ticket = execute(session, "study.inspect_research_cuboid", json!({"path":bundle.to_str().ok_or("path")?,"object_id":id}))?;
        await_ticket(session, ticket["ticket"].as_str().ok_or("ticket")?)
    };
    let cuboid_result = cuboid(&mut s, object)?;
    if cuboid_result["result"]["host_revision_status"] != "current"
        || cuboid_result["result"]["analysis_admitted"] != false
        || cuboid_result["result"]["classification"]["status"].as_str().is_none()
        || cuboid(&mut s, u64::MAX).is_ok()
    {
        return Err("NATIVE_CUBOID_INVALID".into());
    }
    let chunk = bundle.join("worker/case-000/stress-000000.bin");
    let bytes = fs::read(&chunk).map_err(|e| e.to_string())?;
    let mut damaged = bytes.clone();
    damaged[0] ^= 1;
    fs::write(&chunk, damaged).map_err(|e| e.to_string())?;
    if inspect(&mut s).is_ok() || field(&mut s).is_ok() || extrema(&mut s).is_ok() || stress_extrema(&mut s).is_ok() || cuboid(&mut s, object).is_ok()
    {
        return Err("CORRUPT_BUNDLE_ACCEPTED".into());
    }
    fs::write(&chunk, bytes).map_err(|e| e.to_string())?;
    let mut wrong = study.clone();
    wrong.project_id = gendesign_contracts::id();
    execute(&mut s, "study.edit", json!({"study":wrong}))?;
    if inspect(&mut s).is_ok() || stress_extrema(&mut s).is_ok() || cuboid(&mut s, object).is_ok() {
        return Err("WRONG_PROJECT_ACCEPTED".into());
    }
    let mut edited = study.clone();
    edited.title = "Edited after capture".into();
    execute(&mut s, "study.edit", json!({"study":edited}))?;
    if cuboid(&mut s, object)?["result"]["host_revision_status"] != "historical_or_changed"
        || stress_extrema(&mut s)?["result"]["host_revision_status"] != "historical_or_changed"
        || inspect(&mut s)?["result"]["host_revision_status"] != "historical_or_changed"
    {
        return Err("STALE_REVISION_NOT_LABELED".into());
    }
    let result = json!({"revision_id":revision,"surface_sha256":surface,"job_id":job,"dispatch_milliseconds":dispatch_ms,"host_interrupted_retry_completed":true,"stored_job_mesh_screen_pass_and_near_refusal":true,"native_mesh_screen_pass_and_near_refusal":true,"native_cuboid_inspected":true,"cuboid_classification":cuboid_result["result"]["classification"],"native_stress_extrema_inspected":true,"native_displacement_extrema_inspected":true,"host_command_export_verified":true,"host_surface_export":surface_export,"native_adapter_real_bundle_inspected":true,"native_field_record_inspected":true,"current_revision_reported":true,"changed_revision_reported":true,"wrong_project_refused":true,"corrupt_bundle_refused":true,"analysis_admitted":false,"qualification":"in_process_research_only","limitations":["synthetic mesh and material","native local bundle inspection without socket or desktop","no CAD or physical qualification"]});
    fs::write(Path::new(&output).join("result.json"), serde_json::to_vec_pretty(&result).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!("{result}");
    Ok(())
}
fn main() -> Result<(), String> {
    solidcraft_engine_app::install();
    run()
}
