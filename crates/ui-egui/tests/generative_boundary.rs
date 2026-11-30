//! Render the captured-study boundary control with a simulated result.
#[path = "support/raster.rs"]
mod raster;
use egui::{ColorImage, TextureId};
use serde_json::{Value, json};
use solidcraft_engine::study::{Host, Task};
use solidcraft_ui_egui::scenario::Harness;
use std::{collections::HashMap, sync::Arc};
struct Stub;
impl Host for Stub {
    fn submit(&self, _: Task) -> Result<String, String> {
        Err("not used".into())
    }
    fn poll(&self, _: &str) -> Option<Result<Value, String>> {
        None
    }
}

/// A frame tall enough for the research tools below the Make a part panel.
fn paint_long(h: &mut Harness, textures: &mut HashMap<TextureId, ColorImage>, events: Vec<egui::Event>) -> egui::FullOutput {
    raster::paint_at(h, textures, events, egui::vec2(1100.0, 4400.0))
}

/// The Stage 1 and 2 research tools sit in a section that starts closed.
fn open_research(h: &Harness) {
    h.ctx.data_mut(|d| d.insert_temp(egui::Id::unique("gendesign_research_open"), true));
}

/// Exercise the study panel's scroll area rather than clicking an offscreen accessibility node.
fn reveal_research_widget(h: &mut Harness, label: &str) -> [f64; 2] {
    for _ in 0..20 {
        if let Some([x, y]) = h.widget(label)
            && (30.0..f64::from(h.ctx.viewport_rect().bottom() - 30.0)).contains(&y)
        {
            return [x, y];
        }
        h.call("ui.scroll", json!({"x":1000.0,"y":h.ctx.viewport_rect().center().y,"delta":-160.0,"unit":"point"}));
        h.frames(16);
    }
    panic!("research widget must be reachable by scrolling: {label}");
}

