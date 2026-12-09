//! Stage 3 M4 "Make a part" panel: body roles, faces, load cases, print settings, Generate,
//! progress, cancel and resume, and the outcome list. Every action is a study command.
use crate::{SolveApp, ui_kit::BackingTooltipExt};
use gendesign_contracts::Study;
use gendesign_contracts::generation::{BodyRole, GenerationMaterial, GenerationSetup};
use serde_json::{Value, json};
use solidcraft_ui_text::tr;

const CHORD_MM: f64 = 0.005;
const TERMINAL: [&str; 4] = ["completed", "cancelled", "failed", "interrupted"];

fn run(app: &mut SolveApp, command: &str, params: Value) -> bool {
    match app.run(command, params) {
        Ok(_) => true,
        Err(e) => {
            app.set_status(plain_error(&e), true);
            false
        }
    }
}

/// Publish a control so the control channel (`ui.handles`, prefix `gendesign:`) can click it.
fn handle(name: &str, response: &egui::Response) {
    crate::scenario::publish_target(&format!("gendesign:{name}"), response.rect);
}

fn button(ui: &mut egui::Ui, name: &str, label: &str, enabled: bool) -> bool {
    let r = crate::ui_kit::button(ui, label, crate::ui_kit::Button::Enabled(enabled));
    handle(name, &r);
    r.clicked()
}

/// Values shown in MPa; the saved datasheet always uses Pa. Drafts remain local until
/// the command validates the complete material, so a rejected edit cannot replace a study.
#[derive(Clone, PartialEq)]
struct MaterialDraft {
    label: String,
    e_xy_mpa: f64,
    e_z_mpa: f64,
    tensile_xy_mpa: f64,
    tensile_z_mpa: f64,
    nu: f64,
    density: f64,
}

impl MaterialDraft {
    fn from_material(material: &GenerationMaterial) -> Self {
        let data = material.datasheet.as_ref();
        let number = |key: &str| data.and_then(|d| d.get(key)).and_then(Value::as_f64);
        let e_xy_mpa = number("e_xy_pa").unwrap_or(2.3e9) / 1e6;
        let tensile_xy_mpa = number("tensile_xy_pa").unwrap_or(40e6) / 1e6;
        Self {
            label: data
                .and_then(|d| d["label"].as_str())
                .map(str::to_owned)
                .unwrap_or_else(|| tr!("ui.gendesign.make.custom_default_label").to_string()),
            e_xy_mpa,
            e_z_mpa: number("e_z_pa").map(|v| v / 1e6).unwrap_or(0.85 * e_xy_mpa),
            tensile_xy_mpa,
            tensile_z_mpa: number("tensile_z_pa").map(|v| v / 1e6).unwrap_or(0.5 * tensile_xy_mpa),
            nu: number("nu").unwrap_or(0.35),
            density: number("density_kg_m3").unwrap_or(1240.0),
        }
    }

    fn material(&self, safety_factor: Option<f64>) -> Value {
        let mut material = json!({"datasheet": {
            "label": self.label, "e_xy_pa": self.e_xy_mpa * 1e6, "e_z_pa": self.e_z_mpa * 1e6,
            "tensile_xy_pa": self.tensile_xy_mpa * 1e6, "tensile_z_pa": self.tensile_z_mpa * 1e6,
            "nu": self.nu, "density_kg_m3": self.density
        }});
        if let Some(sf) = safety_factor {
            material["safety_factor"] = json!(sf);
        }
        material
    }
}

/// Returns true while the form has unapplied material changes.
fn material_editor(app: &mut SolveApp, ui: &mut egui::Ui, study: &Study, setup: &GenerationSetup) -> bool {
    let custom = setup.material.datasheet.is_some();
    let mut selected_custom = custom;
    ui.horizontal(|ui| {
        ui.label(tr!("ui.gendesign.make.material"));
        let current = if custom { tr!("ui.gendesign.make.material_custom") } else { tr!("ui.gendesign.make.material_pla") };
        let response = crate::ui_kit::compact_dropdown_menu(ui, "gendesign_material_menu", current, |ui| {
            for (value, label, name) in
                [(false, tr!("ui.gendesign.make.material_pla"), "material_pla"), (true, tr!("ui.gendesign.make.material_custom"), "material_custom")]
            {
                let r = crate::ui_kit::list_picker(ui, name, label, custom == value);
                handle(name, &r);
                if r.clicked() {
                    selected_custom = value;
                }
            }
        });
        handle("material_menu", &response);
    });
    if selected_custom != custom {
        let params = if selected_custom {
            json!({"material": MaterialDraft::from_material(&setup.material).material(setup.material.safety_factor)})
        } else {
            json!({"material_preset":"pla-nominal-v1"})
        };
        run(app, "study.generation_options", params);
        return true;
    }
    if !custom {
        help(ui, tr!("ui.gendesign.make.material_help"));
        return false;
    }
    help(ui, tr!("ui.gendesign.make.custom_help"));
    help(ui, tr!("ui.gendesign.make.custom_model"));
    let key = egui::Id::unique(("gendesign_material_draft", &study.study_id));
    let applied = MaterialDraft::from_material(&setup.material);
    let mut draft = ui
        .ctx()
        .data_mut(|d| d.get_temp::<(GenerationMaterial, MaterialDraft)>(key))
        .filter(|(material, _)| material == &setup.material)
        .map(|(_, draft)| draft)
        .unwrap_or_else(|| applied.clone());
    ui.horizontal(|ui| {
        ui.label(tr!("ui.gendesign.make.custom_label"));
        let (_, response) = crate::ui_kit::text_field_reserving(ui, &mut draft.label, "", 0.0);
        handle("material_label", &response);
    });
    for (label, value, suffix, name) in [
        (tr!("ui.gendesign.make.custom_e_xy"), &mut draft.e_xy_mpa, " MPa", "material_e_xy"),
        (tr!("ui.gendesign.make.custom_e_z"), &mut draft.e_z_mpa, " MPa", "material_e_z"),
        (tr!("ui.gendesign.make.custom_tensile_xy"), &mut draft.tensile_xy_mpa, " MPa", "material_tensile_xy"),
        (tr!("ui.gendesign.make.custom_tensile_z"), &mut draft.tensile_z_mpa, " MPa", "material_tensile_z"),
        (tr!("ui.gendesign.make.custom_nu"), &mut draft.nu, "", "material_nu"),
        (tr!("ui.gendesign.make.custom_density"), &mut draft.density, " kg/m³", "material_density"),
    ] {
        ui.horizontal(|ui| {
            ui.label(label);
            // Validation belongs to the shared material model, including coupled stiffness
            // constraints. Keep invalid edits visible so the user can correct them.
            let r = crate::ui_kit::number_field(ui, value, f64::MIN..=f64::MAX, 0.01, suffix);
            handle(name, &r);
        });
    }
    let dirty = draft != applied;
    ui.horizontal(|ui| {
        if button(ui, "material_apply", tr!("ui.gendesign.make.custom_apply"), dirty) {
            run(app, "study.generation_options", json!({"material":draft.material(setup.material.safety_factor)}));
        }
        if button(ui, "material_discard", tr!("ui.gendesign.make.custom_discard"), dirty) {
            draft = applied;
        }
    });
    let pending = draft != MaterialDraft::from_material(&setup.material);
    if pending {
        help(ui, tr!("ui.gendesign.make.custom_unapplied"));
    }
    ui.ctx().data_mut(|d| d.insert_temp(key, (setup.material.clone(), draft)));
    pending
}

