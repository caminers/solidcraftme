//! End-to-end research exercise with explicitly supplied mesh-face mappings.
#![recursion_limit = "256"]
use gendesign_contracts::{Request, Revision, canonical, digest};
use gendesign_service::{ResearchPlanarRequest, ResearchPlanarSupportRequest, Service};
use serde_json::{Value, json};
use std::{env, fs, path::PathBuf};

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let capture_bytes =
        fs::read(args.next().ok_or("capture required")?).map_err(|e| e.to_string())?;
    let request: Request = serde_json::from_slice(&capture_bytes).map_err(|e| e.to_string())?;
    let Request::Capture { mut capture } = request else {
        return Err("CAPTURE_REQUIRED".into());
    };
    if let Some(mode) = env::var_os("GENDESIGN_TEST_CAPTURE_MATERIAL") {
        let e = match mode.to_str() {
            Some("match") => 2e9,
            Some("mismatch") => 3e9,
            _ => return Err("MATERIAL_FIXTURE_MODE_INVALID".into()),
        };
        capture.study.material_card = Some(
            json!({"schema_version":1,"family":"polymer","sources":[{"id":"synthetic-fixture"}],"properties":[{"source_id":"synthetic-fixture","data":{"kind":"elasticity","model":{"symmetry":"isotropic","young_modulus_pa":e,"poisson_ratio":0.25}}}]}),
        );
        let mut source: Value =
            serde_json::from_slice(&capture.source.bytes).map_err(|e| e.to_string())?;
        source["gendesign_study"] =
            serde_json::to_value(&capture.study).map_err(|e| e.to_string())?;
        capture.source.bytes = canonical(&source)?;
    }
    #[cfg(feature = "exact-jacobian")]
    let attachment_capture = capture.clone();
    let project = capture.study.project_id.clone();
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let shared_state = env::var_os("GENDESIGN_TEST_SHARED_STATE").map(PathBuf::from);
    let service = Service::open(shared_state.as_deref().unwrap_or(root.path()))?;
    let prior = if shared_state.is_some() {
        service.handle(Request::Revisions {
            project_id: project.clone(),
            study_id: capture.study.study_id.clone(),
        })?["revisions"]
            .as_array()
            .cloned()
            .ok_or("REVISION_LIST_INVALID")?
    } else {
        Vec::new()
    };
    let revision: Revision = if prior.is_empty() {
        serde_json::from_value(service.handle(Request::Capture { capture })?)
            .map_err(|e| e.to_string())?
    } else {
        if prior.len() != 1 {
            return Err("SHARED_REVISION_COUNT_INVALID".into());
        }
        let existing: Revision =
            serde_json::from_value(prior[0].clone()).map_err(|e| e.to_string())?;
        if canonical(&existing.study)? != canonical(&capture.study)?
            || existing.source.digest != digest(&capture.source.bytes)
            || existing.surface.digest != digest(&capture.surface.bytes)
            || existing.face_map.digest != digest(&canonical(&capture.face_map)?)
            || existing.host_commit != capture.host_commit
            || existing.geometry_fingerprint != capture.geometry_fingerprint
            || existing.source_units != capture.source_units
            || existing.source_to_analysis_scale != capture.source_to_analysis_scale
        {
            return Err("SHARED_CAPTURE_MISMATCH".into());
        }
        existing
    };
    let fixture: Value = serde_json::from_slice(
        &fs::read(args.next().ok_or("fixture required")?).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let worker = PathBuf::from(args.next().ok_or("worker required")?);
    let replay_verifier = PathBuf::from(args.next().ok_or("replay verifier required")?);
    let cli = PathBuf::from(args.next().ok_or("jacobian cli required")?);
    let destination = args.next().map(PathBuf::from);
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let mut load: ResearchPlanarRequest =
        serde_json::from_value(fixture["load"].clone()).map_err(|e| e.to_string())?;
    let mut support: ResearchPlanarSupportRequest =
        serde_json::from_value(fixture["support"].clone()).map_err(|e| e.to_string())?;
    let graded_mesh_checked = if env::var_os("GENDESIGN_TEST_GRADED_CUBOID_MESH").is_some() {
        let map: Value = serde_json::from_slice(&service.store.read(&revision.face_map.digest)?)
            .map_err(|e| e.to_string())?;
        let object = map["bindings"]
            .as_array()
            .and_then(|v| v.first())
            .and_then(|b| b["object_id"].as_u64())
            .ok_or("OBJECT_MISSING")?;
        let fractions: [Vec<f64>; 3] = match env::var("GENDESIGN_TEST_GRADED_CUBOID_MESH") {
            Ok(value) if value.starts_with('[') => {
                serde_json::from_str(&value).map_err(|e| e.to_string())?
            }
            _ => [vec![0., 0.25, 1.], vec![0., 0.25, 1.], vec![0., 0.25, 1.]],
        };
        let req = Request::ResearchCuboidMeshWithFractions {
            project_id: project.clone(),
            revision_id: revision.revision_id.clone(),
            object_id: object,
            fractions: fractions.clone(),
        };
        let wire = canonical(&req)?;
        let reply = service.handle(serde_json::from_slice(&wire).map_err(|e| e.to_string())?)?;
        if reply["mesh_sha256"] != digest(&canonical(&load.mesh)?)
            || reply["fractions"] != json!(fractions)
            || reply["analysis_admitted"] != false
            || reply["project_id"] != project
            || reply["revision_id"] != revision.revision_id
        {
            return Err("GRADED_MESH_MISMATCH".into());
        }
        let bad = Request::ResearchCuboidMeshWithFractions {
            project_id: project.clone(),
            revision_id: revision.revision_id.clone(),
            object_id: object,
            fractions: [vec![0., 0.5, 0.5, 1.], vec![0., 1.], vec![0., 1.]],
        };
        if service.handle(bad).is_ok()
            || service
                .handle(Request::ResearchCuboidMeshWithFractions {
                    project_id: gendesign_contracts::id(),
                    revision_id: revision.revision_id.clone(),
                    object_id: object,
                    fractions,
                })
                .is_ok()
        {
            return Err("GRADED_MESH_REFUSAL_FAILED".into());
        }
        true
    } else {
        false
    };
    let generated_cuboid_mesh = env::var_os("GENDESIGN_TEST_GENERATE_CUBOID_MESH").is_some();
    if generated_cuboid_mesh {
        let map: Value = serde_json::from_slice(&service.store.read(&revision.face_map.digest)?)
            .map_err(|e| e.to_string())?;
        let object = map["bindings"]
            .as_array()
            .and_then(|v| v.first())
            .and_then(|b| b["object_id"].as_u64())
            .ok_or("OBJECT_MISSING")?;
        let mesh_path = root.path().join("generated-mesh.json");
        let result = gendesign_artifacts::research_cuboid_client::generate_to_file(
            &project,
            &revision.revision_id,
            object,
            [8, 8, 8],
            &mesh_path,
            |request| {
                let wire = canonical(request)?;
                let reply =
                    service.handle(serde_json::from_slice(&wire).map_err(|e| e.to_string())?)?;
                serde_json::from_slice(&canonical(&reply)?).map_err(|e| e.to_string())
            },
        )?;
        let saved = fs::read(&mesh_path).map_err(|e| e.to_string())?;
        if result["analysis_admitted"] != false
            || result["tessellation_partition"] != "six_rectangles_with_two_diagonal_triangles_each"
            || result["qualification"] != "research_only_unqualified"
            || result["project_id"] != project
            || result["revision_id"] != revision.revision_id
            || result["source_surface_sha256"] != revision.surface.digest
            || result["face_map_sha256"] != revision.face_map.digest
            || result["mesh_sha256"] != digest(&canonical(&load.mesh)?)
            || saved != canonical(&load.mesh)?
        {
            return Err("GENERATED_CUBOID_MESH_MISMATCH".into());
        }
        if service
            .handle(Request::ResearchCuboidMesh {
                project_id: gendesign_contracts::id(),
                revision_id: revision.revision_id.clone(),
                object_id: object,
                divisions: [1, 1, 1],
            })
            .is_ok()
            || service
                .handle(Request::ResearchCuboidMesh {
                    project_id: project.clone(),
                    revision_id: revision.revision_id.clone(),
                    object_id: u64::MAX,
                    divisions: [1, 1, 1],
                })
                .is_ok()
            || service
                .handle(Request::ResearchCuboidMesh {
                    project_id: project.clone(),
                    revision_id: revision.revision_id.clone(),
                    object_id: object,
                    divisions: [0, 1, 1],
                })
                .is_ok()
        {
            return Err("CUBOID_MESH_REFUSAL_FAILED".into());
        }
        load.mesh = serde_json::from_slice(&saved).map_err(|e| e.to_string())?;
        support.mesh = load.mesh.clone();
    }
    let derived_rectilinear_faces =
        env::var_os("GENDESIGN_TEST_DERIVE_RECTILINEAR_FACES").is_some();
    if derived_rectilinear_faces {
        let normal = |faces: &[[usize; 4]]| {
            let mut result: Vec<_> = faces
                .iter()
                .map(|f| {
                    let mut v = *f;
                    v.sort_unstable();
                    v
                })
                .collect();
            result.sort_unstable();
            result
        };
        if service
            .research_rectilinear_faces(
                &gendesign_contracts::id(),
                &revision.revision_id,
                &load.mesh,
                &load.load_case_name,
            )
            .is_ok()
            || service
                .research_rectilinear_faces(&project, &revision.revision_id, &load.mesh, "missing")
                .is_ok()
        {
            return Err("RECTILINEAR_SCOPE_REFUSAL_FAILED".into());
        }
        let call = |mesh: &gendesign_analysis::fem::HexMesh,
                    name: &str|
         -> Result<gendesign_service::ResearchRectilinearFaceResult, String> {
            let mesh_file = root
                .path()
                .join(format!("mesh-{}.json", gendesign_contracts::id()));
            fs::write(&mesh_file, canonical(mesh)?).map_err(|e| e.to_string())?;
            let value = gendesign_artifacts::research_rectilinear_client::derive(
                &project,
                &revision.revision_id,
                name,
                &mesh_file,
                |request| {
                    let bytes = canonical(request)?;
                    let decoded = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                    let reply = service.handle(decoded)?;
                    serde_json::from_slice(&canonical(&reply)?).map_err(|e| e.to_string())
                },
            )?;
            serde_json::from_value(value).map_err(|e| e.to_string())
        };
        let l = call(&load.mesh, &load.load_case_name)?;
        let s = call(&support.mesh, &support.support_case_name)?;
        if l.project_id != project
            || s.project_id != project
            || l.revision_id != revision.revision_id
            || s.revision_id != revision.revision_id
            || l.analysis_admitted
            || s.analysis_admitted
            || normal(&l.boundary.mesh_faces) != normal(&load.mesh_faces)
            || normal(&s.boundary.mesh_faces) != normal(&support.mesh_faces)
        {
            return Err("RECTILINEAR_FACE_DERIVATION_MISMATCH".into());
        }
        let mut shifted = load.mesh.clone();
        for node in &mut shifted.nodes_m {
            node[0] += 0.001;
        }
        if service
            .research_rectilinear_faces(
                &project,
                &revision.revision_id,
                &shifted,
                &load.load_case_name,
            )
            .is_ok()
        {
            return Err("RECTILINEAR_WRONG_MESH_ACCEPTED".into());
        }
        load.mesh_faces = l.boundary.mesh_faces;
        support.mesh_faces = s.boundary.mesh_faces;
    }
    let l = service.research_captured_planar_transfer(&project, &revision.revision_id, &load)?;
    let s = service.research_captured_planar_support(&project, &revision.revision_id, &support)?;
    if l.mesh_sha256 != s.mesh_sha256
        || l.revision_id != s.revision_id
        || l.analysis_admitted
        || s.analysis_admitted
    {
        return Err("BOUNDARY_IDENTITY_MISMATCH".into());
    }
    let compact = env::var_os("GENDESIGN_TEST_COMPACT_BOUNDARIES").is_some();
    let mut load_request = serde_json::to_value(&load).map_err(|e| e.to_string())?;
    let mut support_request = serde_json::to_value(&support).map_err(|e| e.to_string())?;
    if compact {
        for value in [&mut load_request, &mut support_request] {
            let object = value.as_object_mut().ok_or("BOUNDARY_REQUEST_INVALID")?;
            object.remove("mesh");
            object.insert("mesh_ref_sha256".into(), json!(l.mesh_sha256));
        }
    }
    let evidence = json!({"case_name":"service", "load_case_name":l.load_case_name,
        "support_case_name":s.support_case_name,"face_map_sha256":l.face_map_sha256,
        "mesh_sha256":l.mesh_sha256,"load_mesh_faces_sha256":l.mesh_faces_sha256,
        "support_mesh_faces_sha256":s.mesh_faces_sha256,"load_request_sha256":digest(&canonical(&load_request)?),
        "support_request_sha256":digest(&canonical(&support_request)?),
        "forces_sha256":digest(&canonical(&l.captured.transfer.forces)?),
        "constraints_sha256":digest(&canonical(&s.constraints)?),
        "load_source_triangle_coverage": l.captured.transfer.source_triangle_coverage,
        "support_source_triangle_coverage": s.coverage.source_triangle_coverage,
        "load_request":load_request,"support_request":support_request});
    let mut input_value = json!({"schema_version":1,"revision_id":revision.revision_id,
        "source_surface_sha256":revision.surface.digest,
        "process_sha256":digest(&canonical(&revision.study.process_profile)?),"experimental_unqualified":true,"boundary_evidence":[evidence],
        "study":{"schema_version":1,"mesh":load.mesh,"material":fixture["material"],
        "cases":[{"name":"service","constraints":s.constraints,"forces":l.captured.transfer.forces}]}});
    let mut auto_material_status = "not_checked".to_owned();
    let mut resource_context = Value::Null;
    if compact {
        let material: gendesign_analysis::OrthotropicElastic =
            serde_json::from_value(fixture["material"].clone()).map_err(|e| e.to_string())?;
        let make_case = || gendesign_service::ResearchPreparedCase {
            name: "service".into(),
            load: load.clone(),
            support: support.clone(),
        };
        let built = service.prepare_research_multi_input(
            &project,
            &revision.revision_id,
            material.clone(),
            vec![make_case()],
        )?;
        input_value["study"]["material"] =
            serde_json::to_value(&material).map_err(|e| e.to_string())?;
        if built != canonical(&input_value)? {
            return Err("BUILDER_INPUT_MISMATCH".into());
        }
        let auto_spec:gendesign_artifacts::research_cuboid_prepare::CuboidPreparation=serde_json::from_value(json!({"schema_version":1,"material":fixture["material"],"surface_weld_tolerance_m":1e-9,"plane_tolerance_m":1e-9,"moment_origin_m":[0.,0.,0.],"cases":[{"name":"service","load_case_name":load.load_case_name,"support_case_name":support.support_case_name}]})).map_err(|e|e.to_string())?;
        let auto_mesh = root.path().join("auto-mesh.json");
        fs::write(&auto_mesh, canonical(&load.mesh)?).map_err(|e| e.to_string())?;
        let auto_path = root.path().join("auto-input.json");
        let exchange_auto = |req: &Request| {
            let bytes = canonical(req)?;
            let decoded = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            service.handle(decoded)
        };
        #[cfg(feature = "exact-jacobian")]
        if env::var_os("GENDESIGN_TEST_REQUIRE_MESH_POLICY").is_some() {
            let mut with_policy = auto_spec.clone();
            with_policy.mesh_screen_policy = Some(
                gendesign_contracts::research_mesh_policy::ResearchMeshScreenPolicy {
                    schema_version: 1,
                    near_node_tolerance_m: 1e-9,
                    require_rectilinear_partition: false,
                    require_cell_injectivity: false,
                },
            );
            let path = root.path().join("auto-with-mesh-policy.json");
            gendesign_artifacts::research_cuboid_prepare::prepare_to_file(
                &project,
                &revision.revision_id,
                &auto_mesh,
                with_policy,
                &path,
                exchange_auto,
            )?;
            let result: Value =
                serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            if result["mesh_screen_policy"]
                != json!({"schema_version":1,"near_node_tolerance_m":1e-9})
            {
                return Err("AUTO_PREPARATION_POLICY_MISSING".into());
            }
        }
        let auto = gendesign_artifacts::research_cuboid_prepare::prepare_to_file(
            &project,
            &revision.revision_id,
            &auto_mesh,
            auto_spec.clone(),
            &auto_path,
            exchange_auto,
        )?;
        if auto["analysis_admitted"] != false
            || auto["geometry_scope"] != "captured_cuboid_tessellation_only"
            || auto["mesh_sha256"] != digest(&canonical(&load.mesh)?)
            || auto["parsed_spec_sha256"] != digest(&canonical(&auto_spec)?)
            || auto["source_surface_sha256"] != revision.surface.digest
            || auto["face_map_sha256"] != revision.face_map.digest
        {
            return Err("AUTO_PREPARATION_SCOPE_INVALID".into());
        }
        auto_material_status = auto["material_comparison"]["status"]
            .as_str()
            .ok_or("AUTO_MATERIAL_CONTEXT_MISSING")?
            .to_owned();
        let expected_status = match env::var("GENDESIGN_TEST_CAPTURE_MATERIAL").as_deref() {
            Ok("match") => "tensor_values_match",
            Ok("mismatch") => "tensor_values_differ",
            _ => "captured_material_missing",
        };
        if auto_material_status != expected_status {
            return Err("AUTO_MATERIAL_CONTEXT_INVALID".into());
        }
        let auto_input = fs::read(&auto_path).map_err(|e| e.to_string())?;
        let auto_job =
            service.research_submit_multi(&project, &revision.revision_id, &auto_input)?;
        let auto_result = service.research_run_multi(&project, &auto_job, &worker)?;
        if let Ok(mode) = env::var("GENDESIGN_TEST_CHECK_EXTRA_LIMITS") {
            let expected_launcher = match mode.as_str() {
                "launcher" => true,
                "direct" => false,
                _ => return Err("TEST_LIMIT_MODE_INVALID".into()),
            };
            let status = service.research_status(&project, &auto_job)?;
            let attempt = &status["last_attempt"];
            if attempt["virtual_limit_request_status"] != "requested"
                || attempt["requested_virtual_limit_bytes"] != 268435456_u64
                || attempt["cpu_limit_request_status"] != "requested"
                || attempt["requested_cpu_limit_seconds"] != 30
                || attempt["file_limit_request_status"] != "requested"
                || attempt["requested_file_limit_bytes"] != 33554432_u64
                || attempt["launcher_configured"] != expected_launcher
                || attempt.get("effective_cpu_limit_seconds").is_some()
            {
                return Err("RESOURCE_REQUEST_STATUS_INVALID".into());
            }
            if expected_launcher {
                let observed = &attempt["limit_observation"];
                if observed["status"] != "requested_limits_observed_at_sample"
                    || observed["cpu_seconds"]["hard"]
                        .as_u64()
                        .is_none_or(|v| v > 30)
                    || observed["file_bytes"]["hard"]
                        .as_u64()
                        .is_none_or(|v| v > 33554432)
                    || observed["virtual_bytes"]["hard"]
                        .as_u64()
                        .is_none_or(|v| v > 268435456)
                {
                    return Err("RESOURCE_LIMIT_OBSERVATION_MISSING".into());
                }
            } else if !attempt["limit_observation"].is_null() {
                return Err("UNEXPECTED_DIRECT_LIMIT_OBSERVATION".into());
            }
            let reopened = Service::open(&service.root)?;
            if reopened.research_status(&project, &auto_job)?["last_attempt"] != *attempt
                || reopened.research_attempt_history(&project, &auto_job)?["attempts"][0]
                    != *attempt
                || reopened
                    .research_status(&gendesign_contracts::id(), &auto_job)
                    .is_ok()
            {
                return Err("RESOURCE_REQUEST_REOPEN_INVALID".into());
            }
            resource_context = attempt.clone();
        }
        let auto_bundle = root.path().join("auto-bundle");
        service.research_export_multi(&project, &auto_job, &auto_bundle)?;
        let auto_replay = gendesign_service::replay_research_boundaries(&auto_bundle)?;
        if auto_result["qualification"] != "research_only_unqualified"
            || auto_replay["replayed_cases"] != json!(["service"])
        {
            return Err("AUTO_PREPARATION_LIFECYCLE_INVALID".into());
        }
        let bad_path = root.path().join("auto-bad.json");
        if gendesign_artifacts::research_cuboid_prepare::prepare_to_file(
            &project,
            &revision.revision_id,
            &auto_mesh,
            auto_spec.clone(),
            &bad_path,
            |req| {
                let mut response = exchange_auto(req)?;
                if matches!(req, Request::ResearchRectilinearFaces { .. }) {
                    response["boundary"]["mesh_faces"][0][0] = json!(999999);
                }
                Ok(response)
            },
        )
        .is_ok()
            || bad_path.exists()
        {
            return Err("AUTO_BAD_BOUNDARY_ACCEPTED".into());
        }
        let wrong_face_path = root.path().join("auto-wrong-face.json");
        if gendesign_artifacts::research_cuboid_prepare::prepare_to_file(
            &project,
            &revision.revision_id,
            &auto_mesh,
            auto_spec.clone(),
            &wrong_face_path,
            |req| {
                let mut response = exchange_auto(req)?;
                if matches!(req, Request::ResearchRectilinearFaces { .. }) {
                    let face = response["boundary"]["mesh_faces"][0]
                        .as_array_mut()
                        .ok_or("FACE_INVALID")?;
                    face.swap(1, 2);
                }
                Ok(response)
            },
        )
        .is_ok()
            || wrong_face_path.exists()
        {
            return Err("AUTO_WRONG_ORDERED_FACE_ACCEPTED".into());
        }
        let changed_path = root.path().join("auto-wrong-source.json");
        if gendesign_artifacts::research_cuboid_prepare::prepare_to_file(
            &project,
            &revision.revision_id,
            &auto_mesh,
            auto_spec.clone(),
            &changed_path,
            |req| {
                let mut response = exchange_auto(req)?;
                if matches!(req, Request::ResearchPrepareMulti { .. }) {
                    response["input"]["source_surface_sha256"] = json!("0".repeat(64));
                }
                Ok(response)
            },
        )
        .is_ok()
            || changed_path.exists()
        {
            return Err("AUTO_WRONG_SOURCE_ACCEPTED".into());
        }
        let mut missing = auto_spec;
        missing.cases[0].support_case_name = "missing".into();
        if gendesign_artifacts::research_cuboid_prepare::prepare_to_file(
            &project,
            &revision.revision_id,
            &auto_mesh,
            missing,
            &bad_path,
            exchange_auto,
        )
        .is_ok()
        {
            return Err("AUTO_MISSING_CASE_ACCEPTED".into());
        }
        let mut shared_load = serde_json::to_value(&load).map_err(|e| e.to_string())?;
        let mut shared_support = serde_json::to_value(&support).map_err(|e| e.to_string())?;
        shared_load.as_object_mut().ok_or("load")?.remove("mesh");
        shared_support
            .as_object_mut()
            .ok_or("support")?
            .remove("mesh");
        let prep: gendesign_contracts::ResearchPreparation = serde_json::from_value(json!({"schema_version":1,"mesh":load.mesh,"material":fixture["material"],"cases":[{"name":"service","load":shared_load,"support":shared_support}]})).map_err(|e|e.to_string())?;
        let exchange = |req: &Request| {
            let wire = canonical(req)?;
            let req = serde_json::from_slice(&wire).map_err(|e| e.to_string())?;
            let reply = service.handle(req)?;
            serde_json::from_slice(&canonical(&reply)?).map_err(|e| e.to_string())
        };
        #[cfg(feature = "exact-jacobian")]
        if env::var_os("GENDESIGN_TEST_REQUIRE_MESH_POLICY").is_some() {
            let mut requested = prep.clone();
            requested.mesh_screen_policy = Some(
                gendesign_contracts::research_mesh_policy::ResearchMeshScreenPolicy {
                    schema_version: 1,
                    near_node_tolerance_m: 1e-9,
                    require_rectilinear_partition: false,
                    require_cell_injectivity: false,
                },
            );
            let path = root.path().join("prepared-with-mesh-policy.json");
            gendesign_artifacts::research_prepare_client::prepare_to_file(
                &project,
                &revision.revision_id,
                requested.clone(),
                &path,
                exchange,
            )?;
            let result: Value =
                serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            if result["mesh_screen_policy"]
                != json!({"schema_version":1,"near_node_tolerance_m":1e-9})
            {
                return Err("PREPARATION_POLICY_MISSING".into());
            }
            for mutation in ["remove", "change", "null", "add"] {
                let path = root.path().join(format!("prepared-policy-{mutation}.json"));
                let sent = if mutation == "add" {
                    prep.clone()
                } else {
                    requested.clone()
                };
                if gendesign_artifacts::research_prepare_client::prepare_to_file(
                    &project,
                    &revision.revision_id,
                    sent,
                    &path,
                    |req| {
                        let mut reply = exchange(req)?;
                        match mutation {
                            "remove" => {
                                reply["input"]
                                    .as_object_mut()
                                    .ok_or("input")?
                                    .remove("mesh_screen_policy");
                            }
                            "change" => {
                                reply["input"]["mesh_screen_policy"]["near_node_tolerance_m"] =
                                    json!(1e-8)
                            }
                            "null" => reply["input"]["mesh_screen_policy"] = Value::Null,
                            _ => {
                                reply["input"]["mesh_screen_policy"] =
                                    json!({"schema_version":1,"near_node_tolerance_m":1e-9})
                            }
                        }
                        reply["input_sha256"] = json!(digest(&canonical(&reply["input"])?));
                        Ok(reply)
                    },
                )
                .is_ok()
                    || path.exists()
                {
                    return Err(format!("PREPARATION_POLICY_TAMPER_ACCEPTED:{mutation}"));
                }
            }
            requested
                .mesh_screen_policy
                .as_mut()
                .ok_or("policy")?
                .near_node_tolerance_m = 1.0;
            if service
                .research_prepare_multi(&project, &revision.revision_id, requested)
                .is_ok()
            {
                return Err("PREPARATION_POLICY_SCREEN_BYPASSED".into());
            }
        }
        let prepared_path = root.path().join("prepared-input.json");
        let receipt = gendesign_artifacts::research_prepare_client::prepare_to_file(
            &project,
            &revision.revision_id,
            prep.clone(),
            &prepared_path,
            exchange,
        )?;
        if receipt["analysis_admitted"] != false
            || fs::read(&prepared_path).map_err(|e| e.to_string())? != built
        {
            return Err("WIRE_PREPARATION_MISMATCH".into());
        }
        if gendesign_artifacts::research_prepare_client::prepare_to_file(
            &project,
            &revision.revision_id,
            prep.clone(),
            &prepared_path,
            exchange,
        )
        .is_ok()
        {
            return Err("WIRE_PREPARATION_OVERWRITE".into());
        }
        let tampered_path = root.path().join("tampered-input.json");
        if gendesign_artifacts::research_prepare_client::prepare_to_file(
            &project,
            &revision.revision_id,
            prep.clone(),
            &tampered_path,
            |req| {
                let mut reply = exchange(req)?;
                reply["analysis_admitted"] = json!(true);
                Ok(reply)
            },
        )
        .is_ok()
            || tampered_path.exists()
        {
            return Err("WIRE_PREPARATION_BAD_REPLY_ACCEPTED".into());
        }
        let policy_path = root.path().join("tampered-policy.json");
        if gendesign_artifacts::research_prepare_client::prepare_to_file(&project,&revision.revision_id,prep.clone(),&policy_path,|req| {
            let mut reply=exchange(req)?;
            let evidence=&mut reply["input"]["boundary_evidence"][0];
            evidence["load_request"]["transfer_policy"]=json!({"max_force_mismatch_n":1.,"max_moment_mismatch_nm":1.,"max_uncovered_source_fraction":1.,"max_excess_mesh_fraction":1.});
            evidence["load_request_sha256"]=json!(digest(&canonical(&evidence["load_request"])?));
            reply["input_sha256"]=json!(digest(&canonical(&reply["input"])?));
            Ok(reply)
        }).is_ok() || policy_path.exists() {return Err("WIRE_PREPARATION_ADDED_POLICY_ACCEPTED".into());}
        let mut ambiguous = prep.clone();
        ambiguous.cases[0].load["mesh"] = json!({});
        if exchange(&Request::ResearchPrepareMulti {
            project_id: project.clone(),
            revision_id: revision.revision_id.clone(),
            preparation: Box::new(ambiguous),
        })
        .is_ok()
        {
            return Err("WIRE_PREPARATION_AMBIGUOUS_MESH_ACCEPTED".into());
        }
        if exchange(&Request::ResearchPrepareMulti {
            project_id: gendesign_contracts::id(),
            revision_id: revision.revision_id.clone(),
            preparation: Box::new(prep),
        })
        .is_ok()
        {
            return Err("WIRE_PREPARATION_WRONG_PROJECT_ACCEPTED".into());
        }
        input_value = serde_json::from_slice(&built).map_err(|e| e.to_string())?;
        let mut second = make_case();
        second.name = "second".into();
        let multi = service.prepare_research_multi_input(
            &project,
            &revision.revision_id,
            material.clone(),
            vec![make_case(), second],
        )?;
        let multi: Value = serde_json::from_slice(&multi).map_err(|e| e.to_string())?;
        if multi["study"]["cases"]
            .as_array()
            .is_none_or(|v| v.len() != 2)
            || multi["boundary_evidence"]
                .as_array()
                .is_none_or(|v| v.len() != 2)
        {
            return Err("BUILDER_MULTICASE_INVALID".into());
        }
        let mut invalid_material = material.clone();
        invalid_material.young_moduli_pa[0] = 0.0;
        if service
            .prepare_research_multi_input(
                &project,
                &revision.revision_id,
                invalid_material,
                vec![make_case()],
            )
            .is_ok()
        {
            return Err("BUILDER_INVALID_MATERIAL_ACCEPTED".into());
        }
        let mut different = make_case();
        different.support.mesh.nodes_m[0][0] += 0.001;
        if service
            .prepare_research_multi_input(
                &project,
                &revision.revision_id,
                material.clone(),
                vec![different],
            )
            .is_ok()
            || service
                .prepare_research_multi_input(
                    &gendesign_contracts::id(),
                    &revision.revision_id,
                    material.clone(),
                    vec![make_case()],
                )
                .is_ok()
            || service
                .prepare_research_multi_input(
                    &project,
                    &revision.revision_id,
                    material.clone(),
                    vec![make_case(), make_case()],
                )
                .is_ok()
            || service
                .prepare_research_multi_input(&project, &revision.revision_id, material, vec![])
                .is_ok()
        {
            return Err("BUILDER_REFUSAL_FAILED".into());
        }
    }
    let required_mesh_policy = env::var_os("GENDESIGN_TEST_REQUIRE_MESH_POLICY").is_some();
    if required_mesh_policy {
        input_value["mesh_screen_policy"] =
            json!({"schema_version":1,"near_node_tolerance_m":1e-9});
    }
    let input = canonical(&input_value)?;
    if compact {
        let mut wrong = input_value.clone();
        wrong["boundary_evidence"][0]["load_request"]["mesh_ref_sha256"] = json!("0".repeat(64));
        wrong["boundary_evidence"][0]["load_request_sha256"] = json!(digest(&canonical(
            &wrong["boundary_evidence"][0]["load_request"]
        )?));
        if !matches!(service.research_submit_multi(&project,&revision.revision_id,&canonical(&wrong)?),Err(e) if e=="BOUNDARY_EVIDENCE_REQUEST_MISMATCH")
        {
            return Err("WRONG_COMPACT_MESH_ACCEPTED".into());
        }
    }
    // Reconstruct the older request shape: neither coverage arrays nor the
    // new per-triangle policy fields existed in historical research inputs.
    let mut legacy = input_value.clone();
    let legacy_mesh = legacy["study"]["mesh"].clone();
    let legacy_record = legacy["boundary_evidence"][0]
        .as_object_mut()
        .ok_or("EVIDENCE_INVALID")?;
    legacy_record.remove("load_source_triangle_coverage");
    legacy_record.remove("support_source_triangle_coverage");
    for (request_name, policy_name, digest_name) in [
        ("load_request", "transfer_policy", "load_request_sha256"),
        (
            "support_request",
            "coverage_policy",
            "support_request_sha256",
        ),
    ] {
        if let Some(request) = legacy_record
            .get_mut(request_name)
            .and_then(Value::as_object_mut)
            && request.remove("mesh_ref_sha256").is_some()
        {
            request.insert("mesh".into(), legacy_mesh.clone());
        }
        if let Some(policy) = legacy_record[request_name][policy_name].as_object_mut() {
            policy.remove("max_uncovered_source_triangle_fraction");
        }
        legacy_record.insert(
            digest_name.into(),
            json!(digest(&canonical(&legacy_record[request_name])?)),
        );
    }
    let legacy_bytes = canonical(&legacy)?;
    let legacy_supported = if legacy_bytes.len() > gendesign_contracts::MAX_ARTIFACT {
        if !matches!(service.research_submit_multi(&project,&revision.revision_id,&legacy_bytes),Err(e) if e=="RESEARCH_INPUT_LIMIT")
        {
            return Err("OVERSIZED_LEGACY_NOT_REFUSED".into());
        }
        false
    } else {
        service.research_submit_multi(&project, &revision.revision_id, &legacy_bytes)?;
        true
    };
    let mut changed = input_value.clone();
    changed["boundary_evidence"] = Value::Null;
    if service
        .research_submit_multi(&project, &revision.revision_id, &canonical(&changed)?)
        .is_ok()
    {
        return Err("NULL_EVIDENCE_ACCEPTED".into());
    }
    changed = input_value.clone();
    changed["boundary_evidence"][0]["load_request"]["mesh_faces"][0][0] = json!(999999);
    if service
        .research_submit_multi(&project, &revision.revision_id, &canonical(&changed)?)
        .is_ok()
    {
        return Err("CHANGED_PREPARATION_REQUEST_ACCEPTED".into());
    }
    changed = input_value.clone();
    changed["study"]["cases"][0]["forces"][0]["force_n"][1] = json!(123.);
    if service
        .research_submit_multi(&project, &revision.revision_id, &canonical(&changed)?)
        .is_ok()
    {
        return Err("CHANGED_BOUNDARY_ACCEPTED".into());
    }
    changed = input_value.clone();
    changed["study"]["cases"][0]["forces"][0]["force_n"][1] = json!(123.);
    changed["boundary_evidence"][0]["forces_sha256"] =
        json!(digest(&canonical(&changed["study"]["cases"][0]["forces"])?));
    if !matches!(service.research_submit_multi(&project, &revision.revision_id, &canonical(&changed)?), Err(e) if e == "BOUNDARY_EVIDENCE_REPLAY_MISMATCH")
    {
        return Err("REHASHED_FORCE_ACCEPTED_OR_WRONG_REFUSAL".into());
    }
    changed = input_value.clone();
    changed["study"]["cases"][0]["constraints"][0]["axis"] = json!(2);
    changed["boundary_evidence"][0]["constraints_sha256"] = json!(digest(&canonical(
        &changed["study"]["cases"][0]["constraints"]
    )?));
    if !matches!(service.research_submit_multi(&project, &revision.revision_id, &canonical(&changed)?), Err(e) if e == "BOUNDARY_EVIDENCE_REPLAY_MISMATCH")
    {
        return Err("REHASHED_CONSTRAINT_ACCEPTED_OR_WRONG_REFUSAL".into());
    }
    changed = input_value.clone();
    changed["boundary_evidence"][0]["face_map_sha256"] = json!("0".repeat(64));
    if service
        .research_submit_multi(&project, &revision.revision_id, &canonical(&changed)?)
        .is_ok()
    {
        return Err("WRONG_FACE_MAP_ACCEPTED".into());
    }
    changed = input_value.clone();
    changed["boundary_evidence"][0]["support_source_triangle_coverage"][0]["overlap_area_m2"] =
        json!(0.0);
    if !matches!(service.research_submit_multi(&project, &revision.revision_id, &canonical(&changed)?), Err(e) if e == "BOUNDARY_EVIDENCE_SOURCE_COVERAGE_MISMATCH")
    {
        return Err("CHANGED_TRIANGLE_EVIDENCE_ACCEPTED".into());
    }
    let mut triangle_limit_replay_refused = false;
    if support
        .coverage_policy
        .as_ref()
        .and_then(|p| p.max_uncovered_source_triangle_fraction)
        .is_some()
    {
        changed = input_value.clone();
        changed["boundary_evidence"][0]["support_request"]["coverage_policy"]["max_uncovered_source_triangle_fraction"] =
            json!(0.1);
        changed["boundary_evidence"][0]["support_request_sha256"] = json!(digest(&canonical(
            &changed["boundary_evidence"][0]["support_request"]
        )?));
        if !matches!(service.research_submit_multi(&project, &revision.revision_id, &canonical(&changed)?), Err(e) if e == "RESEARCH_SUPPORT_SOURCE_TRIANGLE_COVERAGE_EXCEEDED")
        {
            return Err("SOURCE_TRIANGLE_LIMIT_REPLAY_NOT_REFUSED".into());
        }
        triangle_limit_replay_refused = true;
        changed = input_value.clone();
        changed["boundary_evidence"][0]
            .as_object_mut()
            .ok_or("EVIDENCE_INVALID")?
            .remove("support_source_triangle_coverage");
        if !matches!(service.research_submit_multi(&project, &revision.revision_id, &canonical(&changed)?), Err(e) if e == "BOUNDARY_EVIDENCE_SOURCE_COVERAGE_MISSING")
        {
            return Err("MISSING_SOURCE_TRIANGLE_EVIDENCE_ACCEPTED".into());
        }
    }
    let mut node_limit_replay_refused = false;
    if support
        .coverage_policy
        .as_ref()
        .and_then(|p| p.max_node_distance_m)
        .is_some()
    {
        changed = input_value.clone();
        changed["boundary_evidence"][0]["support_request"]["coverage_policy"]["max_node_distance_m"] =
            json!(0.0);
        changed["boundary_evidence"][0]["support_request_sha256"] = json!(digest(&canonical(
            &changed["boundary_evidence"][0]["support_request"]
        )?));
        if !matches!(service.research_submit_multi(&project, &revision.revision_id, &canonical(&changed)?), Err(e) if e == "RESEARCH_SUPPORT_NODE_OUTSIDE_LIMIT")
        {
            return Err("NODE_LIMIT_REPLAY_NOT_REFUSED".into());
        }
        node_limit_replay_refused = true;
    }
    let mut load_limit_replay_refused = false;
    let mut load_face_limit_replay_refused = false;
    if load
        .transfer_policy
        .as_ref()
        .and_then(|p| p.max_uncovered_source_triangle_fraction)
        .is_some()
    {
        changed = input_value.clone();
        changed["boundary_evidence"][0]
            .as_object_mut()
            .ok_or("EVIDENCE_INVALID")?
            .remove("load_source_triangle_coverage");
        if !matches!(service.research_submit_multi(&project, &revision.revision_id, &canonical(&changed)?), Err(e) if e == "BOUNDARY_EVIDENCE_SOURCE_COVERAGE_MISSING")
        {
            return Err("MISSING_LOAD_SOURCE_TRIANGLE_EVIDENCE_ACCEPTED".into());
        }
        changed = input_value.clone();
        changed["boundary_evidence"][0]["load_source_triangle_coverage"][0]["overlap_area_m2"] =
            json!(0.0);
        if !matches!(service.research_submit_multi(&project, &revision.revision_id, &canonical(&changed)?), Err(e) if e == "BOUNDARY_EVIDENCE_SOURCE_COVERAGE_MISMATCH")
        {
            return Err("CHANGED_LOAD_TRIANGLE_EVIDENCE_ACCEPTED".into());
        }
    }
    if load.transfer_policy.is_some() {
        if l.transfer_policy_status.as_deref() != Some("caller_limits_met_unqualified") {
            return Err("LOAD_POLICY_STATUS_MISSING".into());
        }
        changed = input_value.clone();
        changed["boundary_evidence"][0]["load_request"]["transfer_policy"]["max_uncovered_source_fraction"] =
            json!(0.0);
        changed["boundary_evidence"][0]["load_request_sha256"] = json!(digest(&canonical(
            &changed["boundary_evidence"][0]["load_request"]
        )?));
        if !matches!(service.research_submit_multi(&project, &revision.revision_id, &canonical(&changed)?), Err(e) if e == "RESEARCH_LOAD_POLICY_EXCEEDED")
        {
            return Err("LOAD_LIMIT_REPLAY_NOT_REFUSED".into());
        }
        load_limit_replay_refused = true;
        if load
            .transfer_policy
            .as_ref()
            .and_then(|p| p.max_uncovered_face_fraction)
            .is_some()
        {
            changed = input_value.clone();
            changed["boundary_evidence"][0]["load_request"]["transfer_policy"]["max_uncovered_face_fraction"] =
                json!(0.0);
            changed["boundary_evidence"][0]["load_request_sha256"] = json!(digest(&canonical(
                &changed["boundary_evidence"][0]["load_request"]
            )?));
            if !matches!(service.research_submit_multi(&project, &revision.revision_id, &canonical(&changed)?), Err(e) if e == "RESEARCH_LOAD_FACE_COVERAGE_EXCEEDED")
            {
                return Err("LOAD_FACE_LIMIT_REPLAY_NOT_REFUSED".into());
            }
            load_face_limit_replay_refused = true;
        }
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        for mode in ["exit", "timeout", "cancel"] {
            let exits = mode == "exit";
            let marker = root.path().join(format!("descendant-{mode}"));
            let script_path = root.path().join(format!("worker-{mode}"));
            let script = format!(
                "#!/usr/bin/python3\nimport subprocess,sys,time\np=subprocess.Popen(['/usr/bin/python3','-c','import time;time.sleep(8)'])\nopen({:?},'w').write(str(p.pid))\n{}\n",
                marker.to_string_lossy(),
                if exits {
                    "sys.exit(23)"
                } else {
                    "time.sleep(8)"
                }
            );
            fs::write(&script_path, script).map_err(|e| e.to_string())?;
            fs::set_permissions(&script_path, fs::Permissions::from_mode(0o700))
                .map_err(|e| e.to_string())?;
            let probe = service.research_submit_multi(&project, &revision.revision_id, &input)?;
            let start = std::time::Instant::now();
            let failure = if mode == "cancel" {
                let cloned = service.clone();
                let p = project.clone();
                let j = probe.clone();
                let worker_path = script_path.clone();
                let task = std::thread::spawn(move || {
                    cloned.research_run_multi_with_timeout(
                        &p,
                        &j,
                        &worker_path,
                        std::time::Duration::from_secs(6),
                    )
                });
                while !marker.exists() {
                    if start.elapsed() >= std::time::Duration::from_secs(4) {
                        return Err("DESCENDANT_DID_NOT_START".into());
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                service.research_cancel(&project, &probe)?;
                task.join().map_err(|_| "DESCENDANT_SUPERVISOR_PANICKED")?
            } else {
                service.research_run_multi_with_timeout(
                    &project,
                    &probe,
                    &script_path,
                    std::time::Duration::from_secs(1),
                )
            };
            let status = service.research_status(&project, &probe)?;
            let pid: u32 = fs::read_to_string(&marker)
                .map_err(|e| e.to_string())?
                .parse()
                .map_err(|e: std::num::ParseIntError| e.to_string())?;
            let stat = fs::read_to_string(format!("/proc/{pid}/stat"));
            let dead = stat.as_ref().map_or(true, |s| {
                s.rsplit_once(") ").and_then(|(_, v)| v.chars().next()) == Some('Z')
            });
            if failure.is_ok()
                || status["state"]
                    != if mode == "cancel" {
                        "cancelled"
                    } else {
                        "failed"
                    }
                || (mode != "cancel"
                    && status["last_attempt"]["failure_kind"]
                        != if exits { "worker_exit" } else { "timeout" })
                || !dead
                || start.elapsed() >= std::time::Duration::from_secs(5)
            {
                return Err("DESCENDANT_GROUP_CLEANUP_FAILED".into());
            }
        }
        // An escaped child must not hold publication or cancellation open.
        // The child is explicitly killed by this test; the supervisor does not
        // claim to contain a process that leaves the group.
        let marker = root.path().join("escaped-descendant");
        let script_path = root.path().join("worker-escaped");
        let script = format!(
            "#!/usr/bin/python3\nimport subprocess,sys\np=subprocess.Popen(['/usr/bin/python3','-c','import time;time.sleep(8)'],start_new_session=True)\nopen({:?},'w').write(str(p.pid))\nsys.stderr.write('leader-log-prefix\\n')\nsys.stderr.flush()\nsys.exit(0)\n",
            marker.to_string_lossy()
        );
        fs::write(&script_path, script).map_err(|e| e.to_string())?;
        fs::set_permissions(&script_path, fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
        let probe = service.research_submit_multi(&project, &revision.revision_id, &input)?;
        let started = std::time::Instant::now();
        let failure = service.research_run_multi_with_timeout(
            &project,
            &probe,
            &script_path,
            std::time::Duration::from_secs(2),
        );
        let pid: i32 = fs::read_to_string(&marker)
            .map_err(|e| e.to_string())?
            .parse()
            .map_err(|e: std::num::ParseIntError| e.to_string())?;
        let escaped = rustix::process::Pid::from_raw(pid).ok_or("ESCAPED_PID_INVALID")?;
        rustix::process::kill_process(escaped, rustix::process::Signal::KILL)
            .map_err(|e| e.to_string())?;
        let status = service.research_status(&project, &probe)?;
        let stderr = fs::read_to_string(
            service
                .root
                .join("research-attempts")
                .join(&probe)
                .join("1/worker.stderr"),
        )
        .map_err(|e| e.to_string())?;
        if !matches!(failure, Err(e) if e.contains("RESEARCH_STDERR_NOT_CLOSED"))
            || status["state"] != "failed"
            || status["last_attempt"]["failure_kind"] != "supervisor_or_import"
            || !stderr.contains("leader-log-prefix")
            || started.elapsed() >= std::time::Duration::from_secs(4)
        {
            return Err("ESCAPED_STDERR_BOUND_FAILED".into());
        }
        let noisy = root.path().join("worker-noisy");
        fs::write(&noisy, b"#!/usr/bin/python3\nimport sys\nsys.stderr.buffer.write(b'x'*(2*1024*1024))\nsys.stderr.buffer.flush()\nsys.exit(23)\n").map_err(|e| e.to_string())?;
        fs::set_permissions(&noisy, fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
        let probe = service.research_submit_multi(&project, &revision.revision_id, &input)?;
        let failure = service.research_run_multi_with_timeout(
            &project,
            &probe,
            &noisy,
            std::time::Duration::from_secs(5),
        );
        let status = service.research_status(&project, &probe)?;
        let stderr = service
            .root
            .join("research-attempts")
            .join(&probe)
            .join("1/worker.stderr");
        if failure.is_ok()
            || status["state"] != "failed"
            || status["last_attempt"]["failure_kind"] != "worker_exit"
            || fs::metadata(stderr).map_err(|e| e.to_string())?.len() != 1024 * 1024
        {
            return Err("NONBLOCKING_STDERR_FLOOD_FAILED".into());
        }
    }
    let job = service.research_submit_multi(&project, &revision.revision_id, &input)?;
    #[cfg(feature = "exact-jacobian")]
    let exact_check = {
        let report = service.research_exact_jacobian(&project, &job)?;
        if report["mesh_sha256"] != l.mesh_sha256
            || report["input_sha256"] != digest(&input)
            || report["result"]["cells"] != load.mesh.cells.len()
            || report["analysis_admitted"] != false
            || service
                .research_exact_jacobian(&gendesign_contracts::id(), &job)
                .is_ok()
        {
            return Err("STORED_EXACT_CHECK_INVALID".into());
        }
        Some(report)
    };
    #[cfg(not(feature = "exact-jacobian"))]
    let exact_check: Option<Value> = None;
    #[cfg(feature = "exact-jacobian")]
    let job_screen_checked = if env::var_os("GENDESIGN_TEST_SCREEN_JOB_MESH").is_some() {
        let report = service.handle(Request::ResearchScreenJobMesh {
            project_id: project.clone(),
            job_id: job.clone(),
            tolerance_m: 1e-9,
        })?;
        if report["screen_passed"] != true
            || report["analysis_admitted"] != false
            || report["job_state_observed"] != "queued"
            || report["job_id"] != job
            || report["revision_id"] != revision.revision_id
            || report["input_sha256"] != digest(&input)
            || report["mesh_sha256"] != l.mesh_sha256
        {
            return Err("JOB_MESH_SCREEN_INVALID".into());
        }
        let large = service.handle(Request::ResearchScreenJobMesh {
            project_id: project.clone(),
            job_id: job.clone(),
            tolerance_m: 1.0,
        })?;
        if large["screen_passed"] != false
            || service
                .handle(Request::ResearchScreenJobMesh {
                    project_id: gendesign_contracts::id(),
                    job_id: job.clone(),
                    tolerance_m: 1e-9,
                })
                .is_ok()
        {
            return Err("JOB_MESH_SCREEN_REFUSAL_INVALID".into());
        }
        true
    } else {
        false
    };
    #[cfg(not(feature = "exact-jacobian"))]
    let job_screen_checked = false;
    let result = service.research_run_multi(&project, &job, &worker)?;
    let bundle = destination.unwrap_or_else(|| root.path().join("bundle"));
    service.research_export_multi(&project, &job, &bundle)?;
    let verified = gendesign_artifacts::research_multicase_bundle::verify_bundle(&bundle)?;
    let balance = &result["receipt"]["cases"][0]["global_equilibrium"];
    let reopened = Service::open(&service.root)?;
    let status = reopened.research_status(&project, &job)?;
    if balance["qualification"] != "research_only_unqualified"
        || balance["relative_force_imbalance"]
            .as_f64()
            .is_none_or(|x| !x.is_finite() || !(0.0..=1e-6).contains(&x))
        || balance["relative_moment_imbalance"]
            .as_f64()
            .is_none_or(|x| !x.is_finite() || !(0.0..=1e-6).contains(&x))
        || canonical(&status["result"]["receipt"]["cases"][0]["global_equilibrium"])?
            != canonical(balance)?
        || canonical(&verified["result"]["receipt"]["cases"][0]["global_equilibrium"])?
            != canonical(balance)?
        || reopened
            .research_status(&gendesign_contracts::id(), &job)
            .is_ok()
    {
        return Err("GLOBAL_BALANCE_LIFECYCLE_INVALID".into());
    }

    #[cfg(feature = "exact-jacobian")]
    let attachment_check = if let Some(path) =
        env::var_os("GENDESIGN_TEST_SURFACE_ATTACHMENT_BUNDLE")
    {
        let path = PathBuf::from(path);
        let object = l.captured.source_object_id;
        let pair = service.handle(Request::ResearchSurfacePairs {
            project_id: project.clone(),
            revision_id: revision.revision_id.clone(),
            object_id: object,
            work_budget: 40_000_000,
        })?;
        let hash = pair["record_sha256"]
            .as_str()
            .ok_or("PAIR_RECORD_MISSING")?
            .to_owned();
        let selected = vec![hash.clone()];
        let export = gendesign_artifacts::research_remote_export::export_with_surface_records(
            &project,
            &job,
            None,
            &path,
            &selected,
            |req| {
                let decoded =
                    serde_json::from_slice(&canonical(&req)?).map_err(|e| e.to_string())?;
                service.handle(decoded)
            },
        )?;
        let attached = gendesign_artifacts::research_multicase_bundle::verify_bundle(&path)?;
        if attached["surface_pair_records"] != json!(selected)
            || export["surface_pair_record_count"] != 1
            || export["analysis_admitted"] != false
        {
            return Err("PAIR_ATTACHMENT_INVALID".into());
        }
        let blob = path.join("blobs").join(&hash);
        let original = fs::read(&blob).map_err(|e| e.to_string())?;
        fs::write(&blob, b"corrupt").map_err(|e| e.to_string())?;
        if gendesign_artifacts::research_multicase_bundle::verify_bundle(&path).is_ok() {
            return Err("PAIR_ATTACHMENT_CORRUPTION_ACCEPTED".into());
        }
        fs::write(&blob, &original).map_err(|e| e.to_string())?;
        let manifest_path = path.join("manifest.json");
        let original_manifest = fs::read(&manifest_path).map_err(|e| e.to_string())?;
        let mut stripped: Value =
            serde_json::from_slice(&original_manifest).map_err(|e| e.to_string())?;
        stripped
            .as_object_mut()
            .ok_or("MANIFEST_INVALID")?
            .remove("surface_pair_records");
        fs::write(&manifest_path, canonical(&stripped)?).map_err(|e| e.to_string())?;
        if gendesign_artifacts::research_multicase_bundle::verify_bundle(&path).is_ok() {
            return Err("PAIR_ATTACHMENT_STRIP_ACCEPTED".into());
        }
        fs::write(&manifest_path, &original_manifest).map_err(|e| e.to_string())?;
        gendesign_artifacts::research_multicase_bundle::verify_bundle(&path)?;
        let other: Revision = serde_json::from_value(service.handle(Request::Capture {
            capture: attachment_capture,
        })?)
        .map_err(|e| e.to_string())?;
        let wrong = service.handle(Request::ResearchSurfacePairs {
            project_id: project.clone(),
            revision_id: other.revision_id,
            object_id: object,
            work_budget: 40_000_000,
        })?;
        let wrong_hash = wrong["record_sha256"]
            .as_str()
            .ok_or("PAIR_RECORD_MISSING")?
            .to_owned();
        let wrong_path = root.path().join("wrong-surface-attachment");
        if gendesign_artifacts::research_remote_export::export_with_surface_records(
            &project,
            &job,
            None,
            &wrong_path,
            &[wrong_hash],
            |req| service.handle(req),
        )
        .is_ok()
            || wrong_path.exists()
        {
            return Err("PAIR_WRONG_REVISION_ACCEPTED".into());
        }
        Some(
            json!({"record_sha256":hash,"bundle":path,"corruption_and_stripping_refused":true,"wrong_revision_refused":true,"analysis_admitted":false}),
        )
    } else {
        None
    };
    #[cfg(not(feature = "exact-jacobian"))]
    let attachment_check: Option<Value> = None;
    let exported_store = gendesign_artifacts::Store::open(&bundle.join("blobs"))?;
    let exported_input: Value = serde_json::from_slice(&exported_store.read(&digest(&input))?)
        .map_err(|e| e.to_string())?;
    if canonical(&exported_input["boundary_evidence"])?
        != canonical(&input_value["boundary_evidence"])?
    {
        return Err("BOUNDARY_EVIDENCE_NOT_EXPORTED".into());
    }
    let replay = std::process::Command::new(&replay_verifier)
        .arg(&bundle)
        .output()
        .map_err(|e| e.to_string())?;
    if !replay.status.success() {
        return Err(format!(
            "REPLAY_FAILED: {}",
            String::from_utf8_lossy(&replay.stderr)
        ));
    }
    let replay: Value = serde_json::from_slice(&replay.stdout).map_err(|e| e.to_string())?;
    if replay["replayed_cases"] != json!(["service"])
        || replay["cases_without_requests"] != json!([])
    {
        return Err("REPLAY_SCOPE_INVALID".into());
    }
    let cli_run = std::process::Command::new(&cli)
        .arg("inspect-research-jacobian")
        .arg(&bundle)
        .output()
        .map_err(|e| e.to_string())?;
    if !cli_run.status.success() {
        return Err(format!(
            "CLI_CHECK_FAILED: {}",
            String::from_utf8_lossy(&cli_run.stderr)
        ));
    }
    let cli_report: Value = serde_json::from_slice(&cli_run.stdout).map_err(|e| e.to_string())?;
    if cli_report["mesh_sha256"] != l.mesh_sha256
        || cli_report["input_sha256"] != digest(&input)
        || cli_report["analysis_admitted"] != false
        || cli_report["result"]["inconclusive_cells"] != 0
        || cli_report["topology"]["combinatorial_checks_passed"] != true
    {
        return Err("CLI_CHECK_IDENTITY".into());
    }
    let field: gendesign_contracts::field::FieldManifest = serde_json::from_slice(
        &fs::read(bundle.join("worker/case-000/displacement.manifest.json"))
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if result["qualification"] != "research_only_unqualified"
        || verified["result"]["job_id"] != job
        || verified["revision"]["surface"]["digest"] != revision.surface.digest
        || field.case_id != "service"
        || field.record_count != load.mesh.nodes_m.len() as u64
    {
        return Err("RESULT_IDENTITY_MISMATCH".into());
    }
    // Restore the blob even when the inspection process reports an error.
    let input_path = exported_store.path(&digest(&input))?;
    let saved_input = fs::read(&input_path).map_err(|e| e.to_string())?;
    fs::write(&input_path, b"corrupt").map_err(|e| e.to_string())?;
    let corrupt_check = std::process::Command::new(&cli)
        .arg("inspect-research-jacobian")
        .arg(&bundle)
        .output();
    fs::write(&input_path, saved_input).map_err(|e| e.to_string())?;
    if corrupt_check.map_err(|e| e.to_string())?.status.success() {
        return Err("CORRUPT_BUNDLE_ACCEPTED".into());
    }
    gendesign_artifacts::research_multicase_bundle::verify_bundle(&bundle)?;
    println!(
        "{}",
        json!({"capture_request_sha256":digest(&capture_bytes),"worker_sha256":digest(&fs::read(worker).map_err(|e|e.to_string())?),
        "input_sha256":digest(&input),"mesh_sha256":l.mesh_sha256,"cuboid_mesh_generated":generated_cuboid_mesh,"rectilinear_faces_derived":derived_rectilinear_faces,"load_request_sha256":l.transfer_request_sha256,
        "support_request_sha256":s.support_request_sha256,"face_map_sha256":l.face_map_sha256,
        "load_forces":l.captured.transfer.forces,"constraints":s.constraints,"support_uncovered_fraction":s.coverage.uncovered_fraction,
        "result":result,"surface_attachment":attachment_check,"graded_mesh_checked":graded_mesh_checked,"resource_context":resource_context,"auto_material_status":auto_material_status,"auto_cuboid_wrong_ordered_face_refused":compact,"auto_cuboid_preparation_lifecycle_checked":compact,"prepared_input_added_policy_refused":compact,"prepared_input_wire_and_client_checked":compact,"prepared_input_builder_checked":compact,"prepared_input_builder_multicase_checked":compact,"compact_boundary_requests":compact,"compact_wrong_reference_refused":compact,"linux_descendant_exit_timeout_and_cancel_cleanup":cfg!(target_os = "linux"),"escaped_descendant_stderr_bounded":cfg!(target_os = "linux"),"nonblocking_stderr_flood_drained":cfg!(target_os = "linux"),"legacy_boundary_shape_accepted":legacy_supported,"legacy_boundary_size_refused":!legacy_supported,"source_triangle_limit_replay_refused":triangle_limit_replay_refused,"changed_triangle_evidence_refused":true,"node_limit_replay_refused":node_limit_replay_refused,"load_limit_replay_refused":load_limit_replay_refused,"load_face_limit_replay_refused":load_face_limit_replay_refused,"load_policy_status":l.transfer_policy_status,"load_uncovered_fraction":l.captured.transfer.uncovered_fraction,"cli_jacobian":cli_report,"corrupt_bundle_refused":true,"global_equilibrium_lifecycle_checked":true,"job_mesh_screen_checked":job_screen_checked,"required_mesh_policy_checked":required_mesh_policy,"prepared_mesh_policy_checked":required_mesh_policy && compact,"stored_exact_jacobian":exact_check,"portable_replay":replay,"export_verified":true,"boundary_evidence_retained":true,"mutated_request_refused":true,"rehashed_force_and_constraint_refused":true,"null_evidence_refused":true,"changed_force_and_wrong_face_map_refused":true,"displacement_record_count":field.record_count,
        "qualification":"research_only_unqualified"})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