#[test]
fn research_field_can_be_scrolled_into_a_short_window() {
    let mut h = Harness::new();
    h.app.home.open = false;
    open_research(&h);
    h.app.session.study.host = Some(Arc::new(Stub));
    h.call("ui.resize", json!({"width":1100,"height":720}));
    let project = gendesign_contracts::id();
    let study = gendesign_contracts::id();
    h.app
        .run(
            "study.create",
            json!({"study":{
                "schema_version":1,"project_id":project,"study_id":study,"title":"Scroll example",
                "regions":[],"load_cases":[],"process_profile":{"schema_version":1,"provisional":true},
                "material_card":null,"objective":{"kind":"minimum_compliance","material_fraction":0.5},
                "service_temperature_k":293.15,"load_duration_s":1.0,"build_rotation":[[1,0,0],[0,1,0],[0,0,1]]
            }}),
        )
        .unwrap();
    h.app.session.study.last = json!({"qualification":"research_only_unqualified",
        "project_id":project,"study_id":study,"quantity":"stress","record_index":0,
        "values":[1,2,3,4,5,6],"units":"Pa","host_revision_status":"historical_or_changed",
        "component_convention":"part-frame tensor stress","mesh_entity":{"coordinates_m":[0,0,0]}});
    h.ctx.enable_accesskit();
    h.frames(4);
    let wheel = |h: &mut Harness| {
        h.frame_with(vec![
            egui::Event::PointerMoved(egui::pos2(1000.0, 550.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -240.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
            },
        ]);
        h.frames(8);
    };
    for _ in 0..12 {
        if h.widget("Inspect research result").is_some_and(|[_, y]| (170.0..650.0).contains(&y)) {
            break;
        }
        wheel(&mut h);
    }
    let [x, y] = h.widget("Inspect research result").expect("result section reachable by scrolling");
    assert!((170.0..650.0).contains(&y));
    h.call("ui.click", json!({"x":x,"y":y}));
    for _ in 0..16 {
        if h.widget("stress #0: [1,2,3,4,5,6] Pa").is_some_and(|[_, y]| (170.0..680.0).contains(&y)) {
            return;
        }
        wheel(&mut h);
    }
    panic!("field values must be reachable inside the short window");
}
#[test]
fn boundary_controls_render_with_unqualified_result() {
    let mut h = Harness::new();
    h.app.home.open = false;
    open_research(&h);
    h.call("ui.resize", json!({"width":1100,"height":2400}));
    h.app.session.study.host = Some(Arc::new(Stub));
    let project = gendesign_contracts::id();
    let study = gendesign_contracts::id();
    let revision = gendesign_contracts::id();
    h.app.run("study.create",json!({"study":{"schema_version":1,"project_id":project,"study_id":study,"title":"Cube example","regions":[{"name":"load","body":"Body1","face":"F1","role":"load"}],"load_cases":[{"name":"load","region":"load","force_n":[0,-10,0],"fixed_dofs":[false,false,false]}],"process_profile":{"schema_version":1,"provisional":true},"material_card":null,"objective":{"kind":"minimum_compliance","material_fraction":0.5},"service_temperature_k":293.15,"load_duration_s":1.0,"build_rotation":[[1,0,0],[0,1,0],[0,0,1]]}})).unwrap();
    h.app.session.study.derived_boundary = Some(
        json!({"project_id":project,"revision_id":revision,"case_name":"load","analysis_admitted":false,"qualification":"research_only_unqualified","boundary":{"analysis_ready":false,"mesh_faces":[[0,1,5,4]]}}),
    );
    h.app.session.study.derived_boundary_study_id = Some(study.clone());
    h.app.session.study.generated_mesh = Some(
        json!({"project_id":project,"revision_id":revision,"path":"/tmp/generated-cube.json","analysis_admitted":false,"qualification":"research_only_unqualified","status":"mesh_file_created"}),
    );
    h.app.session.study.generated_mesh_study_id = Some(study.clone());
    h.app.session.study.prepared_input = Some(
        json!({"project_id":project,"revision_id":revision,"path":"/tmp/research-input.json","material_comparison":{"status":"tensor_values_differ"}}),
    );
    h.app.session.study.prepared_input_study_id = Some(study.clone());
    let job = gendesign_contracts::id();
    h.app.session.study.research_job = Some(job.clone());
    h.app.session.study.research_status = Some(
        json!({"job_id":job,"state":"completed","result":{"receipt":{"cases":[{"case_id":"service","global_equilibrium":{"relative_force_imbalance":1e-9,"relative_moment_imbalance":2e-9,"limit":1e-6}}]}},"last_attempt":{"cpu_limit_request_status":"requested","requested_cpu_limit_seconds":30,"file_limit_request_status":"requested","requested_file_limit_bytes":33554432,"launcher_configured":true,"limit_observation":{"status":"requested_limits_observed_at_sample"}}}),
    );
    h.app.session.study.surface_pairs =
        Some(json!({"revision_id":revision,"analysis_admitted":false,"diagnostic":{"intersecting_pairs":0,"analysis_ready":false}}));
    h.app.session.study.surface_pairs_study_id = Some(study.clone());
    h.app.session.study.surface_pair_history = Some(
        json!({"revision_id":revision,"analysis_admitted":false,"records":[{"record_sha256":"a".repeat(64),"record":{"result":{"object_id":2,"diagnostic":{"intersecting_pairs":0}}}}]}),
    );
    h.app.session.study.surface_pair_history_study_id = Some(study.clone());
    h.ctx = egui::Context::default();
    solidcraft_ui_egui::fonts::setup_fonts(&h.ctx);
    solidcraft_theme::apply(&h.ctx);
    open_research(&h);
    h.ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("boundary_mesh_path", &study)), "/tmp/cube-mesh.json".to_string()));
    h.ctx.enable_accesskit();
    let mut textures: HashMap<TextureId, ColorImage> = HashMap::new();
    for _ in 0..8 {
        let output = paint_long(&mut h, &mut textures, vec![]);
        h.output = output.platform_output;
    }
    let [sx, sy] = h.widget("Check captured surface pairs").unwrap();
    let pos = egui::pos2(sx as f32, sy as f32);
    let output = paint_long(
        &mut h,
        &mut textures,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
        ],
    );
    h.output = output.platform_output;
    let output = paint_long(
        &mut h,
        &mut textures,
        vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }],
    );
    h.output = output.platform_output;
    for _ in 0..4 {
        let output = paint_long(&mut h, &mut textures, vec![]);
        h.output = output.platform_output;
    }
    assert!(h.widget("Run surface pair check").is_some());
    assert!(h.widget("Intersecting pairs: 0").is_some());
    assert!(h.widget("Load saved surface checks").is_some());
    assert!(h.widget("Saved checks: 1").is_some());
    assert!(h.widget("A zero count does not qualify CAD fidelity, clearance, or analysis readiness.").is_some());
    let output = paint_long(&mut h, &mut textures, vec![]);
    raster::raster_tall(&mut h, &textures, output).save("/tmp/gendesign-surface-pairs-panel.png").unwrap();
    let [sx, sy] = h.widget("Check captured surface pairs").unwrap();
    let pos = egui::pos2(sx as f32, sy as f32);
    let output = paint_long(
        &mut h,
        &mut textures,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
        ],
    );
    h.output = output.platform_output;
    let output = paint_long(
        &mut h,
        &mut textures,
        vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }],
    );
    h.output = output.platform_output;
    for _ in 0..4 {
        let output = paint_long(&mut h, &mut textures, vec![]);
        h.output = output.platform_output;
    }
    let [x, y] = h.widget("Prepare research boundary").unwrap();
    let pos = egui::pos2(x as f32, y as f32);
    let output = paint_long(
        &mut h,
        &mut textures,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
        ],
    );
    h.output = output.platform_output;
    let output = paint_long(
        &mut h,
        &mut textures,
        vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }],
    );
    h.output = output.platform_output;
    for _ in 0..4 {
        let output = paint_long(&mut h, &mut textures, vec![]);
        h.output = output.platform_output;
    }
    // The screenshot records the simulated result; it is not a desktop/socket exercise.
    let output = paint_long(&mut h, &mut textures, vec![]);
    raster::raster_tall(&mut h, &textures, output).save("/tmp/gendesign-boundary-panel.png").unwrap();
    assert!(h.widget("Find boundary faces").is_some());
    assert!(h.widget("Find captured objects").is_some());
    assert!(h.widget("Create mesh file").is_some());
    assert!(h.widget("Use mesh for boundary").is_some());
    let [x, y] = h.widget("Research analysis jobs").unwrap();
    let pos = egui::pos2(x as f32, y as f32);
    let output = paint_long(
        &mut h,
        &mut textures,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: egui::Modifiers::NONE },
        ],
    );
    h.output = output.platform_output;
    let output = paint_long(
        &mut h,
        &mut textures,
        vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE }],
    );
    h.output = output.platform_output;
    for _ in 0..4 {
        let output = paint_long(&mut h, &mut textures, vec![]);
        h.output = output.platform_output;
    }
    assert!(h.widget("Prepare research input").is_some());
    assert!(h.widget("Prepare cuboid input").is_some());
    assert!(h.widget("Require mesh checks for prepared input").is_some());
    assert!(h.widget("No mesh checks required in this prepared input.").is_some());
    assert!(h.widget("Research material values differ from the captured material card.").is_some());
    assert!(h.widget("Service-reported research balance. Export and verify to recheck; this does not qualify the analysis.").is_some());
    assert!(h.widget("service · Relative force imbalance: 1.000e-9 · Relative moment imbalance: 2.000e-9 · Limit: 1.000e-6").is_some());
    assert!(h.widget("Requested worker CPU time: 30 s").is_some());
    assert!(h.widget("Requested per-file size limit: 33554432 bytes").is_some());
    assert!(h.widget("Requested limits matched one process sample; ongoing and aggregate enforcement are not verified.").is_some());
    h.app.session.study.research_status.as_mut().unwrap()["result"] = Value::Null;
    for _ in 0..4 {
        let output = paint_long(&mut h, &mut textures, vec![]);
        h.output = output.platform_output;
    }
    assert!(h.widget("Balance report unavailable for this result.").is_some());
}