fn chord(setup: &GenerationSetup) -> f64 {
    setup.capture_chord_mm.unwrap_or(CHORD_MM)
}

fn job_state(app: &SolveApp, job: &str) -> Option<String> {
    let from_status = app.session.study.job_status.as_ref().filter(|v| v["job_id"] == job).and_then(|v| v["state"].as_str());
    let from_list = || app.session.study.generation_jobs.iter().find(|j| j["job_id"] == job).and_then(|j| j["state"].as_str());
    from_status.or_else(from_list).map(str::to_owned)
}

fn job_error(app: &SolveApp, job: &str) -> Option<String> {
    let from_status = app.session.study.job_status.as_ref().filter(|v| v["job_id"] == job).and_then(|v| v["error"].as_str());
    let from_list = || app.session.study.generation_jobs.iter().find(|j| j["job_id"] == job).and_then(|j| j["error"].as_str());
    from_status.or_else(from_list).map(str::to_owned)
}

/// The capture is current for a generation: same study and geometry, captured by this panel
/// at the setup's chord.
fn capture_current(app: &SolveApp, ctx: &egui::Context, chord: f64) -> bool {
    let Some(r) = &app.session.study.revision else { return false };
    let ours = ctx.data_mut(|d| d.get_temp::<(String, u64)>(egui::Id::unique("gendesign_generation_capture")));
    app.session.doc.gendesign_study.as_ref() == Some(&r.study)
        && solidcraft_engine::study::fingerprint(&app.session).ok().as_deref() == Some(&r.geometry_fingerprint)
        && ours.is_some_and(|(id, c)| id == r.revision_id && c == chord.to_bits())
}

