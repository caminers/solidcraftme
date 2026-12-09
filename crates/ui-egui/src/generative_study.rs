//! Study authoring and asynchronous service controls using native engine commands.
use crate::{
    SolveApp,
    ui_kit::{BackingTooltipExt, Container, Edge, Surface},
};
use gendesign_contracts::{Objective, Study, VERSION};
use serde_json::json;
use solidcraft_ui_text::tr;

mod make_part;

// Give long digests regular word boundaries in the narrow study inspector.
fn display_digest(value: &str) -> String {
    let mut text = String::new();
    for (index, ch) in value.chars().enumerate() {
        if index > 0 && index % 8 == 0 {
            text.push(' ');
        }
        text.push(ch);
    }
    text
}

pub fn tick(app: &mut SolveApp, ctx: &egui::Context) {
    crate::generative_analysis::tick(app, ctx);
    make_part::tick(app, ctx);
    let tickets: Vec<_> = app.session.study.pending.keys().cloned().collect();
    for ticket in tickets {
        match app.run("study.poll", json!({"ticket":ticket})) {
            Ok(v) if v["pending"] == false => {
                app.set_status(tr!("ui.gendesign.updated"), false);
            }
            Err(e) => {
                app.set_status(e, true);
            }
            _ => {}
        }
    }
    if let Some(job) = app.session.study.job.clone() {
        let state = app.session.study.job_status.as_ref().and_then(|v| v["state"].as_str());
        if !matches!(state, Some("completed" | "cancelled" | "failed" | "interrupted")) {
            let now = ctx.input(|i| i.time);
            let key = egui::Id::unique(("study_auto_status", job));
            let last = ctx.data_mut(|d| d.get_temp::<f64>(key)).unwrap_or(-1.0);
            if now - last > 0.5 && app.session.study.pending.is_empty() {
                run(app, "study.status", json!({}));
                ctx.data_mut(|d| d.insert_temp(key, now));
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
    if !app.session.study.pending.is_empty() {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
}
fn run(app: &mut SolveApp, command: &str, params: serde_json::Value) {
    if let Err(e) = app.run(command, params) {
        app.set_status(e, true);
    }
}
pub fn panel(app: &mut SolveApp, ui: &mut egui::Ui) {
    if app.session.study.host.is_none() {
        return;
    }
    let tokens = solidcraft_theme::Tokens::get();
    let host = Container::new(ui.ctx(), Surface::Panel);
    let panel = host.edge("generative_study", Edge::Right).default_size(310.0).resizable(true);
    let frame = crate::ui_kit::Panel::feature_frame(ui.ctx(), app.ui.layout, crate::frame::Side::Right).inner_margin(tokens.space_10);
    host.show_edge(ui, panel, frame, |ui| {
            egui::ScrollArea::vertical().id_salt("generative_study_scroll").show(ui, |ui| {
            if let Some(study) = app.session.doc.gendesign_study.clone() {
                make_part::panel(app, ui, &study);
                ui.separator();
                // Stage 1 and 2 research tools; making a part does not need them.
                // Closed at first; a test or a scenario may open it with this flag.
                let research_open = ui.ctx().data_mut(|d| d.get_temp::<bool>(egui::Id::unique("gendesign_research_open"))).unwrap_or(false);
                crate::ui_kit::section(ui, "ui.gendesign.research_tools", tr!("ui.gendesign.research_tools"), research_open, |ui| {
                ui.label(tr!("ui.gendesign.stage1"));
                ui.label(&study.title);
                crate::generative_analysis::panel(app,ui,&study.study_id);
                ui.label(format!("{}: {}", tr!("ui.gendesign.interfaces"), study.regions.len()));
                if crate::ui_kit::button(ui, tr!("ui.gendesign.support"), crate::ui_kit::Button::Normal).clicked() {
                    run(app, "study.bind_selection", json!({"role":"support"}));
                }
                if crate::ui_kit::button(ui, tr!("ui.gendesign.preserve"), crate::ui_kit::Button::Normal).clicked() {
                    run(app, "study.bind_selection", json!({"role":"preserve"}));
                }
                if crate::ui_kit::button(ui, tr!("ui.gendesign.obstacle"), crate::ui_kit::Button::Normal).clicked() {
                    run(app, "study.bind_selection", json!({"role":"obstacle"}));
                }
                ui.label(tr!("ui.gendesign.force"));
                let mut force = ui.ctx().data_mut(|d| d.get_temp::<[f64; 3]>(egui::Id::unique("study_force"))).unwrap_or([0.; 3]);
                ui.horizontal(|ui| {
                    for value in &mut force {
                        crate::ui_kit::number_field(ui, value, -f64::MAX..=f64::MAX, 1.0, " N");
                    }
                });
                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("study_force"), force));
                if crate::ui_kit::button(ui, tr!("ui.gendesign.load"), crate::ui_kit::Button::Normal).clicked() {
                    run(app, "study.bind_selection", json!({"role":"load","force_n":force}));
                }
                crate::ui_kit::section(ui, "ui.gendesign.definition", tr!("ui.gendesign.definition"), false, |ui| {
                    let key = egui::Id::unique(("study_definition", &study.study_id));
                    let mut draft =
                        ui.ctx().data_mut(|d| d.get_temp::<String>(key)).unwrap_or_else(|| serde_json::to_string_pretty(&study).unwrap_or_default());
                    crate::ui_kit::text_area(ui, tr!("ui.gendesign.definition"), key, &mut draft, 8, 256 * 1024);
                    if draft.len() > 256 * 1024 {
                        let mut end = 256 * 1024;
                        while !draft.is_char_boundary(end) {
                            end -= 1;
                        }
                        draft.truncate(end);
                    }
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.apply"), crate::ui_kit::Button::Normal).clicked() {
                        match serde_json::from_str::<serde_json::Value>(&draft) {
                            Ok(v) => run(app, "study.edit", json!({"study":v})),
                            Err(e) => app.set_status(e.to_string(), true),
                        }
                    }
                    ui.ctx().data_mut(|d| d.insert_temp(key, draft));
                });
                ui.separator();
                if crate::ui_kit::button(ui, tr!("ui.gendesign.capture"), crate::ui_kit::Button::Normal).clicked() {
                    run(app, "study.capture", json!({}));
                }
                crate::ui_kit::section(ui, "ui.gendesign.experimental_capture", tr!("ui.gendesign.experimental_capture"), false, |ui| {
                    ui.label(tr!("ui.gendesign.tolerance_help"));
                    let key = egui::Id::unique(("study_tessellation_tolerance", &study.study_id));
                    let mut value = ui.ctx().data_mut(|d| d.get_temp::<String>(key)).unwrap_or_default();
                    crate::ui_kit::text_field(ui, &mut value, tr!("ui.gendesign.tolerance_placeholder"));
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.capture_tolerance"), crate::ui_kit::Button::Enabled(!value.trim().is_empty())).clicked() {
                        match value.trim().parse::<f64>() {
                            Ok(tolerance) if tolerance.is_finite() && (0.00025..=1.0).contains(&tolerance) =>
                                run(app, "study.capture", json!({"tessellation_tolerance_mm":tolerance})),
                            _ => app.set_status(tr!("ui.gendesign.tolerance_invalid"), true),
                        }
                    }
                    ui.ctx().data_mut(|d| d.insert_temp(key, value));
                });
                crate::ui_kit::section(ui, "ui.gendesign.analysis_preflight", tr!("ui.gendesign.analysis_preflight"), false, |ui| {
                    ui.label(tr!("ui.gendesign.frame_help"));
                    let key = egui::Id::unique(("study_material_frame", &study.study_id));
                    let mut frame = ui.ctx().data_mut(|d| d.get_temp::<String>(key)).unwrap_or_default();
                    crate::ui_kit::text_field(ui, &mut frame, "[[1,0,0],[0,1,0],[0,0,1]]");
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.check_readiness"), crate::ui_kit::Button::Enabled(!frame.trim().is_empty())).clicked() {
                        match serde_json::from_str::<[[f64; 3]; 3]>(&frame) {
                            Ok(matrix) => run(app, "study.analysis_preflight", json!({"material_to_part":matrix})),
                            Err(e) => app.set_status(e.to_string(), true),
                        }
                    }
                    ui.ctx().data_mut(|d| d.insert_temp(key, frame));
                    if let Some(last) = &app.session.study.readiness
                        && app.session.study.readiness_study_id.as_deref() == Some(&study.study_id) {
                        if app.session.study.pending.values().any(|pending| pending.operation == "analysis_preflight") {
                            ui.label(tr!("ui.gendesign.preflight_previous"));
                        }
                        if app.session.study.revision.as_ref().is_none_or(|revision| last["revision_id"] != revision.revision_id)
                            || crate::generative_study::historical(app) {
                            ui.colored_label(tokens.warning, tr!("ui.gendesign.historical"));
                        }
                        ui.colored_label(tokens.warning, tr!("ui.gendesign.preflight_unavailable"));
                        if let Some(reasons) = last["material"]["assessment"]["reasons"].as_array() {
                            if reasons.iter().any(|reason| reason == "isotropic_symmetry_assumed") {
                                ui.label(tr!("ui.gendesign.isotropic_assumption"));
                            }
                            if reasons.iter().any(|reason| reason == "shear_modulus_derived_from_young_and_poisson") {
                                ui.label(tr!("ui.gendesign.derived_shear"));
                            }
                        }
                        ui.label(tr!("ui.gendesign.preflight_details"));
                    }
                });
                crate::ui_kit::section(ui, "ui.gendesign.boundary_title", tr!("ui.gendesign.boundary_title"), false, |ui| {
                    ui.label(tr!("ui.gendesign.boundary_scope"));
                    let path_key=egui::Id::unique(("boundary_mesh_path",&study.study_id));
                    let case_key=egui::Id::unique(("boundary_case",&study.study_id));
                    let output_key=egui::Id::unique(("cuboid_output_path",&study.study_id));
                    let object_key=egui::Id::unique(("cuboid_object_id",&study.study_id));
                    let divisions_key=egui::Id::unique(("cuboid_divisions",&study.study_id));
                    let fractions_key=egui::Id::unique(("cuboid_fractions",&study.study_id));
                    let voxel_spacing_key=egui::Id::unique(("voxel_spacing_m",&study.study_id));
                    let voxel_ack_key=egui::Id::unique(("voxel_ack",&study.study_id));
                    let mut path=ui.ctx().data_mut(|d|d.get_temp::<String>(path_key)).unwrap_or_default();
                    let mut case=ui.ctx().data_mut(|d|d.get_temp::<String>(case_key)).unwrap_or_default();
                    let mut output=ui.ctx().data_mut(|d|d.get_temp::<String>(output_key)).unwrap_or_default();
                    let mut object=ui.ctx().data_mut(|d|d.get_temp::<String>(object_key)).unwrap_or_default();
                    let mut divisions=ui.ctx().data_mut(|d|d.get_temp::<[u32;3]>(divisions_key)).unwrap_or([8,8,8]);
                    let mut fractions=ui.ctx().data_mut(|d|d.get_temp::<String>(fractions_key)).unwrap_or_default();
                    let mut voxel_spacing=ui.ctx().data_mut(|d|d.get_temp::<f64>(voxel_spacing_key)).unwrap_or(0.002);
                    let mut voxel_ack=ui.ctx().data_mut(|d|d.get_temp::<bool>(voxel_ack_key)).unwrap_or(false);
                    ui.label(tr!("ui.gendesign.cuboid_generate"));
                    crate::ui_kit::text_field(ui, &mut output, tr!("ui.gendesign.cuboid_output"));
                    let catalog_waiting=app.session.study.pending.values().any(|p|p.operation=="list_research_objects");
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.cuboid_list_objects"), crate::ui_kit::Button::Enabled(!catalog_waiting && app.session.study.revision.is_some())).clicked() {run(app,"study.list_research_objects",json!({}));}
                    let catalog=app.session.study.captured_objects.as_ref().filter(|catalog|app.session.study.captured_objects_study_id.as_deref()==Some(&study.study_id) && app.session.study.revision.as_ref().is_some_and(|revision|catalog["revision_id"]==revision.revision_id && revision.study==study && solidcraft_engine::study::fingerprint(&app.session).ok().as_deref()==Some(&revision.geometry_fingerprint)));
                    let objects=catalog.and_then(|v|v["objects"].as_array()).cloned().unwrap_or_default();
                    if !objects.iter().any(|v|v["object_id"].as_u64().is_some_and(|id|id.to_string()==object)) {object.clear();}
                    let selected=objects.iter().find(|v|v["object_id"].as_u64().is_some_and(|id|id.to_string()==object)).map(|v|format!("{} (ID {})",v["bodies"].as_array().map(|b|b.iter().filter_map(|x|x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default(),object)).unwrap_or_else(||tr!("ui.gendesign.cuboid_choose_object").to_owned());
                    crate::ui_kit::dropdown_menu(ui,"cuboid_object_menu",&selected,|ui| {
                        for item in &objects {if let Some(id)=item["object_id"].as_u64() {let label=format!("{} (ID {})",item["bodies"].as_array().map(|b|b.iter().filter_map(|x|x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default(),id);if crate::ui_kit::list_picker(ui,&label,&label,object==id.to_string()).clicked(){object=id.to_string();}}}
                    });
                    if catalog.is_none() {ui.label(tr!("ui.gendesign.cuboid_catalog_required"));} else if objects.is_empty() {ui.label(tr!("ui.gendesign.cuboid_no_objects"));}
                    let has_catalog=catalog.is_some();
                    ui.label(tr!("ui.gendesign.cuboid_divisions"));
                    ui.horizontal(|ui| {for value in &mut divisions {crate::ui_kit::number_field(ui, value, 1..=1000, 1.0, "");}});
                    crate::ui_kit::text_field(ui, &mut fractions, tr!("ui.gendesign.cuboid_fractions"));
                    ui.label(tr!("ui.gendesign.cuboid_fractions_help"));
                    let waiting=app.session.study.pending.values().any(|p|p.operation=="generate_research_cuboid_mesh");
                    let voxel_waiting=app.session.study.pending.values().any(|p|p.operation=="generate_research_indexed_voxel");
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.cuboid_run"), crate::ui_kit::Button::Enabled(!waiting && !voxel_waiting && !catalog_waiting && has_catalog && !output.trim().is_empty() && !object.trim().is_empty())).clicked() {
                        match object.trim().parse::<u64>() {
                            Ok(id)=>{if fractions.trim().is_empty(){run(app,"study.generate_research_cuboid_mesh",json!({"path":output.as_str(),"object_id":id,"divisions":divisions}));}else if let Ok(value)=serde_json::from_str::<[Vec<f64>;3]>(&fractions){run(app,"study.generate_research_cuboid_mesh",json!({"path":output.as_str(),"object_id":id,"fractions":value}));}else{app.set_status(tr!("ui.gendesign.cuboid_fractions_invalid"),true);}},
                            Err(_)=>app.set_status(tr!("ui.gendesign.cuboid_object_invalid"),true),
                        }
                    }
                    ui.separator();
                    ui.label(tr!("ui.gendesign.voxel_research"));
                    ui.colored_label(tokens.warning,tr!("ui.gendesign.voxel_warning"));
                    ui.horizontal(|ui| {ui.label(tr!("ui.gendesign.voxel_spacing"));crate::ui_kit::number_field(ui, &mut voxel_spacing, 0.000001..=1.0, 0.0001, "");});
                    crate::ui_kit::checkbox(ui, tr!("ui.gendesign.voxel_ack"), &mut voxel_ack);
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.voxel_run"), crate::ui_kit::Button::Enabled(voxel_ack && !waiting && !voxel_waiting && !catalog_waiting && has_catalog && !output.trim().is_empty() && !object.trim().is_empty())).clicked() {
                        match object.trim().parse::<u64>() {
                            Ok(id)=>run(app,"study.generate_research_indexed_voxel",json!({"path":output.as_str(),"object_id":id,"max_spacing_m":voxel_spacing,"dimensions":divisions,"acknowledge_heuristic":true})),
                            Err(_)=>app.set_status(tr!("ui.gendesign.cuboid_object_invalid"),true),
                        }
                    }
                    if let Some(mesh)=&app.session.study.generated_mesh && app.session.study.generated_mesh_study_id.as_deref()==Some(&study.study_id) {
                        if waiting || voxel_waiting {ui.label(tr!("ui.gendesign.boundary_previous"));}
                        let current=app.session.study.revision.as_ref().is_some_and(|revision|mesh["revision_id"]==revision.revision_id && revision.study==study && solidcraft_engine::study::fingerprint(&app.session).ok().as_deref()==Some(&revision.geometry_fingerprint));
                        if !current {ui.colored_label(tokens.warning,tr!("ui.gendesign.historical"));}
                        if let Some(saved)=mesh["path"].as_str() {
                            ui.label(format!("{}: {}",tr!("ui.gendesign.cuboid_saved"),saved));
                            if crate::ui_kit::button(ui, tr!("ui.gendesign.cuboid_use"), crate::ui_kit::Button::Enabled(current)).clicked(){path=saved.to_owned();}
                        }
                    }
                    ui.ctx().data_mut(|d|{d.insert_temp(output_key,output);d.insert_temp(object_key,object);d.insert_temp(divisions_key,divisions);d.insert_temp(fractions_key,fractions);d.insert_temp(voxel_spacing_key,voxel_spacing);d.insert_temp(voxel_ack_key,voxel_ack);});
                    ui.separator();
                    if !study.load_cases.iter().any(|v|v.name==case) {case=study.load_cases.first().map(|v|v.name.clone()).unwrap_or_default();}
                    crate::ui_kit::text_field(ui, &mut path, tr!("ui.gendesign.boundary_path"));
                    ui.separator();
                    ui.label(tr!("ui.gendesign.mesh_screen_scope"));
                    let tolerance_key=egui::Id::unique(("mesh_screen_tolerance",&study.study_id));
                    let mut tolerance=ui.ctx().data_mut(|d|d.get_temp::<String>(tolerance_key)).unwrap_or_default();
                    crate::ui_kit::text_field(ui, &mut tolerance, tr!("ui.gendesign.mesh_screen_tolerance"));
                    let screen_waiting=app.session.study.pending.values().any(|p|p.operation=="screen_research_mesh");
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.mesh_screen_run"), crate::ui_kit::Button::Enabled(!screen_waiting && !path.trim().is_empty() && !tolerance.trim().is_empty())).clicked() {
                        match tolerance.trim().parse::<f64>() {
                            Ok(value) if value.is_finite() && value>0. => run(app,"study.screen_research_mesh",json!({"path":path.as_str(),"tolerance_m":value})),
                            _ => app.set_status(tr!("ui.gendesign.mesh_screen_invalid"),true),
                        }
                    }
                    ui.ctx().data_mut(|d|d.insert_temp(tolerance_key,tolerance));
                    let last=&app.session.study.last;
                    if last["study_context_id"]==study.study_id && last["path"].as_str()==Some(path.as_str()) && last["screen_passed"].is_boolean() {
                        ui.label(if last["screen_passed"]==true {tr!("ui.gendesign.mesh_screen_passed")} else {tr!("ui.gendesign.mesh_screen_not_passed")});
                        ui.label(format!("{}: {} m",tr!("ui.gendesign.mesh_screen_tolerance"),last["near_nodes"]["tolerance_m"]));
                        ui.label(tr!("ui.gendesign.mesh_screen_file_may_change"));
                    }
                    let selected=if case.is_empty(){tr!("ui.gendesign.boundary_no_case").to_owned()}else{case.clone()};
                    crate::ui_kit::dropdown_menu(ui,"boundary_case_menu",&selected,|ui| {
                        for item in &study.load_cases {if crate::ui_kit::list_picker(ui,&item.name,&item.name,case==item.name).clicked(){case=item.name.clone();}}
                    });
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.boundary_run"), crate::ui_kit::Button::Enabled(!path.trim().is_empty() && !case.is_empty())).clicked() {
                        run(app,"study.derive_research_boundary",json!({"path":path.as_str(),"case_name":case.as_str()}));
                    }
                    ui.ctx().data_mut(|d|{d.insert_temp(path_key,path);d.insert_temp(case_key,case);});
                    if let Some(last)=&app.session.study.derived_boundary && app.session.study.derived_boundary_study_id.as_deref()==Some(&study.study_id) {
                        if app.session.study.pending.values().any(|p|p.operation=="derive_research_boundary") {ui.label(tr!("ui.gendesign.boundary_previous"));}
                        let current=app.session.study.revision.as_ref().is_some_and(|revision|
                            last["revision_id"]==revision.revision_id && revision.study==study
                            && solidcraft_engine::study::fingerprint(&app.session).ok().as_deref()==Some(&revision.geometry_fingerprint));
                        if !current {ui.colored_label(tokens.warning,tr!("ui.gendesign.historical"));}
                        if let Some(faces)=last["boundary"]["mesh_faces"].as_array() {
                            ui.label(format!("{}: {}",tr!("ui.gendesign.research_case"),last["case_name"].as_str().unwrap_or("")));
                            ui.label(format!("{}: {}",tr!("ui.gendesign.boundary_faces"),faces.len()));
                            ui.label(tr!("ui.gendesign.boundary_details"));
                        }
                    }
                });
                crate::ui_kit::section(ui, "ui.gendesign.surface_pairs_title", tr!("ui.gendesign.surface_pairs_title"), false, |ui| {
                    ui.label(tr!("ui.gendesign.surface_pairs_scope"));
                    let object_key=egui::Id::unique(("surface_pairs_object",&study.study_id));
                    let budget_key=egui::Id::unique(("surface_pairs_budget",&study.study_id));
                    let mut object=ui.ctx().data_mut(|d|d.get_temp::<String>(object_key)).unwrap_or_default();
                    let mut budget=ui.ctx().data_mut(|d|d.get_temp::<u64>(budget_key)).unwrap_or(4_000_000);
                    let catalog_waiting=app.session.study.pending.values().any(|p|p.operation=="list_research_objects");
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.cuboid_list_objects"), crate::ui_kit::Button::Enabled(!catalog_waiting && app.session.study.revision.is_some())).clicked(){run(app,"study.list_research_objects",json!({}));}
                    let catalog=app.session.study.captured_objects.as_ref().filter(|catalog|app.session.study.captured_objects_study_id.as_deref()==Some(&study.study_id) && app.session.study.revision.as_ref().is_some_and(|r|catalog["revision_id"]==r.revision_id && r.study==study && solidcraft_engine::study::fingerprint(&app.session).ok().as_deref()==Some(&r.geometry_fingerprint)));
                    let objects=catalog.and_then(|v|v["objects"].as_array()).cloned().unwrap_or_default();
                    if !objects.iter().any(|v|v["object_id"].as_u64().is_some_and(|id|id.to_string()==object)){object.clear();}
                    let selected=objects.iter().find(|v|v["object_id"].as_u64().is_some_and(|id|id.to_string()==object)).map(|v|format!("{} (ID {})",v["bodies"].as_array().map(|b|b.iter().filter_map(|x|x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default(),object)).unwrap_or_else(||tr!("ui.gendesign.cuboid_choose_object").to_owned());
                    crate::ui_kit::dropdown_menu(ui,"surface_pairs_object_menu",&selected,|ui|{for item in &objects {if let Some(id)=item["object_id"].as_u64(){let label=format!("{} (ID {})",item["bodies"].as_array().map(|b|b.iter().filter_map(|x|x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default(),id);if crate::ui_kit::list_picker(ui,&label,&label,object==id.to_string()).clicked(){object=id.to_string();}}}});
                    if catalog.is_none(){ui.label(tr!("ui.gendesign.surface_pairs_catalog_required"));}
                    ui.horizontal(|ui|{ui.label(tr!("ui.gendesign.surface_pairs_budget"));crate::ui_kit::number_field(ui, &mut budget, 1..=40_000_000, 1.0, "");});
                    let waiting=app.session.study.pending.values().any(|p|p.operation=="research_surface_pairs");
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.surface_pairs_run"), crate::ui_kit::Button::Enabled(!waiting && !catalog_waiting && catalog.is_some() && !object.is_empty())).clicked() && let Ok(id)=object.parse::<u64>() {run(app,"study.research_surface_pairs",json!({"object_id":id,"work_budget":budget}));}
                    if let Some(last)=&app.session.study.surface_pairs && app.session.study.surface_pairs_study_id.as_deref()==Some(&study.study_id) {
                        let current=app.session.study.revision.as_ref().is_some_and(|r|last["revision_id"]==r.revision_id && r.study==study && solidcraft_engine::study::fingerprint(&app.session).ok().as_deref()==Some(&r.geometry_fingerprint));
                        if !current {ui.colored_label(tokens.warning,tr!("ui.gendesign.historical"));}
                        if waiting {ui.label(tr!("ui.gendesign.boundary_previous"));}
                        if let Some(count)=last["diagnostic"]["intersecting_pairs"].as_u64(){ui.label(format!("{}: {}",tr!("ui.gendesign.surface_pairs_count"),count));}
                        if let Some(hash)=last["record_sha256"].as_str(){ui.label(format!("{}: {}…",tr!("ui.gendesign.surface_pairs_record"),hash.get(..12).unwrap_or(hash))).backing_on_hover_text(hash);if crate::ui_kit::button(ui, tr!("ui.gendesign.surface_pairs_select_export"), crate::ui_kit::Button::Normal).clicked(){ui.ctx().data_mut(|d|d.insert_temp(egui::Id::unique(("research_export_surface_record",&study.study_id)),hash.to_owned()));}} else {ui.label(tr!("ui.gendesign.surface_pairs_unretained"));}
                        ui.label(tr!("ui.gendesign.surface_pairs_unqualified"));
                    }
                    let history_waiting=app.session.study.pending.values().any(|p|p.operation=="list_surface_pair_history");
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.surface_pairs_history"), crate::ui_kit::Button::Enabled(!history_waiting && app.session.study.revision.is_some())).clicked(){run(app,"study.list_surface_pair_history",json!({}));}
                    if let Some(history)=&app.session.study.surface_pair_history && app.session.study.surface_pair_history_study_id.as_deref()==Some(&study.study_id) {
                        let current=app.session.study.revision.as_ref().is_some_and(|r|history["revision_id"]==r.revision_id && r.study==study && solidcraft_engine::study::fingerprint(&app.session).ok().as_deref()==Some(&r.geometry_fingerprint));
                        if !current {ui.colored_label(tokens.warning,tr!("ui.gendesign.historical"));}
                        if history_waiting {ui.label(tr!("ui.gendesign.boundary_previous"));}
                        if let Some(records)=history["records"].as_array(){
                            ui.label(format!("{}: {}",tr!("ui.gendesign.surface_pairs_history_count"),records.len()));
                            for item in records {let r=&item["record"]["result"];if let (Some(object),Some(count),Some(hash))=(r["object_id"].as_u64(),r["diagnostic"]["intersecting_pairs"].as_u64(),item["record_sha256"].as_str()){ui.label(format!("{} {} · {} {}",tr!("ui.gendesign.surface_pairs_object"),object,tr!("ui.gendesign.surface_pairs_count"),count));ui.small(format!("SHA-256 {}…",hash.get(..12).unwrap_or(hash))).backing_on_hover_text(hash);if crate::ui_kit::button(ui, tr!("ui.gendesign.surface_pairs_select_export"), crate::ui_kit::Button::Normal).clicked(){ui.ctx().data_mut(|d|d.insert_temp(egui::Id::unique(("research_export_surface_record",&study.study_id)),hash.to_owned()));}}}
                        }
                        ui.label(tr!("ui.gendesign.surface_pairs_unqualified"));
                    }
                    ui.ctx().data_mut(|d|{d.insert_temp(object_key,object);d.insert_temp(budget_key,budget);});
                });
                crate::ui_kit::section(ui, "ui.gendesign.research_jobs", tr!("ui.gendesign.research_jobs"), false, |ui| {
                    ui.label(tr!("ui.gendesign.research_unqualified"));
                    ui.label(tr!("ui.gendesign.research_input_note"));
                    let prep_source_key=egui::Id::unique(("research_prep_source",&study.study_id));
                    let prep_dest_key=egui::Id::unique(("research_prep_dest",&study.study_id));
                    let mut prep_source=ui.ctx().data_mut(|d|d.get_temp::<String>(prep_source_key)).unwrap_or_default();
                    let mut prep_dest=ui.ctx().data_mut(|d|d.get_temp::<String>(prep_dest_key)).unwrap_or_default();
                    let policy_key=egui::Id::unique(("research_require_mesh_policy",&study.study_id));
                    let tolerance_key=egui::Id::unique(("research_required_mesh_tolerance",&study.study_id));
                    let rect_key=egui::Id::unique(("research_require_rectilinear",&study.study_id));
                    let cell_key=egui::Id::unique(("research_require_cell_injectivity",&study.study_id));
                    let mut require_cell_injectivity=ui.ctx().data_mut(|d|d.get_temp::<bool>(cell_key)).unwrap_or(false);
                    let mut require_rectilinear=ui.ctx().data_mut(|d|d.get_temp::<bool>(rect_key)).unwrap_or(false);
                    let mut require_policy=ui.ctx().data_mut(|d|d.get_temp::<bool>(policy_key)).unwrap_or(false);
                    let mut policy_tolerance=ui.ctx().data_mut(|d|d.get_temp::<f64>(tolerance_key)).unwrap_or(1e-9);
                    crate::ui_kit::checkbox(ui, tr!("ui.gendesign.prep_mesh_policy"), &mut require_policy);
                    if require_policy {ui.horizontal(|ui|{ui.label(tr!("ui.gendesign.prep_mesh_tolerance"));crate::ui_kit::number_field(ui, &mut policy_tolerance, 1e-15..=1e3, 1e-9, "");});ui.label(tr!("ui.gendesign.prep_mesh_policy_scope"));}
                    if require_policy {crate::ui_kit::checkbox(ui, tr!("ui.gendesign.prep_require_rectilinear"), &mut require_rectilinear);if require_rectilinear {ui.label(tr!("ui.gendesign.prep_rectilinear_scope"));}}
                    if require_policy {crate::ui_kit::checkbox(ui, tr!("ui.gendesign.prep_require_cell_injectivity"), &mut require_cell_injectivity);if require_cell_injectivity {ui.label(tr!("ui.gendesign.prep_cell_injectivity_scope"));}}
                    let mesh_tolerance=if require_policy {Some(policy_tolerance)} else {None};
                    ui.ctx().data_mut(|d|{d.insert_temp(policy_key,require_policy);d.insert_temp(tolerance_key,policy_tolerance);d.insert_temp(rect_key,require_rectilinear);d.insert_temp(cell_key,require_cell_injectivity);});
                    ui.label(tr!("ui.gendesign.prep_scope"));
                    crate::ui_kit::text_field(ui, &mut prep_source, tr!("ui.gendesign.prep_source"));
                    crate::ui_kit::text_field(ui, &mut prep_dest, tr!("ui.gendesign.prep_dest"));
                    let prep_waiting=app.session.study.pending.values().any(|p|p.operation=="prepare_research_input");
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.prep_run"), crate::ui_kit::Button::Enabled(!prep_waiting && !prep_source.trim().is_empty() && !prep_dest.trim().is_empty())).clicked(){let mut params=json!({"source":prep_source.as_str(),"destination":prep_dest.as_str()});if let Some(t)=mesh_tolerance {params["mesh_tolerance_m"]=json!(t);if require_rectilinear {params["require_rectilinear_partition"]=json!(true);}
if require_cell_injectivity {params["require_cell_injectivity"]=json!(true);}}run(app,"study.prepare_research_input",params);}
                    let fp_case_key=egui::Id::unique(("support_footprint_case",&study.study_id));
                    let mut fp_case=ui.ctx().data_mut(|d|d.get_temp::<String>(fp_case_key)).unwrap_or_default();
                    crate::ui_kit::text_field(ui, &mut fp_case, tr!("ui.gendesign.support_footprint_case"));
                    let fp_waiting=app.session.study.pending.values().any(|p|p.operation=="inspect_support_footprint");
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.support_footprint_run"), crate::ui_kit::Button::Enabled(!fp_waiting && !prep_source.trim().is_empty() && !fp_case.trim().is_empty())).clicked(){run(app,"study.inspect_support_footprint",json!({"source":prep_source.as_str(),"case_name":fp_case.as_str()}));}
                    ui.label(tr!("ui.gendesign.support_footprint_scope"));
                    if let Some(last)=&app.session.study.support_footprint && app.session.study.support_footprint_study_id.as_deref()==Some(&study.study_id) {
                        let current=app.session.study.revision.as_ref().is_some_and(|r|last["revision_id"]==r.revision_id && r.study==study && solidcraft_engine::study::fingerprint(&app.session).ok().as_deref()==Some(&r.geometry_fingerprint)) && last["preparation_path"]==prep_source && last["preparation_case_name"]==fp_case;
                        if !current {ui.colored_label(tokens.warning,tr!("ui.gendesign.historical"));}
                        if let (Some(distance),Some(node),Some(count))=(last["footprint"]["summary"]["max_distance_m"].as_f64(),last["footprint"]["summary"]["worst_node"].as_u64(),last["footprint"]["summary"]["nodes_checked"].as_u64()){ui.label(format!("{}: {:.6} mm · {} {} · {} {}",tr!("ui.gendesign.support_footprint_max"),distance*1000.,tr!("ui.gendesign.support_footprint_node"),node,tr!("ui.gendesign.support_footprint_count"),count));}
                        if let Some(hash)=last["support_request_sha256"].as_str(){ui.small(format!("SHA-256 {}…",hash.get(..12).unwrap_or(hash))).backing_on_hover_text(hash);}
                    }
                    ui.ctx().data_mut(|d|d.insert_temp(fp_case_key,fp_case));
                    ui.ctx().data_mut(|d|{d.insert_temp(prep_source_key,prep_source);d.insert_temp(prep_dest_key,prep_dest);});
                    ui.separator();
                    ui.label(tr!("ui.gendesign.auto_prep_scope"));
                    let cuboid_guard_key=egui::Id::unique(("research_include_cuboid_guard",&study.study_id));
                    let mut include_guard=ui.ctx().data_mut(|d|d.get_temp::<bool>(cuboid_guard_key)).unwrap_or(false);
                    crate::ui_kit::checkbox(ui, tr!("ui.gendesign.prep_cuboid_guard"), &mut include_guard);
                    if include_guard {ui.label(tr!("ui.gendesign.prep_cuboid_guard_scope"));}
                    ui.ctx().data_mut(|d|d.insert_temp(cuboid_guard_key,include_guard));
                    let auto_mesh_key=egui::Id::unique(("research_auto_mesh",&study.study_id));
                    let auto_source_key=egui::Id::unique(("research_auto_source",&study.study_id));
                    let auto_dest_key=egui::Id::unique(("research_auto_dest",&study.study_id));
                    let mut auto_mesh=ui.ctx().data_mut(|d|d.get_temp::<String>(auto_mesh_key)).unwrap_or_default();
                    let mut auto_source=ui.ctx().data_mut(|d|d.get_temp::<String>(auto_source_key)).unwrap_or_default();
                    let mut auto_dest=ui.ctx().data_mut(|d|d.get_temp::<String>(auto_dest_key)).unwrap_or_default();
                    if let Some(mesh)=&app.session.study.generated_mesh && app.session.study.generated_mesh_study_id.as_deref()==Some(&study.study_id) {
                        let current=app.session.study.revision.as_ref().is_some_and(|r|mesh["revision_id"]==r.revision_id && r.study==study && solidcraft_engine::study::fingerprint(&app.session).ok().as_deref()==Some(&r.geometry_fingerprint));
                        if let Some(saved)=mesh["path"].as_str() && crate::ui_kit::button(ui, tr!("ui.gendesign.auto_prep_use_mesh"), crate::ui_kit::Button::Enabled(current)).clicked(){auto_mesh=saved.to_owned();}
                    }
                    crate::ui_kit::text_field(ui, &mut auto_mesh, tr!("ui.gendesign.auto_prep_mesh"));
                    crate::ui_kit::text_field(ui, &mut auto_source, tr!("ui.gendesign.auto_prep_source"));
                    crate::ui_kit::text_field(ui, &mut auto_dest, tr!("ui.gendesign.prep_dest"));
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.auto_prep_run"), crate::ui_kit::Button::Enabled(!prep_waiting && !auto_mesh.trim().is_empty() && !auto_source.trim().is_empty() && !auto_dest.trim().is_empty())).clicked(){let mut params=json!({"mesh":auto_mesh.as_str(),"source":auto_source.as_str(),"destination":auto_dest.as_str()});if let Some(t)=mesh_tolerance {params["mesh_tolerance_m"]=json!(t);if require_rectilinear {params["require_rectilinear_partition"]=json!(true);}
if require_cell_injectivity {params["require_cell_injectivity"]=json!(true);}}
if include_guard {params["include_captured_cuboid_guard"]=json!(true);}run(app,"study.prepare_research_cuboid",params);}
                    ui.ctx().data_mut(|d|{d.insert_temp(auto_mesh_key,auto_mesh);d.insert_temp(auto_source_key,auto_source);d.insert_temp(auto_dest_key,auto_dest);});


                    let path_key = egui::Id::unique(("research_input_path", &study.study_id));
                    let key_key = egui::Id::unique(("research_submit_key", &study.study_id));
                    let mut path = ui.ctx().data_mut(|d| d.get_temp::<String>(path_key)).unwrap_or_default();
                    let mut key = ui.ctx().data_mut(|d| d.get_temp::<String>(key_key)).unwrap_or_else(gendesign_contracts::id);
                    if let Some(prepared)=&app.session.study.prepared_input && app.session.study.prepared_input_study_id.as_deref()==Some(&study.study_id) {
                        let current=app.session.study.revision.as_ref().is_some_and(|revision|prepared["revision_id"]==revision.revision_id && revision.study==study && solidcraft_engine::study::fingerprint(&app.session).ok().as_deref()==Some(&revision.geometry_fingerprint));
                        if !current {ui.colored_label(tokens.warning,tr!("ui.gendesign.historical"));}
                        if let Some(tolerance)=prepared["mesh_screen_policy"]["near_node_tolerance_m"].as_f64() {ui.label(format!("{}: {:.9e} m",tr!("ui.gendesign.prep_mesh_policy_selected"),tolerance));} else {ui.colored_label(tokens.warning,tr!("ui.gendesign.prep_mesh_policy_absent"));}
                        if prepared["mesh_screen_policy"]["require_rectilinear_partition"]==true {ui.label(tr!("ui.gendesign.prep_rectilinear_selected"));}
                        if prepared["mesh_screen_policy"]["require_cell_injectivity"]==true {ui.label(tr!("ui.gendesign.prep_cell_injectivity_selected"));}
                        if prepared["captured_cuboid_guard"]==true {ui.label(tr!("ui.gendesign.prep_cuboid_guard_selected"));}
                        let material_message=match prepared["material_comparison"]["status"].as_str() {
                            Some("tensor_values_match")=>"ui.gendesign.material_match",
                            Some("tensor_values_differ")=>"ui.gendesign.material_differ",
                            Some("captured_material_missing")=>"ui.gendesign.material_missing",
                            _=>"ui.gendesign.material_unavailable",
                        };
                        ui.colored_label(tokens.warning,tr(material_message));
                        if let Some(saved)=prepared["path"].as_str() {ui.label(format!("{}: {}",tr!("ui.gendesign.prep_saved"),saved));if crate::ui_kit::button(ui, tr!("ui.gendesign.prep_use"), crate::ui_kit::Button::Enabled(current && !prep_waiting)).clicked(){path=saved.to_owned();}}
                    }
                    crate::ui_kit::text_field(ui, &mut path, tr!("ui.gendesign.research_input_path"));
                    crate::ui_kit::text_field(ui, &mut key, tr!("ui.gendesign.research_submit_key"));
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.research_submit"), crate::ui_kit::Button::Enabled(!path.trim().is_empty() && !key.trim().is_empty())).clicked() {
                        run(app, "study.research_submit", json!({"path":path.as_str(),"idempotency_key":key.as_str()}));
                    }
                    ui.ctx().data_mut(|d| {d.insert_temp(path_key,path);d.insert_temp(key_key,key);});
                    let reconnect_key=egui::Id::unique(("research_reconnect_job", &study.study_id));
                    let mut reconnect=ui.ctx().data_mut(|d|d.get_temp::<String>(reconnect_key)).unwrap_or_default();
                    crate::ui_kit::text_field(ui, &mut reconnect, tr!("ui.gendesign.research_reconnect_id"));
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.reconnect"), crate::ui_kit::Button::Enabled(!reconnect.trim().is_empty())).clicked() {run(app,"study.research_status",json!({"job_id":reconnect.as_str()}));}
                    ui.ctx().data_mut(|d|d.insert_temp(reconnect_key,reconnect));
                    if let Some(job) = app.session.study.research_job.clone() {
                        ui.label(format!("{}: {}", tr!("render.result_job"), job));
                        if let Some(status) = &app.session.study.research_status
                            && status["job_id"] == job {
                                if let Some(state)=status["state"].as_str(){ui.label(format!("{}: {}",tr!("ui.gendesign.status"),state));}
                                if status["state"]=="completed" {
                                    ui.label(tr!("ui.gendesign.balance_report_scope"));
                                    let cases=status["result"]["receipt"]["cases"].as_array();
                                    if let Some(cases)=cases.filter(|v| !v.is_empty() && v.len()<=64) {
                                        for case in cases {
                                            let name=case["case_id"].as_str().filter(|v| !v.is_empty() && v.len()<=128 && !v.chars().any(char::is_control));
                                            let balance=&case["global_equilibrium"];
                                            let f=balance["relative_force_imbalance"].as_f64().filter(|v|v.is_finite() && *v>=0.);
                                            let m=balance["relative_moment_imbalance"].as_f64().filter(|v|v.is_finite() && *v>=0.);
                                            let limit=balance["limit"].as_f64().filter(|v|v.is_finite() && *v>0.);
                                            if let (Some(name),Some(f),Some(m),Some(limit))=(name,f,m,limit) {
                                                ui.label(format!("{} · {}: {:.3e} · {}: {:.3e} · {}: {:.3e}",name,tr!("ui.gendesign.balance_force"),f,tr!("ui.gendesign.balance_moment"),m,tr!("ui.gendesign.balance_limit"),limit));
                                            } else {ui.label(tr!("ui.gendesign.balance_unavailable"));}
                                        }
                                    } else {ui.label(tr!("ui.gendesign.balance_unavailable"));}
                                }
                                let attempt = &status["last_attempt"];
                                let limit_observed=attempt["limit_observation"]["status"]=="requested_limits_observed_at_sample";
                                match attempt["virtual_limit_request_status"].as_str() {
                                    Some("requested") => {
                                        if let Some(bytes) = attempt["requested_virtual_limit_bytes"].as_u64() {
                                            ui.label(format!("{}: {} bytes", tr!("ui.gendesign.research_memory_requested"), bytes));
                                            if !limit_observed {ui.label(tr!("ui.gendesign.research_memory_unverified"));}
                                        }
                                    }
                                    Some("unset") => { ui.label(tr!("ui.gendesign.research_memory_unset")); }
                                    Some("invalid") => { ui.label(tr!("ui.gendesign.research_memory_invalid")); }
                                    _ => {}
                                }
                                match attempt["cpu_limit_request_status"].as_str() {
                                    Some("requested")=>{if let Some(value)=attempt["requested_cpu_limit_seconds"].as_u64(){ui.label(format!("{}: {} s",tr!("ui.gendesign.cpu_requested"),value));}},
                                    Some("unset")=>{ui.label(tr!("ui.gendesign.cpu_unset"));},
                                    Some("invalid")=>{ui.label(tr!("ui.gendesign.cpu_invalid"));},_=>{}
                                }
                                match attempt["file_limit_request_status"].as_str() {
                                    Some("requested")=>{if let Some(value)=attempt["requested_file_limit_bytes"].as_u64(){ui.label(format!("{}: {} bytes",tr!("ui.gendesign.file_requested"),value));}},
                                    Some("unset")=>{ui.label(tr!("ui.gendesign.file_unset"));},
                                    Some("invalid")=>{ui.label(tr!("ui.gendesign.file_invalid"));},_=>{}
                                }
                                match attempt["launcher_configured"].as_bool() {
                                    Some(true)=>{ui.label(tr(if limit_observed {"ui.gendesign.launcher_present"} else {"ui.gendesign.launcher_configured"}));},
                                    Some(false)=>{ui.label(tr!("ui.gendesign.launcher_missing"));},_=>{}
                                }
                                if limit_observed {ui.label(tr!("ui.gendesign.limit_observed_once"));}
                        }
                        ui.horizontal(|ui| {
                            if crate::ui_kit::button(ui, tr!("ui.gendesign.status"), crate::ui_kit::Button::Normal).clicked() {run(app,"study.research_status",json!({}));}
                            if crate::ui_kit::button(ui, tr!("ui.cancel"), crate::ui_kit::Button::Normal).clicked() {run(app,"study.research_cancel",json!({}));}
                            let interrupted=app.session.study.research_status.as_ref().is_some_and(|v|v["job_id"]==job && v["state"]=="interrupted");
                            if crate::ui_kit::button(ui, tr!("ui.gendesign.research_retry"), crate::ui_kit::Button::Enabled(interrupted)).clicked() {run(app,"study.research_retry",json!({}));}
                        });
                        let job_screen_key=egui::Id::unique(("research_job_mesh_tolerance",&study.study_id));
                        let mut job_tolerance=ui.ctx().data_mut(|d|d.get_temp::<String>(job_screen_key)).unwrap_or_default();
                        crate::ui_kit::text_field(ui, &mut job_tolerance, tr!("ui.gendesign.mesh_screen_tolerance"));
                        let screen_waiting=app.session.study.pending.values().any(|p|p.operation=="screen_research_job_mesh");
                        let ready=app.session.study.research_status.as_ref().is_some_and(|v|v["job_id"]==job && v["revision_id"].as_str().is_some_and(gendesign_contracts::valid_id) && v["input_sha256"].as_str().is_some_and(gendesign_contracts::valid_digest));
                        if crate::ui_kit::button(ui, tr!("ui.gendesign.job_mesh_screen_run"), crate::ui_kit::Button::Enabled(ready && !screen_waiting && !job_tolerance.trim().is_empty())).clicked() {
                            match job_tolerance.trim().parse::<f64>() {
                                Ok(value) if value.is_finite() && value>0. => run(app,"study.screen_research_job_mesh",json!({"tolerance_m":value})),
                                _ => app.set_status(tr!("ui.gendesign.mesh_screen_invalid"),true),
                            }
                        }
                        ui.ctx().data_mut(|d|d.insert_temp(job_screen_key,job_tolerance));
                        let last=&app.session.study.last;
                        if last["job_id"]==job && last["study_id"]==study.study_id && last["screen_passed"].is_boolean() {
                            ui.label(if last["screen_passed"]==true {tr!("ui.gendesign.mesh_screen_passed")} else {tr!("ui.gendesign.mesh_screen_not_passed")});
                            ui.label(format!("{}: {}",tr!("ui.gendesign.research_revision"),last["host_revision_status"].as_str().unwrap_or("unknown")));
                            ui.label(tr!("ui.gendesign.job_mesh_screen_scope"));
                        }
                        let export_key=egui::Id::unique(("research_export_path",&study.study_id));
                        let mut export_path=ui.ctx().data_mut(|d|d.get_temp::<String>(export_key)).unwrap_or_default();
                        crate::ui_kit::text_field(ui, &mut export_path, tr!("ui.gendesign.research_export_path"));
                        let complete=app.session.study.research_status.as_ref().is_some_and(|v|v["job_id"]==job && v["state"]=="completed");
                        let record_key=egui::Id::unique(("research_export_surface_record",&study.study_id));
                        let mut record=ui.ctx().data_mut(|d|d.get_temp::<String>(record_key)).unwrap_or_default();
                        crate::ui_kit::text_field(ui, &mut record, tr!("ui.gendesign.research_export_surface_record"));
                        ui.label(tr!("ui.gendesign.research_export_surface_scope"));
                        if crate::ui_kit::button(ui, tr!("ui.gendesign.research_export"), crate::ui_kit::Button::Enabled(complete && !export_path.trim().is_empty() && (record.is_empty() || gendesign_contracts::valid_digest(&record)))).clicked() {
                            let mut params=json!({"path":export_path.as_str()});
                            if !record.is_empty(){params["surface_record_sha256"]=json!(record.as_str());}
                            run(app,"study.research_export",params);
                        }
                        ui.ctx().data_mut(|d|d.insert_temp(record_key,record));
                        ui.ctx().data_mut(|d|d.insert_temp(export_key,export_path));
                    }
                });
                crate::ui_kit::section(ui, "ui.gendesign.research_summary", tr!("ui.gendesign.research_summary"), false, |ui| {
                    ui.label(tr!("ui.gendesign.research_unqualified"));
                    let path_key = egui::Id::unique(("research_bundle_path", &study.study_id));
                    let case_key = egui::Id::unique(("research_bundle_case", &study.study_id));
                    let mut path = ui.ctx().data_mut(|d| d.get_temp::<String>(path_key)).unwrap_or_default();
                    let mut case = ui.ctx().data_mut(|d| d.get_temp::<String>(case_key)).unwrap_or_default();
                    crate::ui_kit::text_field(ui, &mut path, tr!("ui.gendesign.research_path"));
                    crate::ui_kit::text_field(ui, &mut case, tr!("ui.gendesign.research_case"));
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.research_inspect"), crate::ui_kit::Button::Enabled(!path.trim().is_empty() && !case.trim().is_empty())).clicked() {
                        run(app, "study.inspect_research_summary", json!({"path":path.as_str(),"case_id":case.as_str()}));
                    }
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.research_displacement_extrema"), crate::ui_kit::Button::Enabled(!path.trim().is_empty() && !case.trim().is_empty())).clicked() {
                        run(app, "study.inspect_research_displacement_extrema", json!({"path":path.as_str(),"case_id":case.as_str()}));
                    }
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.research_stress_extrema"), crate::ui_kit::Button::Enabled(!path.trim().is_empty() && !case.trim().is_empty())).clicked() {
                        run(app, "study.inspect_research_stress_extrema", json!({"path":path.as_str(),"case_id":case.as_str()}));
                    }
                    let object_key = egui::Id::unique(("research_bundle_object", &study.study_id));
                    let mut object = ui.ctx().data_mut(|d| d.get_temp::<String>(object_key)).unwrap_or_default();
                    crate::ui_kit::text_field(ui, &mut object, tr!("ui.gendesign.research_cuboid_object"));
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.research_cuboid_inspect"), crate::ui_kit::Button::Enabled(!path.trim().is_empty() && !object.trim().is_empty())).clicked() {
                        match object.parse::<u64>() {
                            Ok(id) => run(app, "study.inspect_research_cuboid", json!({"path":path.as_str(),"object_id":id})),
                            Err(_) => app.set_status(tr!("ui.gendesign.research_cuboid_object_invalid"), true),
                        }
                    }
                    ui.ctx().data_mut(|d| d.insert_temp(object_key, object));
                    let quantity_key = egui::Id::unique(("research_quantity", &study.study_id));
                    let record_key = egui::Id::unique(("research_record", &study.study_id));
                    let mut quantity = ui.ctx().data_mut(|d| d.get_temp::<String>(quantity_key)).unwrap_or_else(|| "displacement".into());
                    let mut record = ui.ctx().data_mut(|d| d.get_temp::<String>(record_key)).unwrap_or_else(|| "0".into());
                    let selected_quantity = quantity.clone();
                    crate::ui_kit::dropdown_menu(ui, "research_quantity_menu", &selected_quantity, |ui| {
                        for value in ["displacement", "reaction", "strain", "stress"] {
                            if crate::ui_kit::list_picker(ui, value, value, quantity == value).clicked() { quantity = value.into(); }
                        }
                    });
                    crate::ui_kit::text_field(ui, &mut record, tr!("ui.gendesign.research_record"));
                    let inspect_clicked = ui.add_enabled_ui(!path.trim().is_empty() && !case.trim().is_empty(), |ui| crate::ui_kit::primary_button(ui, tr!("ui.gendesign.research_inspect_field")).clicked()).inner;
                    if inspect_clicked {
                        match record.parse::<u64>() {
                            Ok(index) => run(app, "study.inspect_research_field", json!({"path":path.as_str(),"case_id":case.as_str(),"quantity":quantity.as_str(),"record_index":index})),
                            Err(_) => app.set_status(tr!("ui.gendesign.research_record_invalid"), true),
                        }
                    }
                    ui.ctx().data_mut(|d| { d.insert_temp(quantity_key, quantity); d.insert_temp(record_key, record); });
                    ui.ctx().data_mut(|d| { d.insert_temp(path_key, path); d.insert_temp(case_key, case); });
                    let last = &app.session.study.last;
                    if last["qualification"] == "research_only_unqualified" && last["classification"].is_object() && last["project_id"] == study.project_id && last["study_id"] == study.study_id {
                        ui.label(format!("{}: {}", tr!("ui.gendesign.research_revision"), last["host_revision_status"].as_str().unwrap_or("unknown")));
                        ui.label(format!("{}: {}", tr!("ui.gendesign.research_cuboid_object"), last["object_id"]));
                        match last["classification"]["status"].as_str() {
                            Some("matched_parsed_tessellation_only") => { ui.label(tr!("ui.gendesign.research_cuboid_matched")); }
                            Some("not_established") => {
                                ui.label(tr!("ui.gendesign.research_cuboid_not_established"));
                                ui.label(format!("{}: {}", tr!("ui.gendesign.research_cuboid_reason"), last["classification"]["reason"].as_str().unwrap_or("")));
                            }
                            _ => { ui.label(tr!("ui.gendesign.research_cuboid_unknown")); }
                        }
                        ui.label(tr!("ui.gendesign.research_cuboid_scope"));
                    }
                    if last["qualification"] == "research_only_unqualified" && last["summary"].is_object() && last["project_id"] == study.project_id && last["study_id"] == study.study_id {
                        ui.label(format!("{}: {}", tr!("ui.gendesign.research_revision"), last["host_revision_status"].as_str().unwrap_or("unknown")));
                        ui.label(format!("{}: {}", tr!("ui.gendesign.research_case"), last["case_id"].as_str().unwrap_or("")));
                        match last["worker_observation_status"].as_str() {
                            Some("observed_prelaunch_path") => {ui.label(format!("{}: {}",tr!("ui.gendesign.summary_worker_observation"),last["worker_path_observation"]["sha256"].as_str().unwrap_or("")));ui.label(tr!("ui.gendesign.summary_worker_observation_scope"));}
                            Some("sealed_elf_snapshot") => {
                                ui.label(format!("{}: {}",tr!("ui.gendesign.summary_worker_snapshot"),display_digest(last["worker_path_observation"]["sha256"].as_str().unwrap_or(""))));
                                if let Some(hash) = last["worker_path_observation"]["launcher"]["sha256"].as_str() {
                                    ui.label(format!("{}: {}",tr!("ui.gendesign.summary_launcher_snapshot"),display_digest(hash)));
                                }
                                ui.label(tr!("ui.gendesign.summary_snapshot_scope"));
                            }
                            Some("unavailable") => {ui.label(tr!("ui.gendesign.summary_worker_observation_unavailable"));}
                            _ => {ui.label(tr!("ui.gendesign.summary_worker_observation_missing"));}
                        }
                        match last["mesh_policy_status"].as_str() {
                            Some("required") => {if let Some(t)=last["mesh_screen_policy"]["near_node_tolerance_m"].as_f64().filter(|v|v.is_finite() && *v>0.) {ui.label(format!("{}: {:.9e} m",tr!("ui.gendesign.summary_mesh_policy"),t));if last["mesh_screen_policy"]["require_rectilinear_partition"]==true {ui.label(tr!("ui.gendesign.prep_rectilinear_selected"));}
if last["mesh_screen_policy"]["require_cell_injectivity"]==true {ui.label(tr!("ui.gendesign.prep_cell_injectivity_selected"));}} else {ui.label(tr!("ui.gendesign.summary_mesh_policy_unavailable"));}}
                            Some("not_required") => {ui.colored_label(tokens.warning,tr!("ui.gendesign.summary_mesh_policy_missing"));}
                            _ => {ui.label(tr!("ui.gendesign.summary_mesh_policy_unavailable"));}
                        }
                        match last["cuboid_guard_status"].as_str() {
                            Some("declared") => {if let Some(id)=last["cuboid_guard"]["object_id"].as_u64() {ui.label(format!("{}: {}",tr!("ui.gendesign.summary_guard_object"),id));if last["cuboid_guard"]["require_complete_boundary_replay"]==true {ui.label(tr!("ui.gendesign.summary_guard_complete"));} else {ui.label(tr!("ui.gendesign.summary_guard_mesh_only"));}} else {ui.label(tr!("ui.gendesign.summary_guard_unavailable"));}}
                            Some("not_declared") => {ui.label(tr!("ui.gendesign.summary_guard_absent"));}
                            _ => {ui.label(tr!("ui.gendesign.summary_guard_unavailable"));}
                        }
                        ui.label(format!("{}: {}", tr!("ui.gendesign.research_residual"), last["summary"]["free_relative_residual"]));
                        ui.label(format!("{}: {} J", tr!("ui.gendesign.research_energy"), last["summary"]["strain_energy_j"]));
                        ui.label(tr!("ui.gendesign.research_details"));
                    }
                    if last["qualification"] == "research_only_unqualified" && last["values"].is_array() && last["project_id"] == study.project_id && last["study_id"] == study.study_id {
                        ui.label(format!("{}: {}", tr!("ui.gendesign.research_revision"), last["host_revision_status"].as_str().unwrap_or("unknown")));
                        ui.label(format!("{} #{}: {} {}", last["quantity"].as_str().unwrap_or(""), last["record_index"], last["values"], last["units"].as_str().unwrap_or("")));
                        ui.label(last["component_convention"].as_str().unwrap_or(""));
                        if last["quantity"] == "stress" {
                            if last["principal_stress_status"] == "computed" {
                                ui.label(format!("{}: {} Pa", tr!("ui.gendesign.principal_stresses"), last["principal_stress_pa"]));
                                ui.label(tr!("ui.gendesign.principal_stresses_limit"));
                            } else if last["principal_stress_status"] == "unavailable_numeric_overflow" {
                                ui.label(tr!("ui.gendesign.principal_stresses_unavailable"));
                            }
                        }
                        ui.label(format!("{}: {} m", tr!("ui.gendesign.research_position"), last["mesh_entity"]["coordinates_m"]));
                        ui.label(tr!("ui.gendesign.research_entity_details"));
                    }
                    if last["qualification"] == "research_only_unqualified" && last["maximum_principal"].is_object() && last["minimum_principal"].is_object() && last["project_id"] == study.project_id && last["study_id"] == study.study_id {
                        ui.label(format!("{}: {}", tr!("ui.gendesign.research_revision"), last["host_revision_status"].as_str().unwrap_or("unknown")));
                        ui.label(format!("{}: {}", tr!("ui.gendesign.research_case"), last["case_id"].as_str().unwrap_or("")));
                        ui.label(format!("{}: {} Pa", tr!("ui.gendesign.research_stress_maximum"), last["maximum_principal"]["principal_stress_pa"][0]));
                        ui.label(format!("{}: {} m", tr!("ui.gendesign.research_position"), last["maximum_principal"]["mesh_entity"]["coordinates_m"]));
                        ui.label(format!("{}: {} Pa", tr!("ui.gendesign.research_stress_minimum"), last["minimum_principal"]["principal_stress_pa"][2]));
                        ui.label(format!("{}: {} m", tr!("ui.gendesign.research_position"), last["minimum_principal"]["mesh_entity"]["coordinates_m"]));
                        ui.label(tr!("ui.gendesign.research_stress_extrema_limit"));
                    }
                    if last["qualification"] == "research_only_unqualified" && last["magnitude_m"].is_number() && last["project_id"] == study.project_id && last["study_id"] == study.study_id {
                        ui.label(format!("{}: {}", tr!("ui.gendesign.research_revision"), last["host_revision_status"].as_str().unwrap_or("unknown")));
                        ui.label(format!("{}: {}", tr!("ui.gendesign.research_case"), last["case_id"].as_str().unwrap_or("")));
                        ui.label(format!("{}: {} m", tr!("ui.gendesign.research_displacement_extrema"), last["magnitude_m"]));
                        ui.label(format!("{}: {} m", tr!("ui.gendesign.research_position"), last["mesh_entity"]["coordinates_m"]));
                        ui.label(tr!("ui.gendesign.research_extrema_limit"));
                    }
                });
                if crate::ui_kit::button(ui, tr!("ui.gendesign.submit"), crate::ui_kit::Button::Normal).clicked() {
                    run(app, "study.solve", json!({"idempotency_key":gendesign_contracts::id(),"delay_ms":10000}));
                }
                ui.horizontal(|ui| {
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.reconnect"), crate::ui_kit::Button::Normal).clicked() {
                        run(app, "study.status", json!({"operation":"jobs"}));
                        run(app, "study.status", json!({"operation":"revisions"}));
                    }
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.status"), crate::ui_kit::Button::Normal).clicked() {
                        run(app, "study.status", json!({}));
                    }
                    if crate::ui_kit::button(ui, tr!("ui.cancel"), crate::ui_kit::Button::Normal).clicked() {
                        run(app, "study.cancel", json!({}));
                    }
                });
                if crate::ui_kit::button(ui, tr!("ui.gendesign.results"), crate::ui_kit::Button::Normal).clicked() {
                    run(app, "study.results", json!({}));
                }
                if app.session.study.candidate.is_some() {
                    ui.label(tr!("ui.gendesign.unvalidated"));
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.import"), crate::ui_kit::Button::Normal).clicked() {
                        run(app, "study.import_candidate", json!({}));
                    }
                    let key = egui::Id::unique("generative_export_path");
                    let mut path = ui.ctx().data_mut(|d| d.get_temp::<String>(key)).unwrap_or_default();
                    crate::ui_kit::text_field(ui, &mut path, tr!("ui.gendesign.destination"));
                    if crate::ui_kit::button(ui, tr!("ui.gendesign.export"), crate::ui_kit::Button::Enabled(!path.trim().is_empty())).clicked() {
                        run(app, "study.export", json!({"path":path}));
                    }
                    ui.ctx().data_mut(|d| d.insert_temp(key, path));
                }
                if crate::generative_study::historical(app) {
                    ui.colored_label(tokens.warning, tr!("ui.gendesign.historical"));
                }
                if !app.session.study.pending.is_empty() {
                    ui.spinner();
                    ui.label(tr!("ui.gendesign.working"));
                }
                if let Some(status) = &app.session.study.job_status {
                    let state = status["state"].as_str().unwrap_or("unknown");
                    ui.label(format!("{}: {}", tr!("render.result_job"), state));
                    if let Some(error) = status["error"].as_str() {
                        ui.colored_label(tokens.warning, error);
                    }
                }
                crate::ui_kit::section(ui, "Technical details", tr!("Technical details"), false, |ui| {
                    let status = serde_json::to_string_pretty(&app.session.study.last).unwrap_or_default();
                    egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                        ui.monospace(status);
                    });
                });
                });
            } else {
                ui.heading(tr!("ui.gendesign.title"));
                if crate::ui_kit::button(ui, tr!("ui.gendesign.create"), crate::ui_kit::Button::Normal).clicked() {
                let study = Study {
                    schema_version: VERSION,
                    project_id: gendesign_contracts::id(),
                    study_id: gendesign_contracts::id(),
                    title: tr!("ui.gendesign.title").into(),
                    regions: Vec::new(),
                    load_cases: Vec::new(),
                    process_profile: json!({"schema_version":1,"provisional":true,"printer":null,"material":null,"slicer":null}),
                    material_card: None,
                    objective: Objective { kind: "minimum_compliance".into(), material_fraction: 0.5 },
                    service_temperature_k: 293.15,
                    load_duration_s: 0.,
                    build_rotation: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                    generation: None,
                };
                run(app, "study.create", json!({"study":study}));
                }
            }
            });
        });
}
fn historical(app: &SolveApp) -> bool {
    solidcraft_engine::study::historical(&app.session)
}