#[test]
fn summary_distinguishes_sealed_snapshots_from_legacy_path_observations() {
    let mut h = Harness::new();
    h.app.home.open = false;
    open_research(&h);
    h.app.session.study.host = Some(Arc::new(Stub));
    h.call("ui.resize", json!({"width":1100,"height":2400}));
    let project = gendesign_contracts::id();
    let study = gendesign_contracts::id();
    h.app
        .run(
            "study.create",
            json!({"study":{
                "schema_version":1,"project_id":project,"study_id":study,"title":"Snapshot example",
                "regions":[],"load_cases":[],"process_profile":{"schema_version":1,"provisional":true},
                "material_card":null,"objective":{"kind":"minimum_compliance","material_fraction":0.5},
                "service_temperature_k":293.15,"load_duration_s":1.0,"build_rotation":[[1,0,0],[0,1,0],[0,0,1]]
            }}),
        )
        .unwrap();
    h.app.session.study.last = json!({"qualification":"research_only_unqualified",
        "project_id":project,"study_id":study,"case_id":"load","summary":{"free_relative_residual":0.0,"strain_energy_j":1.0},
        "worker_observation_status":"sealed_elf_snapshot","worker_path_observation":{
            "status":"sealed_elf_snapshot","sha256":"a".repeat(64),"bytes":64,"authenticated":false,
            "execution_binding":"linux_sealed_memfd","launcher":{"sha256":"b".repeat(64),"bytes":64}}});
    h.ctx.enable_accesskit();
    h.frames(4);
    let [x, y] = reveal_research_widget(&mut h, "Inspect research result");
    h.call("ui.click", json!({"x":x,"y":y}));
    h.frames(4);
    reveal_research_widget(&mut h, &format!("Sealed worker snapshot SHA-256: {}", ["aaaaaaaa"; 8].join(" ")));
    assert!(h.widget(&format!("Sealed worker snapshot SHA-256: {}", ["aaaaaaaa"; 8].join(" "))).is_some());
    assert!(h.widget(&format!("Sealed launcher snapshot SHA-256: {}", ["bbbbbbbb"; 8].join(" "))).is_some());
    assert!(
        h.widget(
            "These hashes identify immutable executable snapshots used for launch. The record is unauthenticated and excludes dynamic libraries."
        )
        .is_some()
    );
    assert!(h.widget("No worker file observation recorded.").is_none());
    h.app.session.study.last["worker_observation_status"] = json!("observed_prelaunch_path");
    h.frames(4);
    assert!(h.widget(&format!("Observed worker file SHA-256: {}", "a".repeat(64))).is_some());
    assert!(h.widget(&format!("Sealed worker snapshot SHA-256: {}", ["aaaaaaaa"; 8].join(" "))).is_none());
}