pub(super) fn tick(app: &mut SolveApp, ctx: &egui::Context) {
    let study = app.session.doc.gendesign_study.clone();
    let now = ctx.input(|i| i.time);
    // Generate: the capture this panel asked for has arrived.
    if app.session.study.generate_after_capture && !app.session.study.pending.values().any(|p| p.operation == "capture") {
        app.session.study.generate_after_capture = false;
        if let Some(r) = app.session.study.revision.clone()
            && let Some(g) = study.as_ref().and_then(|s| s.generation.clone())
            && app.session.doc.gendesign_study.as_ref() == Some(&r.study)
        {
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("gendesign_generation_capture"), (r.revision_id.clone(), chord(&g).to_bits())));
            let threads = ctx.data_mut(|d| d.get_temp::<u32>(egui::Id::unique("gendesign_threads"))).unwrap_or(8);
            let hours = ctx.data_mut(|d| d.get_temp::<f64>(egui::Id::unique("gendesign_hours"))).unwrap_or(2.0);
            run(app, "study.generate", json!({"limits": limits(threads, hours)}));
        }
    }
    let Some(job) = app.session.study.generation_job.clone() else {
        return;
    };
    let state = job_state(app, &job);
    let terminal = state.as_deref().is_some_and(|s| TERMINAL.contains(&s));
    let waiting = |app: &SolveApp, op: &str| app.session.study.pending.values().any(|p| p.operation == op);
    let key = egui::Id::unique(("gendesign_progress_at", &job));
    let last = ctx.data_mut(|d| d.get_temp::<f64>(key)).unwrap_or(-10.0);
    let progress_job = app.session.study.generation_progress.as_ref().and_then(|p| p["job"]["job_id"].as_str()).map(str::to_owned);
    let final_progress = terminal
        && (progress_job.as_deref() != Some(&job)
            || app.session.study.generation_progress.as_ref().is_some_and(|p| p["job"]["state"].as_str() != state.as_deref()));
    if (!terminal && now - last > 1.0 || final_progress && now - last > 1.0)
        && !waiting(app, "generation_progress")
        && app.session.study.pending.len() < 4
    {
        ctx.data_mut(|d| d.insert_temp(key, now));
        run(app, "study.generation_progress", json!({"job_id": job}));
    }
    // A finished job's outcome is fetched once.
    let asked = egui::Id::unique(("gendesign_results_asked", &job));
    if state.as_deref() == Some("completed")
        && !app.session.study.outcomes.contains_key(&job)
        && !ctx.data_mut(|d| d.get_temp::<bool>(asked)).unwrap_or(false)
        && !waiting(app, "results")
    {
        ctx.data_mut(|d| d.insert_temp(asked, true));
        run(app, "study.results", json!({"job_id": job}));
    }
    // Completed jobs from the list (after Refresh or a restart) get their outcomes, one at a time.
    if app.session.study.pending.is_empty()
        && let Some(other) = app
            .session
            .study
            .generation_jobs
            .iter()
            .filter(|j| j["state"] == "completed")
            .filter_map(|j| j["job_id"].as_str())
            .find(|j| {
                !app.session.study.outcomes.contains_key(*j)
                    && !ctx.data_mut(|d| d.get_temp::<bool>(egui::Id::unique(("gendesign_results_asked", *j)))).unwrap_or(false)
            })
            .map(str::to_owned)
    {
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("gendesign_results_asked", &other)), true));
        run(app, "study.results", json!({"job_id": other}));
    }
    if !terminal {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

fn limits(threads: u32, hours: f64) -> Value {
    json!({"threads": threads, "wall_s": (hours * 3600.0).round().clamp(60.0, 7.0 * 86400.0) as u64,
        "virtual_bytes": 16u64 * 1024 * 1024 * 1024, "file_bytes": 1024u64 * 1024 * 1024})
}

/// Error codes in plain words; the code stays at the end for reference.
pub(super) fn plain_error(e: &str) -> String {
    let (code, rest) = e.split_once(':').map(|(c, r)| (c.trim(), r.trim())).unwrap_or((e.trim(), ""));
    let id = match code {
        "GENERATION_NO_PART" => "ui.gendesign.make.err_no_part",
        "GENERATION_STOPPED" => "ui.gendesign.make.err_stopped",
        "GENERATION_RESUME_IDENTITY_MISMATCH" => "ui.gendesign.make.err_resume_identity",
        "GENERATION_RESUME_UNAVAILABLE" => "ui.gendesign.make.err_resume_unavailable",
        "CAPTURE_STALE" => "ui.gendesign.make.err_capture_stale",
        "SERVICE_UNAVAILABLE" => "ui.gendesign.make.err_service",
        "REGION_EMPTY" => "ui.gendesign.make.err_region_empty",
        "PRESERVE_OBSTACLE_OVERLAP" => "ui.gendesign.make.err_overlap",
        "MESH_BODY_NOT_CLOSED_SOLID" => "ui.gendesign.make.err_not_closed",
        "REGION_TESSELLATION_TOO_COARSE" => "ui.gendesign.make.err_coarse",
        _ => "",
    };
    if id.is_empty() {
        return if rest.is_empty() { code.replace('_', " ").to_lowercase() } else { format!("{rest} ({code})") };
    }
    if rest.is_empty() { format!("{} ({code})", tr(id)) } else { format!("{} {rest} ({code})", tr(id)) }
}

/// A report warning in plain words: a headline, and the details as written.
fn plain_warning(w: &str) -> (&'static str, String, bool) {
    let (code, rest) = w.split_once(':').map(|(c, r)| (c.trim(), r.trim().to_owned())).unwrap_or((w.trim(), String::new()));
    let (id, print) = match code {
        "PRINT_OVERHANGS" => ("ui.gendesign.make.warn_overhangs", true),
        "PRINT_THIN_WALLS" => ("ui.gendesign.make.warn_thin", true),
        "PRINT_HORIZONTAL_HOLE" => ("ui.gendesign.make.warn_hole", true),
        "PRINT_SMALL_BED_CONTACT" | "SMALL_BED_CONTACT" => ("ui.gendesign.make.warn_bed", true),
        "PRINT_OUTSIDE_BUILD_VOLUME" => ("ui.gendesign.make.warn_volume", true),
        "PRINT_NOT_ON_BED" => ("ui.gendesign.make.warn_not_on_bed", true),
        "THIN_MEMBERS" => ("ui.gendesign.make.warn_thin_members", true),
        "STRENGTH" => ("ui.gendesign.make.warn_strength", false),
        "OPTIMIZER_STOPPED_AT_MAX_ITERATIONS" => ("ui.gendesign.make.warn_max_iterations", false),
        "CUDA_CPU_FALLBACK" => ("ui.gendesign.make.warn_cuda_fallback", false),
        "GENERATION_RESUMED" => ("ui.gendesign.make.warn_resumed", false),
        _ => ("", false),
    };
    (id, if id.is_empty() { w.to_owned() } else { rest }, print)
}

fn role_label(role: Option<BodyRole>) -> &'static str {
    match role {
        Some(BodyRole::DesignSpace) => tr!("ui.gendesign.make.role_design"),
        Some(BodyRole::Preserve) => tr!("ui.gendesign.make.role_keep"),
        Some(BodyRole::Obstacle) => tr!("ui.gendesign.make.role_keepout"),
        None => tr!("ui.gendesign.make.role_none"),
    }
}

