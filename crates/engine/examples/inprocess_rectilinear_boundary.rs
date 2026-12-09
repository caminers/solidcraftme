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
                        service.handle(decoded)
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
fn run() -> Result<(), String> {
    let output = env::args().nth(1).ok_or("new output directory required")?;
    fs::create_dir(&output).map_err(|e| e.to_string())?;
    let service = Service::open(&Path::new(&output).join("service"))?;
    let host = Arc::new(InProcessHost { service: service.clone(), replies: Default::default() });
    let mut s = Session::default();
    s.study.host = Some(host);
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
    let map_digest = captured["result"]["face_map"]["digest"].as_str().ok_or("missing map")?.to_owned();
    let bytes = service.handle(Request::Artifact { project_id: study.project_id.clone(), digest: map_digest })?;
    let map: Vec<u8> = serde_json::from_value(bytes["bytes"].clone()).map_err(|e| e.to_string())?;
    let map: Value = serde_json::from_slice(&map).map_err(|e| e.to_string())?;
    if map["tessellation"]["tolerance_mm"] != 0.00025 {
        return Err("TOLERANCE_PROVENANCE_MISSING".into());
    }
    let mesh_path = Path::new(&output).join("mesh.json");
    let listed = execute(&mut s, "study.list_research_objects", json!({}))?;
    let listed = await_ticket(&mut s, listed["ticket"].as_str().ok_or("ticket")?)?;
    let object = listed["result"]["objects"].as_array().and_then(|v| v.first()).and_then(|v| v["object_id"].as_u64()).ok_or("catalog object")?;
    if listed["result"]["revision_id"] != revision
        || listed["result"]["analysis_admitted"] != false
        || !map["bindings"].as_array().ok_or("bindings")?.iter().any(|v| v["exact"] == true && v["object_id"].as_u64() == Some(object))
    {
        return Err("OBJECT_CATALOG_INVALID".into());
    }
    let voxel_path = Path::new(&output).join("indexed-voxel.json");
    let mut voxel_params = json!({"path":voxel_path.to_str().ok_or("path")?,"object_id":object,"max_spacing_m":0.005,"dimensions":[2,2,2]});
    if execute(&mut s, "study.generate_research_indexed_voxel", voxel_params.clone()).is_ok() {
        return Err("VOXEL_ACK_NOT_REQUIRED".into());
    }
    voxel_params["acknowledge_heuristic"] = json!(true);
    let voxel = execute(&mut s, "study.generate_research_indexed_voxel", voxel_params.clone())?;
    let voxel = await_ticket(&mut s, voxel["ticket"].as_str().ok_or("ticket")?)?;
    let voxel_bytes = fs::read(&voxel_path).map_err(|e| e.to_string())?;
    if voxel["result"]["analysis_admitted"] != false
        || voxel["result"]["revision_id"] != revision
        || voxel["result"]["source_surface_sha256"] != surface
        || voxel["result"]["mesh_sha256"] != gendesign_contracts::digest(&voxel_bytes)
    {
        return Err("VOXEL_HOST_IDENTITY_INVALID".into());
    }
    let retry = execute(&mut s, "study.generate_research_indexed_voxel", voxel_params.clone())?;
    if await_ticket(&mut s, retry["ticket"].as_str().ok_or("ticket")?).is_ok() {
        return Err("VOXEL_OVERWRITE_ACCEPTED".into());
    }
    let graded_path = Path::new(&output).join("graded-mesh.json");
    let fractions = json!([[0., 0.25, 1.], [0., 0.25, 1.], [0., 0.25, 1.]]);
    let graded = execute(
        &mut s,
        "study.generate_research_cuboid_mesh",
        json!({"path":graded_path.to_str().ok_or("path")?,"object_id":object,"fractions":fractions}),
    )?;
    let graded = await_ticket(&mut s, graded["ticket"].as_str().ok_or("ticket")?)?;
    if graded["result"]["fractions"] != fractions || graded["result"]["analysis_admitted"] != false || !graded_path.exists() {
        return Err("GRADED_CUBOID_INVALID".into());
    }
    let graded_boundary = execute(&mut s, "study.derive_research_boundary", json!({"path":graded_path.to_str().ok_or("path")?,"case_name":"load"}))?;
    let graded_boundary = await_ticket(&mut s, graded_boundary["ticket"].as_str().ok_or("ticket")?)?;
    if graded_boundary["result"]["boundary"]["mesh_faces"].as_array().is_none_or(|v| v.len() != 4) {
        return Err("GRADED_BOUNDARY_INVALID".into());
    }
    let generated = execute(
        &mut s,
        "study.generate_research_cuboid_mesh",
        json!({"path":mesh_path.to_str().ok_or("path")?,"object_id":object,"divisions":[1,1,1]}),
    )?;
    let generated = await_ticket(&mut s, generated["ticket"].as_str().ok_or("ticket")?)?;
    if generated["result"]["analysis_admitted"] != false || generated["result"]["revision_id"] != revision || !mesh_path.exists() {
        return Err("GENERATED_CUBOID_INVALID".into());
    }
    let derived = execute(&mut s, "study.derive_research_boundary", json!({"path":mesh_path.to_str().ok_or("path")?,"case_name":"load"}))?;
    let derived = await_ticket(&mut s, derived["ticket"].as_str().ok_or("ticket")?)?;
    if derived["result"]["analysis_admitted"] != false
        || derived["result"]["boundary"]["mesh_faces"].as_array().is_none_or(|v| v.len() != 1)
        || derived["result"]["revision_id"] != revision
    {
        return Err("DERIVED_BOUNDARY_INVALID".into());
    }
    let derived_support = execute(&mut s, "study.derive_research_boundary", json!({"path":mesh_path.to_str().ok_or("path")?,"case_name":"support"}))?;
    let derived_support = await_ticket(&mut s, derived_support["ticket"].as_str().ok_or("ticket")?)?;
    let mesh: Value = serde_json::from_slice(&fs::read(&mesh_path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let plane = |boundary: &Value| -> Result<(Value, Value, Value), String> {
        let axis = boundary["axis"].as_u64().ok_or("axis")? as usize;
        if axis > 2 {
            return Err("axis".into());
        }
        let node = boundary["mesh_faces"][0][0].as_u64().ok_or("node")? as usize;
        let origin = mesh["nodes_m"].get(node).ok_or("node")?.clone();
        let mut u = [0., 0., 0.];
        let mut v = [0., 0., 0.];
        u[(axis + 1) % 3] = 1.;
        v[(axis + 2) % 3] = 1.;
        Ok((origin, json!(u), json!(v)))
    };
    let (load_origin, load_u, load_v) = plane(&derived["result"]["boundary"])?;
    let (support_origin, support_u, support_v) = plane(&derived_support["result"]["boundary"])?;
    let preparation = json!({"schema_version":1,"mesh":mesh,"material":{"young_moduli_pa":[2e9,2e9,2e9],"shear_moduli_pa":[8e8,8e8,8e8],"poisson_ratios":[0.25,0.25,0.25],"material_to_part":[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]},"cases":[{"name":"service","load":{"schema_version":1,"mesh_faces":derived["result"]["boundary"]["mesh_faces"],"load_case_name":"load","surface_weld_tolerance_m":1e-9,"plane_origin_m":load_origin,"plane_u":load_u,"plane_v":load_v,"plane_tolerance_m":1e-9,"moment_origin_m":[0.,0.,0.]},"support":{"schema_version":1,"mesh_faces":derived_support["result"]["boundary"]["mesh_faces"],"support_case_name":"support","surface_weld_tolerance_m":1e-9,"plane_origin_m":support_origin,"plane_u":support_u,"plane_v":support_v,"plane_tolerance_m":1e-9}}]});
    let prep_path = Path::new(&output).join("preparation.json");
    let input_path = Path::new(&output).join("research-input.json");
    fs::write(&prep_path, gendesign_contracts::canonical(&preparation)?).map_err(|e| e.to_string())?;
    let footprint = execute(&mut s, "study.inspect_support_footprint", json!({"source":prep_path.to_str().ok_or("path")?,"case_name":"service"}))?;
    let footprint = await_ticket(&mut s, footprint["ticket"].as_str().ok_or("ticket")?)?;
    if footprint["result"]["footprint"]["summary"]["nodes_checked"] != 4
        || footprint["result"]["footprint"]["summary"]["max_distance_m"] != 0.
        || footprint["result"]["analysis_admitted"] != false
    {
        return Err("SUPPORT_FOOTPRINT_COMMAND_INVALID".into());
    }
    let pending = execute(
        &mut s,
        "study.prepare_research_input",
        json!({"source":prep_path.to_str().ok_or("path")?,"destination":input_path.to_str().ok_or("path")?,"mesh_tolerance_m":1e-9,"require_rectilinear_partition":true}),
    )?;
    let prepared = await_ticket(&mut s, pending["ticket"].as_str().ok_or("ticket")?)?;
    if prepared["result"]["analysis_admitted"] != false
        || prepared["result"]["revision_id"] != revision
        || prepared["result"]["mesh_screen_policy"]["near_node_tolerance_m"] != 1e-9
        || prepared["result"]["mesh_screen_policy"]["require_rectilinear_partition"] != true
        || !input_path.exists()
    {
        return Err("PREPARATION_COMMAND_INVALID".into());
    }
    let auto_spec = json!({"schema_version":1,"material":preparation["material"],"surface_weld_tolerance_m":1e-9,"plane_tolerance_m":1e-9,"moment_origin_m":[0.,0.,0.],"cases":[{"name":"service","load_case_name":"load","support_case_name":"support"}]});
    let auto_spec_path = Path::new(&output).join("cuboid-spec.json");
    let auto_path = Path::new(&output).join("auto-research-input.json");
    fs::write(&auto_spec_path, gendesign_contracts::canonical(&auto_spec)?).map_err(|e| e.to_string())?;
    let auto_params = json!({"mesh":mesh_path.to_str().ok_or("path")?,"source":auto_spec_path.to_str().ok_or("path")?,"destination":auto_path.to_str().ok_or("path")?,"mesh_tolerance_m":1e-9});
    let auto = execute(&mut s, "study.prepare_research_cuboid", auto_params.clone())?;
    if execute(
        &mut s,
        "study.prepare_research_input",
        json!({"source":prep_path.to_str().ok_or("path")?,"destination":Path::new(&output).join("concurrent.json").to_str().ok_or("path")?}),
    )
    .is_ok()
    {
        return Err("CONCURRENT_PREPARATION_ACCEPTED".into());
    }
    let auto = await_ticket(&mut s, auto["ticket"].as_str().ok_or("ticket")?)?;
    if auto["result"]["material_comparison"]["status"] != "tensor_values_match"
        || auto["result"]["analysis_admitted"] != false
        || auto["result"]["geometry_scope"] != "captured_cuboid_tessellation_only"
        || auto["result"]["revision_id"] != revision
        || auto["result"]["mesh_screen_policy"]["near_node_tolerance_m"] != 1e-9
        || !auto_path.exists()
    {
        return Err("AUTO_PREPARATION_COMMAND_INVALID".into());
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
    if execute(&mut s, "study.prepare_research_cuboid", auto_params).is_ok() {
        return Err("STALE_AUTO_PREPARATION_ACCEPTED".into());
    }
    if execute(
        &mut s,
        "study.prepare_research_input",
        json!({"source":prep_path.to_str().ok_or("path")?,"destination":Path::new(&output).join("stale-input.json").to_str().ok_or("path")?}),
    )
    .is_ok()
    {
        return Err("STALE_PREPARATION_ACCEPTED".into());
    }
    if execute(&mut s, "study.inspect_support_footprint", json!({"source":prep_path.to_str().ok_or("path")?,"case_name":"service"})).is_ok() {
        return Err("STALE_FOOTPRINT_ACCEPTED".into());
    }
    if execute(&mut s, "study.list_research_objects", json!({})).is_ok() {
        return Err("STALE_OBJECT_CATALOG_ACCEPTED".into());
    }
    voxel_params["path"] = json!(Path::new(&output).join("voxel-stale.json").to_str().ok_or("path")?);
    if execute(&mut s, "study.generate_research_indexed_voxel", voxel_params).is_ok() {
        return Err("VOXEL_STALE_CAPTURE_ACCEPTED".into());
    }
    if execute(
        &mut s,
        "study.generate_research_cuboid_mesh",
        json!({"path":Path::new(&output).join("stale.json").to_str().ok_or("path")?,"object_id":object,"divisions":[1,1,1]}),
    )
    .is_ok()
    {
        return Err("STALE_MESH_CAPTURE_ACCEPTED".into());
    }
    if execute(&mut s, "study.derive_research_boundary", json!({"path":mesh_path.to_str().ok_or("path")?,"case_name":"load"})).is_ok() {
        return Err("STALE_BOUNDARY_CAPTURE_ACCEPTED".into());
    }
    if execute(&mut s, "study.calibration_preflight", json!({"dataset_id":dataset_id,"material_to_part":frame,"claimed_envelope":claim})).is_ok() {
        return Err("STALE_CALIBRATION_SCREEN_ACCEPTED".into());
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
        "capture_and_preflight_async":true,"tolerance_provenance_retained":true,"stale_implicit_revision_refused":true,
        "explicit_historical_revision_inspected":true,"revision_reopened":true,"preflight_admitted":false,"readiness_retained_after_status":true,"isotropic_assumptions_visible":true,"blockers":reply["result"]["blockers"],
        "calibration_screen_in_range_and_outside":true,"calibration_stale_implicit_revision_refused":true,"material_comparison_visible":true,"mesh_policy_selection_checked":true,"auto_prepared_input_command":true,"auto_prepared_input_stale_refused":true,"concurrent_preparation_refused":true,"prepared_input_command":true,"prepared_input_stale_refused":true,"support_footprint_command":true,"support_footprint_stale_refused":true,"indexed_voxel_command":true,"indexed_voxel_ack_required":true,"indexed_voxel_no_overwrite":true,"indexed_voxel_stale_refused":true,"captured_objects_command":true,"captured_objects_stale_refused":true,"generated_mesh_command":true,"graded_mesh_command":true,"generated_mesh_stale_refused":true,"derived_boundary_command":true,"derived_boundary_stale_refused":true,"qualification":"in_process_engine_and_service_only"});
    fs::write(Path::new(&output).join("result.json"), serde_json::to_vec_pretty(&result).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!("{result}");
    Ok(())
}
fn main() -> Result<(), String> {
    solidcraft_engine_app::install();
    run()
}