#[test]
fn versioned_numerical_controls_and_exact_field_are_visible() {
    let mut h = Harness::new();
    h.app.home.open = false;
    open_research(&h);
    h.app.session.study.host = Some(Arc::new(Stub));
    let capture: gendesign_contracts::Capture =
        serde_json::from_str(include_str!("../../../gendesign/crates/service/testdata/analysis-capture.json")).unwrap();
    h.app.run("study.create", json!({"study":capture.study})).unwrap();
    let fixture: Value = serde_json::from_str(include_str!("../../../gendesign/crates/contracts/testdata/analysis-execution.json")).unwrap();
    let run = &fixture["run"];
    h.app.session.doc_mut().gendesign_analysis = Some(gendesign_contracts::analysis_selection::AnalysisSelection {
        schema_version: 1,
        project_id: run["project_id"].as_str().unwrap().into(),
        study_id: run["study_id"].as_str().unwrap().into(),
        run_id: run["run_id"].as_str().unwrap().into(),
        request_sha256: run["request_sha256"].as_str().unwrap().into(),
    });
    h.app.session.study.analysis.status = Some(json!({"run":run}));
    h.app.session.study.analysis.inspection = Some(
        json!({"field":{"quantity":"stress","case_name":"bending","values":[1.,2.,3.,4.,5.,6.],"units":"Pa","component_convention":"xx, yy, zz, xy, yz, zx; tensor shear in part frame"}}),
    );
    h.call("ui.resize", json!({"width":1100,"height":3200}));
    h.ctx.enable_accesskit();
    h.frames(4);
    let [x, y] = h.widget("Numerical verification").expect("numerical section");
    h.call("ui.click", json!({"x":x,"y":y}));
    h.frames(6);
    assert!(h.widget("Register Numerical Analysis").is_some());
    assert!(h.widget("Numerical Analysis Status").is_some());
    assert!(h.widget("Frozen numerical evidence verified").is_some());
    assert!(h.widget("xx, yy, zz, xy, yz, zx; tensor shear in part frame").is_some());
}