fn vec_text(v: &[f64; 3]) -> String {
    format!("({}, {}, {})", trim(v[0]), trim(v[1]), trim(v[2]))
}
fn trim(x: f64) -> String {
    let s = format!("{x:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// Explanations in the theme's dimmed text, at the normal size so they stay readable.
fn help(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.label(egui::RichText::new(text).color(solidcraft_theme::Tokens::get().text_dim))
}

fn step(ui: &mut egui::Ui, n: u32, title: &str) {
    ui.add_space(6.0);
    ui.strong(format!("{n}. {title}"));
}

pub(super) fn panel(app: &mut SolveApp, ui: &mut egui::Ui, study: &Study) {
    let tokens = solidcraft_theme::Tokens::get();
    let setup = study.generation.clone().unwrap_or_else(|| GenerationSetup::new(None));
    ui.heading(tr!("ui.gendesign.make.title"));
    ui.label(tr!("ui.gendesign.make.intro"));
    let bodies: Vec<String> = app.session.world_state().map(|s| s.bodies.iter().map(|b| b.name.clone()).collect()).unwrap_or_default();

    // 1. Bodies.
    step(ui, 1, tr!("ui.gendesign.make.bodies"));
    ui.label(tr!("ui.gendesign.make.bodies_help"));
    ui.horizontal_wrapped(|ui| {
        // Keep each short role label intact; wrap between controls when the row is full.
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        for (name, label, role) in [
            ("role_design", "ui.gendesign.make.role_design", "design_space"),
            ("role_keep", "ui.gendesign.make.role_keep", "preserve"),
            ("role_keepout", "ui.gendesign.make.role_keepout", "obstacle"),
            ("role_none", "ui.gendesign.make.role_none", "none"),
        ] {
            if button(ui, name, tr(label), !app.session.selection.is_empty()) {
                run(app, "study.generation_body_role", json!({"role": role}));
            }
        }
    });
    help(ui, tr!("ui.gendesign.make.roles_meaning"));
    for name in &bodies {
        let role = setup.role_of(name);
        let color = if role.is_some() { tokens.text } else { tokens.text_dim };
        ui.colored_label(color, format!("{name}: {}", role_label(role)));
    }
    for b in setup.bodies.iter().filter(|b| b.box_mm.is_some()) {
        if let Some([lo, hi]) = b.box_mm {
            ui.label(format!("{} ({} {} – {}): {}", b.body, tr!("ui.gendesign.make.box"), vec_text(&lo), vec_text(&hi), role_label(Some(b.role))));
        }
    }

    // 2. Faces.
    step(ui, 2, tr!("ui.gendesign.make.faces"));
    ui.label(tr!("ui.gendesign.make.faces_help"));
    let faces_selected = app.session.selection.iter().any(|s| matches!(s, solidcraft_engine::Sel::Face { .. }));
    let dofs_key = egui::Id::unique(("gendesign_dofs", &study.study_id));
    let mut dofs = ui.ctx().data_mut(|d| d.get_temp::<[bool; 3]>(dofs_key)).unwrap_or([true; 3]);
    ui.horizontal_wrapped(|ui| {
        let dof_text: String = ["x", "y", "z"].iter().zip(dofs).filter(|(_, on)| *on).map(|(a, _)| *a).collect();
        if button(ui, "support", tr!("ui.gendesign.make.support"), faces_selected && !dof_text.is_empty()) {
            run(app, "study.generation_face", json!({"use": "support", "dofs": dof_text}));
        }
        if button(ui, "interface", tr!("ui.gendesign.make.interface"), faces_selected) {
            run(app, "study.generation_face", json!({"use": "interface"}));
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr!("ui.gendesign.make.held"));
        for (i, axis) in ["X", "Y", "Z"].iter().enumerate() {
            crate::ui_kit::checkbox(ui, axis, &mut dofs[i]);
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(dofs_key, dofs));
    help(ui, tr!("ui.gendesign.make.faces_meaning"));
    for f in &setup.faces {
        let mut uses = Vec::new();
        if let Some(sp) = setup.supports.iter().find(|s| s.region == f.name) {
            uses.push(format!("{} {}", tr!("ui.gendesign.make.use_support"), sp.dofs.to_uppercase()));
        }
        if setup.interfaces.contains(&f.name) {
            uses.push(tr!("ui.gendesign.make.use_exact").to_owned());
        }
        for c in &setup.load_cases {
            if c.loads.iter().any(|l| l.region == f.name) {
                uses.push(format!("{} {}", tr!("ui.gendesign.make.use_load"), c.name));
            }
        }
        if uses.is_empty() {
            uses.push(tr!("ui.gendesign.make.use_none").to_owned());
        }
        ui.horizontal_wrapped(|ui| {
            let kind = if f.selector.get("cylinder").is_some() { tr!("ui.gendesign.make.kind_round") } else { tr!("ui.gendesign.make.kind_flat") };
            ui.label(format!("{} ({kind}, {}): {}", f.name, f.body.as_deref().unwrap_or("*"), uses.join(", ")));
            if crate::ui_kit::button(ui, tr!("ui.gendesign.make.remove"), crate::ui_kit::Button::Small).clicked() {
                run(app, "study.generation_remove", json!({"face": f.name}));
            }
        });
    }

    // 3. Load cases.
    step(ui, 3, tr!("ui.gendesign.make.loads"));
    ui.label(tr!("ui.gendesign.make.loads_help"));
    let case_key = egui::Id::unique(("gendesign_case", &study.study_id));
    let new_case_key = egui::Id::unique(("gendesign_new_case", &study.study_id));
    let mut case = ui.ctx().data_mut(|d| d.get_temp::<String>(case_key)).unwrap_or_default();
    if !setup.load_cases.iter().any(|c| c.name == case) {
        case = setup.load_cases.first().map(|c| c.name.clone()).unwrap_or_default();
    }
    let mut new_case = ui.ctx().data_mut(|d| d.get_temp::<String>(new_case_key)).unwrap_or_default();
    // The name field takes the panel's width, so the button goes on the next line.
    crate::ui_kit::text_field(ui, &mut new_case, tr!("ui.gendesign.make.case_name"));
    if button(ui, "add_case", tr!("ui.gendesign.make.add_case"), !new_case.trim().is_empty())
        && run(app, "study.generation_case", json!({"name": new_case.trim()}))
    {
        case = new_case.trim().to_owned();
        new_case.clear();
    }
    if !setup.load_cases.is_empty() {
        let shown = if case.is_empty() { tr!("ui.gendesign.make.choose_case").to_owned() } else { case.clone() };
        ui.horizontal_wrapped(|ui| {
            ui.label(tr!("ui.gendesign.make.case"));
            crate::ui_kit::compact_dropdown_menu(ui, "gendesign_case_menu", &shown, |ui| {
                for c in &setup.load_cases {
                    if crate::ui_kit::list_picker(ui, &c.name, &c.name, case == c.name).clicked() {
                        case = c.name.clone();
                    }
                }
            });
            if let Some(c) = setup.load_cases.iter().find(|c| c.name == case) {
                let mut w = c.weight;
                ui.label(tr!("ui.gendesign.make.weight"));
                if crate::ui_kit::number_field(ui, &mut w, 0.0..=100.0, 0.05, "").changed() {
                    run(app, "study.generation_case", json!({"name": case, "weight": w}));
                }
                if crate::ui_kit::button(ui, tr!("ui.gendesign.make.remove_case"), crate::ui_kit::Button::Small).clicked() {
                    run(app, "study.generation_case", json!({"name": case, "remove": true}));
                }
            }
        });
        help(ui, tr!("ui.gendesign.make.weight_help"));
    }
    let force_key = egui::Id::unique(("gendesign_force", &study.study_id));
    let at_key = egui::Id::unique(("gendesign_at", &study.study_id));
    let moment_key = egui::Id::unique(("gendesign_moment", &study.study_id));
    let use_at_key = egui::Id::unique(("gendesign_use_at", &study.study_id));
    let mut force = ui.ctx().data_mut(|d| d.get_temp::<[f64; 3]>(force_key)).unwrap_or([0.0; 3]);
    let mut at = ui.ctx().data_mut(|d| d.get_temp::<[f64; 3]>(at_key)).unwrap_or([0.0; 3]);
    let mut moment = ui.ctx().data_mut(|d| d.get_temp::<[f64; 3]>(moment_key)).unwrap_or([0.0; 3]);
    let mut use_at = ui.ctx().data_mut(|d| d.get_temp::<bool>(use_at_key)).unwrap_or(false);
    ui.horizontal_wrapped(|ui| {
        ui.label(tr!("ui.gendesign.make.force"));
        for v in &mut force {
            crate::ui_kit::number_field(ui, v, -1e6..=1e6, 0.5, " N");
        }
    });
    crate::ui_kit::checkbox(ui, tr!("ui.gendesign.make.use_at"), &mut use_at);
    if use_at {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr!("ui.gendesign.make.at"));
            for v in &mut at {
                crate::ui_kit::number_field(ui, v, -1e5..=1e5, 0.5, " mm");
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(tr!("ui.gendesign.make.moment"));
        for v in &mut moment {
            crate::ui_kit::number_field(ui, v, -1e5..=1e5, 0.01, " N·m");
        }
    });
    let nonzero = |v: &[f64; 3]| v.iter().any(|x| *x != 0.0);
    if button(ui, "add_load", tr!("ui.gendesign.make.add_load"), faces_selected && (nonzero(&force) || nonzero(&moment))) {
        let mut p = json!({"use": "load", "case": if case.is_empty() { Value::Null } else { json!(case) }});
        if nonzero(&force) {
            p["force_n"] = json!(force);
            if use_at {
                p["at_mm"] = json!(at);
            }
        }
        if nonzero(&moment) {
            p["moment_nm"] = json!(moment);
        }
        run(app, "study.generation_face", p);
    }
    for c in &setup.load_cases {
        ui.label(format!("{} ({} {}):", c.name, tr!("ui.gendesign.make.weight"), trim(c.weight)));
        if c.loads.is_empty() {
            ui.colored_label(tokens.warning, tr!("ui.gendesign.make.case_empty"));
        }
        for (i, l) in c.loads.iter().enumerate() {
            let mut text = Vec::new();
            if let Some(f) = l.force_n {
                text.push(format!("{} {} N", tr!("ui.gendesign.make.force_word"), vec_text(&f)));
            }
            if let Some(a) = l.at_mm {
                text.push(format!("{} {} mm", tr!("ui.gendesign.make.at_word"), vec_text(&a)));
            }
            if let Some(m) = l.moment_nm {
                text.push(format!("{} {} N·m", tr!("ui.gendesign.make.moment_word"), vec_text(&m)));
            }
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("  {} {}: {}", tr!("ui.gendesign.make.on"), l.region, text.join(", ")));
                if crate::ui_kit::button(ui, tr!("ui.gendesign.make.remove"), crate::ui_kit::Button::Small).clicked() {
                    run(app, "study.generation_remove", json!({"case": c.name, "load": i}));
                }
            });
        }
    }
    ui.ctx().data_mut(|d| {
        d.insert_temp(case_key, case);
        d.insert_temp(new_case_key, new_case);
        d.insert_temp(force_key, force);
        d.insert_temp(at_key, at);
        d.insert_temp(moment_key, moment);
        d.insert_temp(use_at_key, use_at);
    });

    // 4. Print and strength.
    step(ui, 4, tr!("ui.gendesign.make.print"));
    ui.horizontal_wrapped(|ui| {
        ui.label(tr!("ui.gendesign.make.up"));
        let mut up = setup.orientation.up.clone();
        crate::ui_kit::compact_dropdown_menu(ui, "gendesign_up_menu", &up.clone(), |ui| {
            for axis in ["+X", "-X", "+Y", "-Y", "+Z", "-Z"] {
                if crate::ui_kit::list_picker(ui, axis, axis, up == axis).clicked() {
                    up = axis.into();
                }
            }
        });
        if up != setup.orientation.up {
            run(app, "study.generation_options", json!({"up": up}));
        }
    });
    help(ui, tr!("ui.gendesign.make.up_help"));
    if let Some(r) = &setup.orientation.rationale {
        ui.small(r);
    }
    let material_pending = material_editor(app, ui, study, &setup);
    let mut sf = setup.target_sf.or(setup.material.safety_factor).unwrap_or(4.0);
    let mut vf = setup.volume_fraction;
    let mut voxel = setup.voxel_mm;
    let mut strengthen = setup.auto_strengthen.unwrap_or(true);
    let mut changed = json!({});
    ui.horizontal(|ui| {
        ui.label(tr!("ui.gendesign.make.sf"));
        if crate::ui_kit::number_field(ui, &mut sf, 1.0..=10.0, 0.1, "").changed() {
            changed["safety_factor"] = json!(sf);
        }
    });
    if crate::ui_kit::checkbox(ui, tr!("ui.gendesign.make.strengthen"), &mut strengthen).changed() {
        changed["auto_strengthen"] = json!(strengthen);
    }
    ui.horizontal(|ui| {
        ui.label(tr!("ui.gendesign.make.amount"));
        if crate::ui_kit::number_field(ui, &mut vf, 0.01..=1.0, 0.005, "").changed() {
            changed["volume_fraction"] = json!(vf);
        }
    });
    help(ui, tr!("ui.gendesign.make.amount_help"));
    ui.horizontal(|ui| {
        ui.label(tr!("ui.gendesign.make.detail"));
        if crate::ui_kit::number_field(ui, &mut voxel, 0.1..=10.0, 0.05, " mm").changed() {
            changed["voxel_mm"] = json!(voxel);
        }
    });
    help(ui, tr!("ui.gendesign.make.detail_help"));
    let current_solver = match setup.settings.get("solver") {
        None | Some(Value::Null) => "auto",
        Some(Value::String(value)) => value,
        Some(_) => "invalid",
    };
    let mut solver = current_solver.to_owned();
    let solver_label = |value: &str| match value {
        "auto" => tr!("ui.gendesign.make.solver_auto"),
        "jacobi" => tr!("ui.gendesign.make.solver_jacobi"),
        "gmg" => tr!("ui.gendesign.make.solver_gmg"),
        "cuda" => tr!("ui.gendesign.make.solver_cuda"),
        _ => tr!("ui.gendesign.make.solver_custom"),
    };
    crate::ui_kit::row(ui, tr!("ui.gendesign.make.solver"), |ui| {
        let menu = crate::ui_kit::dropdown_menu(ui, "gendesign_solver_menu", solver_label(current_solver), |ui| {
            for value in ["auto", "jacobi", "gmg", "cuda"] {
                let option = crate::ui_kit::list_picker(ui, value, solver_label(value), solver == value);
                handle(&format!("solver_{value}"), &option);
                if option.clicked() {
                    solver = value.into();
                }
            }
        });
        handle("solver", &menu);
    });
    help(ui, tr!("ui.gendesign.make.solver_help"));
    if solver != current_solver {
        changed["settings"] = json!({"solver": if solver == "auto" { Value::Null } else { json!(solver) }});
    }
    if changed.as_object().is_some_and(|m| !m.is_empty()) {
        run(app, "study.generation_options", changed);
    }
    crate::ui_kit::section(ui, "gendesign_make_advanced", tr!("ui.gendesign.make.advanced"), false, |ui| {
        let threads_key = egui::Id::unique("gendesign_threads");
        let hours_key = egui::Id::unique("gendesign_hours");
        let mut threads = ui.ctx().data_mut(|d| d.get_temp::<u32>(threads_key)).unwrap_or(8);
        let mut hours = ui.ctx().data_mut(|d| d.get_temp::<f64>(hours_key)).unwrap_or(2.0);
        ui.horizontal(|ui| {
            ui.label(tr!("ui.gendesign.make.threads"));
            crate::ui_kit::number_field(ui, &mut threads, 1..=64, 1.0, "");
        });
        ui.horizontal(|ui| {
            ui.label(tr!("ui.gendesign.make.hours"));
            crate::ui_kit::number_field(ui, &mut hours, 0.05..=168.0, 0.1, " h");
        });
        ui.ctx().data_mut(|d| {
            d.insert_temp(threads_key, threads);
            d.insert_temp(hours_key, hours);
        });
        ui.label(tr!("ui.gendesign.make.spec_help"));
        let spec_key = egui::Id::unique(("gendesign_spec_path", &study.study_id));
        let mut spec = ui.ctx().data_mut(|d| d.get_temp::<String>(spec_key)).unwrap_or_default();
        crate::ui_kit::text_field(ui, &mut spec, tr!("ui.gendesign.make.spec_path"));
        if button(ui, "from_spec", tr!("ui.gendesign.make.from_spec"), !spec.trim().is_empty()) {
            run(app, "study.generation_from_spec", json!({"path": spec.trim()}));
        }
        ui.ctx().data_mut(|d| d.insert_temp(spec_key, spec));
        if !setup.settings.is_empty() {
            ui.small(format!("{}: {}", tr!("ui.gendesign.make.settings"), setup.settings.keys().cloned().collect::<Vec<_>>().join(", ")));
        }
    });

    // 5. Generate.
    step(ui, 5, tr!("ui.gendesign.make.generate_step"));
    let checks = [
        (setup.bodies.iter().any(|b| b.role == BodyRole::DesignSpace), "ui.gendesign.make.need_design"),
        (setup.bodies.iter().any(|b| b.role == BodyRole::Preserve), "ui.gendesign.make.need_keep"),
        (!setup.supports.is_empty(), "ui.gendesign.make.need_support"),
        (!setup.load_cases.is_empty() && setup.load_cases.iter().all(|c| !c.loads.is_empty()), "ui.gendesign.make.need_load"),
    ];
    for (ok, id) in checks {
        if !ok {
            ui.colored_label(tokens.warning, tr(id));
        }
    }
    let ready = checks.iter().all(|(ok, _)| *ok);
    let job = app.session.study.generation_job.clone();
    let state = job.as_deref().and_then(|j| job_state(app, j));
    let running = job.is_some() && state.as_deref().is_none_or(|s| !TERMINAL.contains(&s));
    let busy = app.session.study.generate_after_capture
        || app.session.study.pending.values().any(|p| matches!(p.operation.as_str(), "capture" | "generation_submit"));
    let r = ui
        .add_enabled_ui(ready && !running && !busy && !material_pending, |ui| {
            crate::ui_kit::button(ui, tr!("ui.gendesign.make.generate"), crate::ui_kit::Button::Primary)
        })
        .inner;
    handle("generate", &r);
    if r.clicked() {
        let c = chord(&setup);
        let threads = ui.ctx().data_mut(|d| d.get_temp::<u32>(egui::Id::unique("gendesign_threads"))).unwrap_or(8);
        let hours = ui.ctx().data_mut(|d| d.get_temp::<f64>(egui::Id::unique("gendesign_hours"))).unwrap_or(2.0);
        if capture_current(app, ui.ctx(), c) {
            run(app, "study.generate", json!({"limits": limits(threads, hours)}));
        } else if run(app, "study.capture", json!({"tessellation_tolerance_mm": c})) {
            app.session.study.generate_after_capture = true;
        }
    }
    if busy {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(tr!("ui.gendesign.make.starting"));
        });
    }
    if let Some(job) = job.clone() {
        progress(app, ui, &job, state.as_deref());
    }

    // 6. Outcomes.
    step(ui, 6, tr!("ui.gendesign.make.outcomes"));
    if button(ui, "refresh", tr!("ui.gendesign.make.refresh"), true) {
        run(app, "study.status", json!({"operation": "jobs"}));
    }
    outcomes(app, ui);
    if setup.material.datasheet.is_some() {
        help(ui, tr!("ui.gendesign.make.custom_qualification"));
    } else {
        help(ui, tr!("ui.gendesign.make.qualification"));
    }
}

