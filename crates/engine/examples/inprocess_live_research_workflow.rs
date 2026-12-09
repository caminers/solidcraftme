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
    fn inspect_research_field(&self, path: String, case: String, quantity: String, record: u64) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let replies = self.replies.clone();
        let key = ticket.clone();
        std::thread::Builder::new()
            .name("research-field".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    gendesign_artifacts::research_inspection::inspect(std::path::Path::new(&path), &case, &quantity, record).map(|mut value| {
                        value["bundle_path"] = json!(path);
                        value
                    })
                }))
                .unwrap_or_else(|_| Err("RESEARCH_INSPECTION_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }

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
    fn inspect_research_summary(&self, path: String, case: String) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let replies = self.replies.clone();
        let key = ticket.clone();
        std::thread::Builder::new()
            .name("research-inspection".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    gendesign_artifacts::research_inspection::summary(std::path::Path::new(&path), &case).map(|mut value| {
                        value["bundle_path"] = json!(path);
                        value
                    })
                }))
                .unwrap_or_else(|_| Err("RESEARCH_INSPECTION_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn submit_research_file(&self, path: String, project: String, revision: String, key: String) -> Result<String, String> {
        self.submit(Box::new(move || {
            let input = fs::read(path).map_err(|e| e.to_string())?;
            if input.is_empty() || input.len() > gendesign_contracts::MAX_ARTIFACT {
                return Err("RESEARCH_INPUT_LIMIT".into());
            }
            Ok(Request::ResearchSubmitMulti { project_id: project, revision_id: revision, idempotency_key: key, input })
        }))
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
    fn derive_rectilinear_file(&self, path: String, project: String, revision: String, case: String) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let service = self.service.clone();
        let replies = self.replies.clone();
        std::thread::spawn(move || {
            let result = gendesign_artifacts::research_rectilinear_client::derive(&project, &revision, &case, Path::new(&path), |req| {
                let bytes = gendesign_contracts::canonical(req)?;
                let decoded = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                service.handle(decoded)
            });
            if let Ok(mut map) = replies.lock() {
                map.insert(key, result);
            }
        });
        Ok(ticket)
    }
    fn prepare_cuboid_research_file(
        &self,
        mesh: String,
        source: String,
        destination: String,
        project: String,
        revision: String,
        mesh_tolerance_m: Option<f64>,
        require_rectilinear: bool,
        require_cell_injectivity: bool,
        include_cuboid_guard: bool,
    ) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let service = self.service.clone();
        let replies = self.replies.clone();
        std::thread::spawn(move || {
            let result = (|| {
                let mut spec = gendesign_artifacts::research_cuboid_prepare::read_spec(Path::new(&source))?;
                gendesign_artifacts::research_prepare_client::select_mesh_policy(&mut spec.mesh_screen_policy, mesh_tolerance_m)?;
                gendesign_artifacts::research_prepare_client::require_rectilinear_policy(&mut spec.mesh_screen_policy, require_rectilinear)?;
                gendesign_artifacts::research_prepare_client::require_cell_injectivity_policy(
                    &mut spec.mesh_screen_policy,
                    require_cell_injectivity,
                )?;
                if include_cuboid_guard {
                    spec.include_captured_cuboid_guard = true;
                }
                gendesign_artifacts::research_cuboid_prepare::prepare_to_file(
                    &project,
                    &revision,
                    Path::new(&mesh),
                    spec,
                    Path::new(&destination),
                    |req| {
                        let bytes = gendesign_contracts::canonical(req)?;
                        let decoded = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                        let mut result = service.handle(decoded)?;
                        if let Ok(fault) = env::var("GENDESIGN_TEST_PREPARATION_FAULT") {
                            match (fault.as_str(), req) {
                                ("surface_bytes", Request::Artifact { .. }) => result["bytes"][0] = json!(0),
                                ("surface_digest", Request::Artifact { .. }) => result["digest"] = json!("0".repeat(64)),
                                ("prepared_digest", Request::ResearchPrepareMulti { .. }) => result["input_sha256"] = json!("0".repeat(64)),
                                _ => (),
                            }
                        }
                        Ok(result)
                    },
                )
            })();
            if let Ok(mut map) = replies.lock() {
                map.insert(key, result);
            }
        });
        Ok(ticket)
    }
    fn prepare_research_file(
        &self,
        source: String,
        destination: String,
        project: String,
        revision: String,
        mesh_tolerance_m: Option<f64>,
        require_rectilinear: bool,
        require_cell_injectivity: bool,
    ) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let service = self.service.clone();
        let replies = self.replies.clone();
        std::thread::spawn(move || {
            let result = (|| {
                let mut preparation = gendesign_artifacts::research_prepare_client::read_preparation(Path::new(&source))?;
                gendesign_artifacts::research_prepare_client::select_mesh_policy(&mut preparation.mesh_screen_policy, mesh_tolerance_m)?;
                gendesign_artifacts::research_prepare_client::require_rectilinear_policy(&mut preparation.mesh_screen_policy, require_rectilinear)?;
                gendesign_artifacts::research_prepare_client::require_cell_injectivity_policy(
                    &mut preparation.mesh_screen_policy,
                    require_cell_injectivity,
                )?;
                gendesign_artifacts::research_prepare_client::prepare_to_file(&project, &revision, preparation, Path::new(&destination), |req| {
                    let bytes = gendesign_contracts::canonical(req)?;
                    let decoded = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                    service.handle(decoded)
                })
            })();
            if let Ok(mut map) = replies.lock() {
                map.insert(key, result);
            }
        });
        Ok(ticket)
    }
    fn generate_indexed_voxel_file(
        &self,
        path: String,
        project: String,
        revision: String,
        object: u64,
        spacing: f64,
        dimensions: [usize; 3],
    ) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let service = self.service.clone();
        let replies = self.replies.clone();
        std::thread::spawn(move || {
            let result = gendesign_artifacts::research_voxel_client::generate_to_file(
                &project,
                &revision,
                object,
                spacing,
                Some(dimensions),
                Path::new(&path),
                |req| {
                    let wire = gendesign_contracts::canonical(req)?;
                    let decoded = serde_json::from_slice(&wire).map_err(|e| e.to_string())?;
                    service.handle(decoded)
                },
            );
            if let Ok(mut map) = replies.lock() {
                map.insert(key, result);
            }
        });
        Ok(ticket)
    }
    fn generate_cuboid_file(&self, path: String, project: String, revision: String, object: u64, divisions: [usize; 3]) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let service = self.service.clone();
        let replies = self.replies.clone();
        std::thread::spawn(move || {
            let result =
                gendesign_artifacts::research_cuboid_client::generate_to_file(&project, &revision, object, divisions, Path::new(&path), |req| {
                    let bytes = gendesign_contracts::canonical(req)?;
                    let decoded = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                    service.handle(decoded)
                });
            if let Ok(mut map) = replies.lock() {
                map.insert(key, result);
            }
        });
        Ok(ticket)
    }
    fn generate_cuboid_fractions_file(
        &self,
        path: String,
        project: String,
        revision: String,
        object: u64,
        fractions: [Vec<f64>; 3],
    ) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let service = self.service.clone();
        let replies = self.replies.clone();
        std::thread::spawn(move || {
            let result = gendesign_artifacts::research_cuboid_client::generate_with_fractions_to_file(
                &project,
                &revision,
                object,
                fractions,
                Path::new(&path),
                |req| {
                    let bytes = gendesign_contracts::canonical(req)?;
                    let decoded = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                    service.handle(decoded)
                },
            );
            if let Ok(mut map) = replies.lock() {
                map.insert(key, result);
            }
        });
        Ok(ticket)
    }
    fn inspect_support_footprint_file(&self, path: String, project: String, revision: String, case: String) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let service = self.service.clone();
        let replies = self.replies.clone();
        std::thread::spawn(move || {
            let result = gendesign_artifacts::research_support_footprint_client::inspect_preparation_file(
                &project,
                &revision,
                Path::new(&path),
                &case,
                |req| {
                    let wire = gendesign_contracts::canonical(req)?;
                    let decoded = serde_json::from_slice(&wire).map_err(|e| e.to_string())?;
                    service.handle(decoded)
                },
            );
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
fn call(s: &mut Session, name: &str, params: Value) -> Result<Value, String> {
    let request = execute(s, name, params)?;
    await_ticket(s, request["ticket"].as_str().ok_or("TICKET_MISSING")?)
}
fn run() -> Result<(), String> {
    let output = env::args().nth(1).ok_or("new absolute output directory required")?;
    if !Path::new(&output).is_absolute() {
        return Err("OUTPUT_MUST_BE_ABSOLUTE".into());
    }
    fs::create_dir(&output).map_err(|e| e.to_string())?;
    let worker = env::args().nth(2).ok_or("absolute worker path required")?;
    if !Path::new(&worker).is_absolute() {
        return Err("WORKER_MUST_BE_ABSOLUTE".into());
    }
    let service = Service::open(&Path::new(&output).join("service"))?;
    let _scheduler = service.start_research_scheduler(Path::new(&worker))?;
    let mut s = Session::default();
    s.study.host = Some(Arc::new(InProcessHost { service: service.clone(), replies: Default::default() }));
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
        json!({"mesh":mesh,"source":spec,"destination":input,"mesh_tolerance_m":1e-9,"require_rectilinear_partition":true,"require_cell_injectivity":true,"include_captured_cuboid_guard":true}),
    )?;
    if prepared["result"]["revision_id"] != revision
        || prepared["result"]["mesh_screen_policy"]["near_node_tolerance_m"] != 1e-9
        || prepared["result"]["mesh_screen_policy"]["require_rectilinear_partition"] != true
        || prepared["result"]["mesh_screen_policy"]["require_cell_injectivity"] != true
        || prepared["result"]["captured_cuboid_guard"] != true
        || prepared["result"]["analysis_admitted"] != false
    {
        return Err("PREPARATION_INVALID".into());
    }
    // Test-only construction of a guarded input from the captured artifact.
    if env::var_os("GENDESIGN_TEST_CUBOID_GUARD").is_some() {
        let artifact = service.handle(Request::Artifact { project_id: study.project_id.clone(), digest: surface.clone() })?;
        let mut value: Value = serde_json::from_slice(&fs::read(&input).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        value["captured_cuboid_guard"] =
            json!({"schema_version":1,"object_id":object,"require_complete_boundary_replay":true,"surface_bytes":artifact["bytes"]});
        let mut missing = value.clone();
        missing.as_object_mut().ok_or("INPUT_INVALID")?.remove("boundary_evidence");
        if service.research_submit_multi(&study.project_id, &revision, &gendesign_contracts::canonical(&missing)?).err().as_deref()
            != Some("BOUNDARY_EVIDENCE_REPLAY_INCOMPLETE")
        {
            return Err("MISSING_BOUNDARY_NOT_REFUSED".into());
        }
        let mut partial = value.clone();
        partial["boundary_evidence"][0].as_object_mut().ok_or("BOUNDARY_INVALID")?.remove("load_request");
        if service.research_submit_multi(&study.project_id, &revision, &gendesign_contracts::canonical(&partial)?).is_ok() {
            return Err("PARTIAL_BOUNDARY_ACCEPTED".into());
        }
        let mut wrong = value.clone();
        wrong["captured_cuboid_guard"]["object_id"] = json!(999999);
        let submit = |candidate: &Value| service.research_submit_multi(&study.project_id, &revision, &gendesign_contracts::canonical(candidate)?);
        if submit(&wrong).err().as_deref() != Some("RESEARCH_CUBOID_GUARD_MISMATCH") {
            return Err("WRONG_GUARD_OBJECT_NOT_REFUSED_BY_GUARD".into());
        }
        let mut shifted = value.clone();
        for point in shifted["study"]["mesh"]["nodes_m"].as_array_mut().ok_or("MESH_INVALID")? {
            point[0] = json!(point[0].as_f64().ok_or("COORDINATE_INVALID")? + 0.1);
        }
        if submit(&shifted).err().as_deref() != Some("RESEARCH_CUBOID_GUARD_MISMATCH") {
            return Err("SHIFTED_MESH_NOT_REFUSED_BY_GUARD".into());
        }
        let mut corrupt = value.clone();
        corrupt["captured_cuboid_guard"]["surface_bytes"][0] = json!(0);
        if submit(&corrupt).err().as_deref() != Some("RESEARCH_CUBOID_GUARD_IDENTITY_INVALID") {
            return Err("CORRUPT_SURFACE_NOT_REFUSED_BY_GUARD".into());
        }
        fs::write(&input, gendesign_contracts::canonical(&value)?).map_err(|e| e.to_string())?;
    }
    // Test-only negative fixture: retain the mesh/loads but discard replay evidence.
    if env::var_os("GENDESIGN_TEST_NO_BOUNDARY_EVIDENCE").is_some() {
        let mut input_value: Value = serde_json::from_slice(&fs::read(&input).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        input_value.as_object_mut().ok_or("INPUT_INVALID")?.remove("boundary_evidence");
        if input_value["captured_cuboid_guard"].is_object() {
            input_value["captured_cuboid_guard"]["require_complete_boundary_replay"] = json!(false);
        }
        fs::write(&input, gendesign_contracts::canonical(&input_value)?).map_err(|e| e.to_string())?;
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
    if summary["result"]["mesh_policy_status"] != "required"
        || summary["result"]["mesh_screen_policy"]["require_rectilinear_partition"] != true
        || summary["result"]["mesh_screen_policy"]["require_cell_injectivity"] != true
    {
        return Err("SUMMARY_POLICY_INVALID".into());
    }
    if env::var_os("GENDESIGN_TEST_NO_BOUNDARY_EVIDENCE").is_none()
        && (summary["result"]["cuboid_guard_status"] != "declared"
            || summary["result"]["cuboid_guard"]["object_id"] != object
            || summary["result"]["cuboid_guard"]["require_complete_boundary_replay"] != true)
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
        || reopened_summary["result"]["mesh_screen_policy"]["require_cell_injectivity"] != true
        || (env::var_os("GENDESIGN_TEST_NO_BOUNDARY_EVIDENCE").is_none()
            && (reopened_summary["result"]["cuboid_guard_status"] != "declared"
                || reopened_summary["result"]["cuboid_guard"]["require_complete_boundary_replay"] != true))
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
    let result = json!({"qualification":"inprocess_scheduler_headless_research_only","project_id":study.project_id,"study_id":study.study_id,"revision_id":revision,"surface_sha256":surface,"job_id":job,"capture_dispatch_ms":dispatch_ms,"status":status["result"],"screen":screen["result"],"export":exported["result"],"verified_bundle":verified,"summary":summary["result"],"field":field["result"],"later_revision_id":later_revision,"historical_summary":historical["result"],"historical_field":historical_field["result"],"reopened_source_sha256":gendesign_contracts::digest(&saved),"reopened_revision_id":reopened_revision,"reopened_summary":reopened_summary["result"],"reopened_historical_field":reopened_historical["result"]});
    fs::write(Path::new(&output).join("result.json"), gendesign_contracts::canonical(&result)?).map_err(|e| e.to_string())?;
    println!("{}", result);
    Ok(())
}
fn main() -> Result<(), String> {
    solidcraft_engine_app::install();
    run()
}