/// Stage 3 M4: the Make a part panel shows the setup, a running generation with its progress
/// graph and Cancel, and a finished outcome in plain words (mass, strength verdict, weakest
/// spot, bending, print warnings). `GENDESIGN_PANEL_PNG` saves the picture.
#[test]
fn make_a_part_panel_shows_setup_progress_and_outcome() {
    let mut h = Harness::new();
    h.app.home.open = false;
    h.app.session.study.host = Some(Arc::new(Stub));
    h.call("ui.resize", json!({"width":1100,"height":2400}));
    h.app.run("solid.box", json!({"length": 60, "width": 40, "height": 6, "body_name": "Plate"})).unwrap();
    h.app.run("solid.box", json!({"length": 60, "width": 40, "height": 80, "body_name": "Envelope"})).unwrap();
    let project = gendesign_contracts::id();
    let study = gendesign_contracts::id();
    let revision = gendesign_contracts::id();
    let job = gendesign_contracts::id();
    let setup = json!({"schema_version":1,"bodies":[{"body":"Plate","role":"preserve"},{"body":"Envelope","role":"design_space"}],
        "faces":[{"name":"Plate flat 1","body":"Plate","face":"F1","selector":{"plane":{"point":[0,0,0],"normal":[0,0,-1]}}},
                 {"name":"Plate flat 2","body":"Plate","face":"F2","selector":{"plane":{"point":[0,0,6],"normal":[0,0,1]}}}],
        "supports":[{"region":"Plate flat 1","dofs":"xyz"}],
        "load_cases":[{"name":"belt","weight":1.0,"loads":[{"region":"Plate flat 2","force_n":[40,0,0],"at_mm":[0,17.5,61]}]}],
        "interfaces":[],"orientation":{"up":"+Z","rotate_z_deg":0},"material":{"preset":"pla-nominal-v1"},
        "target_sf":4.0,"auto_strengthen":true,"voxel_mm":1.0,"volume_fraction":0.15});
    h.app
        .run(
            "study.create",
            json!({"study":{
                "schema_version":1,"project_id":project,"study_id":study,"title":"Motor mount",
                "regions":[],"load_cases":[],"process_profile":{"schema_version":1,"provisional":true},
                "material_card":null,"objective":{"kind":"minimum_compliance","material_fraction":0.5},
                "service_temperature_k":293.15,"load_duration_s":1.0,"build_rotation":[[1,0,0],[0,1,0],[0,0,1]],
                "generation": setup
            }}),
        )
        .unwrap();
    let done = gendesign_contracts::id();
    let artifact = json!({"digest":"a".repeat(64),"role":"print_mesh","media_type":"model/3mf","bytes":10});
    let candidate: gendesign_contracts::Candidate = serde_json::from_value(json!({"schema_version":1,"candidate_id":gendesign_contracts::id(),"job_id":done,
        "revision_id":revision,"attempt_generation":1,"geometry":artifact,"profile_digest":"b".repeat(64),
        "build_rotation":[[1,0,0],[0,1,0],[0,0,1]],
        "evidence":{"numerical":"nominal_f0_f1","manufacturing":"not_run","calibration":"provisional","physical":"not_run","description":"Stage 3"},
        "generation":{"backend":"gendesign-topopt-v1","request_sha256":"c".repeat(64),"stl":artifact,"report":artifact,
            "strength_verdict":"pass","sf_achieved":14.3,"target_sf":4.0,"mass_g":44.6,"max_displacement_mm":[0.0756,0.0132],
            "volume_fraction":0.15,"iterations":500,"qualification":"F0/F1-nominal","summary":"",
            "governing":{"case":"belt","supports":"bolt_clamp","mode":"in_plane_principal","sf":14.3,"part_mm":[-9.75,16.25,27.25]},
            "strength_message":"pass: SF 14.30 >= target 4",
            "warnings":["PRINT_OVERHANGS: 2461 mm2 steeper than 45 deg from vertical","PRINT_THIN_WALLS: 9.2 mm3 in 24 regions","OPTIMIZER_STOPPED_AT_MAX_ITERATIONS"],
            "case_names":["belt","torque"],"print_time_h":1.1}}))
    .unwrap();
    let rev: gendesign_contracts::Revision = {
        let capture: gendesign_contracts::Capture =
            serde_json::from_str(include_str!("../../../gendesign/crates/service/testdata/analysis-capture.json")).unwrap();
        serde_json::from_value(json!({"schema_version":1,"revision_id":revision,"study":capture.study,"host_commit":"x",
            "source":artifact,"surface":artifact,"face_map":artifact,"geometry_fingerprint":"d".repeat(64),
            "source_units":"millimeter","source_to_analysis_scale":0.001,"analysis_units":"meter"}))
        .unwrap_or_else(|_| panic!("revision fixture"))
    };
    h.app.session.study.outcomes.insert(done.clone(), (candidate, rev));
    h.app.session.study.generation_jobs = vec![json!({"job_id":done,"state":"completed","generation":true})];
    h.app.session.study.generation_job = Some(job.clone());
    h.app.session.study.job = Some(job.clone());
    h.app.session.study.job_status = Some(json!({"job_id":job,"state":"running"}));
    let history: Vec<Value> = (0..120).map(|i| json!([0, i, 1.0 / (1.0 + i as f64 * 0.05)])).collect();
    h.app.session.study.generation_progress = Some(json!({"job":{"job_id":job,"state":"running"},
        "progress":{"attempt":0,"iteration":119,"max_iterations":500,"volume_fraction":0.15},
        "objective_history":history,"previews":["preview-0019.3mf","preview-0039.3mf"],"checkpoint":{"iteration":119},"work_dir":"/state/generations/x/work"}));
    h.ctx.enable_accesskit();
    // The harness's own frames already uploaded the font atlas. An unused extra family forces
    // one rebuild, so the raster gets the whole atlas before any partial glyph uploads.
    let mut fonts = h.ctx.fonts(|f| f.definitions().clone());
    fonts.families.insert(egui::FontFamily::Name("raster-reset".into()), vec![]);
    h.ctx.set_fonts(fonts);
    let mut textures: HashMap<TextureId, ColorImage> = HashMap::new();
    let mut output = raster::paint_tall(&mut h, &mut textures, vec![]);
    // Enough frames for a row wider than the panel to have pushed a resizable panel wider.
    for _ in 0..30 {
        h.output = output.platform_output.clone();
        output = raster::paint_tall(&mut h, &mut textures, vec![]);
    }
    h.output = output.platform_output.clone();
    // The panel stays a side panel: its heading sits in the right part of the window.
    let heading = h.widget("Make a part").expect("panel heading");
    assert!(heading[0] > 600.0, "the Make a part panel grew across the window: heading at {heading:?}");
    let no_role = h
        .output
        .accesskit_update
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .find_map(|(_, node)| (node.label() == Some("No role") && node.role() == egui::accesskit::Role::Button).then(|| node.bounds()).flatten())
        .expect("No role action remains visible");
    assert!(
        no_role.y1 - no_role.y0 <= f64::from(solidcraft_theme::Tokens::get().control_height) + 1.0,
        "role action must keep its label on one line: {no_role:?}"
    );
    let viewport = h.app.viewport.rect.expect("model viewport beside the study panel");
    assert!(viewport.right() < heading[0] as f32, "the model viewport overlaps the study inspector: {viewport:?}, heading at {heading:?}");
    for label in [
        "Make a part",
        "Plate: Keep",
        "Envelope: Design space",
        "Plate flat 1 (flat, Plate): support XYZ",
        "belt (weight 1):",
        "Shaping step 120 / 500 (try 1, material amount 0.150)",
        "Outcome 1: 44.6 g",
        "Strong enough: SF 14.3 (target 4)",
        "Weakest spot: in load case belt, held by bolt_clamp at (-9.75, 16.25, 27.25) mm",
        "Most it bends (optimizer's estimate): 0.076 mm (belt)",
        "Overhangs: some areas need print supports (hover for where).",
        "Use this outcome",
        "Adds this part as a new body. The keep and keep-out bodies can hide it; hide them in the body list to see the part.",
    ] {
        assert!(h.widget(label).is_some(), "missing {label}");
    }
    if let Ok(path) = std::env::var("GENDESIGN_PANEL_PNG") {
        raster::raster_tall(&mut h, &textures, output).save(path).unwrap();
    }
}