fn progress(app: &mut SolveApp, ui: &mut egui::Ui, job: &str, state: Option<&str>) {
    let tokens = solidcraft_theme::Tokens::get();
    let p = app.session.study.generation_progress.clone().filter(|p| p["job"]["job_id"] == job);
    let row = p.as_ref().map(|p| p["progress"].clone()).unwrap_or(Value::Null);
    let state_word = match state {
        Some("queued") => tr!("ui.gendesign.make.state_queued"),
        Some("running") => tr!("ui.gendesign.make.state_running"),
        Some("completed") => tr!("ui.gendesign.make.state_completed"),
        Some("cancelled") => tr!("ui.gendesign.make.state_cancelled"),
        Some("failed") => tr!("ui.gendesign.make.state_failed"),
        Some("interrupted") => tr!("ui.gendesign.make.state_interrupted"),
        _ => tr!("ui.gendesign.make.state_unknown"),
    };
    ui.label(format!("{}: {state_word}", tr!("ui.gendesign.make.run")));
    if let (Some(it), Some(max)) = (row["iteration"].as_u64(), row["max_iterations"].as_u64()) {
        let attempt = row["attempt"].as_u64().unwrap_or(0) + 1;
        ui.label(format!(
            "{} {} / {} ({} {attempt}, {} {:.3})",
            tr!("ui.gendesign.make.step_word"),
            it + 1,
            max,
            tr!("ui.gendesign.make.try_word"),
            tr!("ui.gendesign.make.amount_now"),
            row["volume_fraction"].as_f64().unwrap_or(f64::NAN)
        ));
        let fraction = if state == Some("completed") { 1.0 } else { (it + 1) as f32 / max.max(1) as f32 };
        crate::ui_kit::progress(ui, "gendesign_progress", fraction);
        if state == Some("running") {
            help(ui, tr!("ui.gendesign.make.finish_note"));
        }
    }
    if let Some(history) = p.as_ref().and_then(|p| p["objective_history"].as_array()).filter(|h| h.len() > 1) {
        let mut values: Vec<f64> = history.iter().filter_map(|r| r[2].as_f64()).filter(|v| v.is_finite()).collect();
        // The objective falls by orders of magnitude in the first steps and then
        // settles; a log scale keeps the settling part visible.
        if values.iter().all(|v| *v > 0.0) {
            values.iter_mut().for_each(|v| *v = v.ln());
        }
        if values.len() > 1 {
            help(ui, tr!("ui.gendesign.make.graph"));
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(60.0), 48.0), egui::Sense::hover());
            let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let span = (hi - lo).max(1e-30);
            let n = values.len() - 1;
            let points: Vec<egui::Pos2> = values
                .iter()
                .enumerate()
                .map(|(i, v)| egui::pos2(rect.left() + rect.width() * i as f32 / n as f32, rect.bottom() - rect.height() * ((v - lo) / span) as f32))
                .collect();
            ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(1.0, tokens.border), egui::StrokeKind::Inside);
            ui.painter().add(egui::Shape::line(points, egui::Stroke::new(1.5, tokens.accent)));
        }
    }
    if let Some(n) = p.as_ref().and_then(|p| p["previews"].as_array()).map(Vec::len).filter(|n| *n > 0) {
        let dir = p.as_ref().and_then(|p| p["work_dir"].as_str()).unwrap_or_default();
        // The count only; where they are (a service folder) is in the hover text.
        ui.small(format!("{}: {n}", tr!("ui.gendesign.make.previews"))).backing_on_hover_text(format!(
            "{}\n{} {dir}/previews",
            tr!("ui.gendesign.make.previews_help"),
            tr!("ui.gendesign.make.previews_where")
        ));
    }
    if let Some(e) = job_error(app, job)
        && state.is_some_and(|s| s != "completed")
    {
        ui.colored_label(tokens.error, plain_error(&e));
    }
    let resumable =
        state.is_some_and(|s| matches!(s, "cancelled" | "interrupted" | "failed")) && p.as_ref().is_some_and(|p| p["checkpoint"].is_object());
    ui.horizontal(|ui| {
        if button(ui, "cancel", tr!("ui.gendesign.make.cancel"), state.is_some_and(|s| matches!(s, "queued" | "running"))) {
            run(app, "study.cancel", json!({"job_id": job}));
        }
        if button(ui, "resume", tr!("ui.gendesign.make.resume"), resumable) {
            app.session.study.generation_job = Some(job.to_owned());
            if run(app, "study.generation_resume", json!({"job_id": job})) {
                app.session.study.job = Some(job.to_owned());
            }
        }
    });
    if state == Some("cancelled") && resumable {
        help(ui, tr!("ui.gendesign.make.resume_help"));
    }
}

fn outcomes(app: &mut SolveApp, ui: &mut egui::Ui) {
    let tokens = solidcraft_theme::Tokens::get();
    let mut jobs: Vec<String> = app.session.study.generation_jobs.iter().filter_map(|j| j["job_id"].as_str().map(str::to_owned)).collect();
    for j in app.session.study.outcomes.keys().chain(app.session.study.generation_job.iter()) {
        if !jobs.contains(j) {
            jobs.push(j.clone());
        }
    }
    if jobs.is_empty() {
        ui.label(tr!("ui.gendesign.make.no_outcomes"));
        return;
    }
    for (n, job) in jobs.iter().enumerate().rev() {
        let state = job_state(app, job);
        ui.separator();
        let Some((c, _)) = app.session.study.outcomes.get(job).cloned() else {
            let word = match state.as_deref() {
                Some("failed") => tr!("ui.gendesign.make.state_failed"),
                Some("cancelled") => tr!("ui.gendesign.make.state_cancelled"),
                Some("completed") => tr!("ui.gendesign.make.loading"),
                _ => tr!("ui.gendesign.make.state_running"),
            };
            ui.label(format!("{} {}: {word}", tr!("ui.gendesign.make.outcome"), n + 1));
            if let Some(e) = job_error(app, job).filter(|_| state.as_deref() != Some("completed")) {
                ui.colored_label(tokens.error, plain_error(&e));
            }
            continue;
        };
        let Some(g) = c.generation.as_ref() else { continue };
        let mass = g.mass_g.map(|m| format!("{m:.1} g")).unwrap_or_else(|| "? g".into());
        ui.strong(format!("{} {}: {mass}", tr!("ui.gendesign.make.outcome"), n + 1));
        let sf = g.sf_achieved.map(|s| format!("{s:.1}")).unwrap_or_else(|| "?".into());
        let (color, verdict) = match g.strength_verdict.as_str() {
            "pass" => (tokens.agent_ok, tr!("ui.gendesign.make.strong_enough")),
            "fail" => (tokens.error, tr!("ui.gendesign.make.too_weak")),
            _ => (tokens.warning, tr!("ui.gendesign.make.not_checked")),
        };
        ui.colored_label(color, format!("{verdict}: SF {sf} ({} {})", tr!("ui.gendesign.make.target"), trim(g.target_sf)));
        if let Some(gov) = &g.governing {
            let at = gov.part_mm.map(|p| format!(" {} {} mm", tr!("ui.gendesign.make.at_word"), vec_text(&p))).unwrap_or_default();
            let sup = gov.supports.as_deref().map(|s| format!(", {} {s}", tr!("ui.gendesign.make.held_by"))).unwrap_or_default();
            ui.label(format!("{}: {} {}{sup}{at}", tr!("ui.gendesign.make.weakest"), tr!("ui.gendesign.make.in_case"), gov.case));
        }
        if let Some((i, d)) = g.max_displacement_mm.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)) {
            let case = g.case_names.get(i).cloned().unwrap_or_default();
            ui.label(format!("{}: {d:.3} mm ({case})", tr!("ui.gendesign.make.bend")));
        }
        if let Some(h) = g.print_time_h {
            ui.label(format!(
                "{}: {:.1} h, {} {:.3}, {} {}",
                tr!("ui.gendesign.make.print_time"),
                h,
                tr!("ui.gendesign.make.amount_now"),
                g.volume_fraction,
                tr!("ui.gendesign.make.steps"),
                g.iterations
            ));
        }
        let mut other = Vec::new();
        for w in &g.warnings {
            let (id, detail, print) = plain_warning(w);
            if id.is_empty() {
                other.push(detail);
                continue;
            }
            ui.colored_label(if print { tokens.warning } else { tokens.text_dim }, tr(id)).backing_on_hover_text(detail);
        }
        if !other.is_empty() {
            crate::ui_kit::section(ui, ("gendesign_notes", job.as_str()), tr!("ui.gendesign.make.notes"), false, |ui| {
                for w in &other {
                    ui.small(w);
                }
            });
        }
        if button(ui, &format!("use:{}", n + 1), tr!("ui.gendesign.make.use"), true) {
            run(app, "study.import_candidate", json!({"job_id": job}));
        }
        help(ui, tr!("ui.gendesign.make.use_help"));
    }
}

#[cfg(test)]
mod material_tests {
    use super::*;

    #[test]
    fn custom_editor_displays_mpa_and_preserves_inline_material_values() {
        let material: GenerationMaterial = serde_json::from_value(json!({"datasheet": {
            "label":"PETG test batch", "e_xy_pa":1800000000.0, "e_z_pa":1200000000.0,
            "tensile_xy_pa":48000000.0, "tensile_z_pa":18000000.0,
            "nu":0.32, "density_kg_m3":1270.0
        }, "safety_factor":3.0}))
        .unwrap();
        let mut draft = MaterialDraft::from_material(&material);
        assert_eq!(draft.e_xy_mpa, 1800.0);
        assert_eq!(draft.e_z_mpa, 1200.0);
        assert_eq!(draft.tensile_xy_mpa, 48.0);
        assert_eq!(draft.tensile_z_mpa, 18.0);
        assert_eq!(draft.label, "PETG test batch");
        let roundtrip: GenerationMaterial = serde_json::from_value(draft.material(material.safety_factor)).unwrap();
        assert_eq!(roundtrip, material);
        draft.e_z_mpa = 950.0;
        assert_eq!(draft.material(material.safety_factor)["datasheet"]["e_z_pa"], 950000000.0);
    }
}