#[test]
fn generation_solver_choice_is_saved_and_undoable() {
    let mut h = Harness::new();
    h.app.home.open = false;
    h.app.session.study.host = Some(Arc::new(Stub));
    h.call("ui.resize", json!({"width":1100,"height":1800}));
    h.app
        .run(
            "study.create",
            json!({"study":{
                "schema_version":1,"project_id":gendesign_contracts::id(),"study_id":gendesign_contracts::id(),
                "title":"Solver selection","regions":[],"load_cases":[],
                "process_profile":{"schema_version":1,"provisional":true},"material_card":null,
                "objective":{"kind":"minimum_compliance","material_fraction":0.5},
                "service_temperature_k":293.15,"load_duration_s":1.0,
                "build_rotation":[[1,0,0],[0,1,0],[0,0,1]]
            }}),
        )
        .unwrap();
    h.ctx.enable_accesskit();
    h.frames(4);
    let [x, y] = h.widget("CPU (automatic)").expect("default CPU choice");
    h.call("ui.click", json!({"x":x,"y":y}));
    h.frames(4);
    let [x, y] = h.widget("NVIDIA GPU (CUDA)").expect("CUDA choice");
    h.call("ui.click", json!({"x":x,"y":y}));
    h.frames(4);
    let setting =
        |h: &Harness| h.app.session.doc.gendesign_study.as_ref().and_then(|s| s.generation.as_ref()).and_then(|g| g.settings.get("solver")).cloned();
    assert_eq!(setting(&h), Some(json!("cuda")));
    let saved = serde_json::to_value(&h.app.session.doc.gendesign_study).unwrap();
    let reopened: Option<gendesign_contracts::Study> = serde_json::from_value(saved).unwrap();
    assert_eq!(reopened.unwrap().generation.unwrap().settings["solver"], "cuda");
    h.app.run("edit.undo", json!({})).unwrap();
    h.frames(4);
    assert_eq!(setting(&h), None);
    assert!(h.widget("CPU (automatic)").is_some());
}
