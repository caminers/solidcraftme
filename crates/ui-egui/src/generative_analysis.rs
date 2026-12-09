//! Thin native numerical-analysis controls; verification and files stay off the window thread.
use crate::SolveApp;
use serde_json::json;
use solidcraft_ui_text::tr;
fn run(app: &mut SolveApp, id: &str, params: serde_json::Value) {
    if let Err(error) = app.run(id, params) {
        app.set_status(error, true);
    }
}
pub fn tick(app: &mut SolveApp, ctx: &egui::Context) {
    let tickets: Vec<_> = app.session.study.analysis.pending.keys().cloned().collect();
    for ticket in tickets {
        run(app, "study.analysis_poll", json!({"ticket":ticket}));
    }
    if let Some(selected) = app.session.doc.gendesign_analysis.as_ref() {
        let kind = app.session.study.analysis.status.as_ref().and_then(|v| v["run"]["state"]["kind"].as_str());
        if !matches!(kind, Some("completed" | "failed" | "cancelled")) {
            let key = egui::Id::unique(("numerical_auto_status", &selected.run_id));
            let now = ctx.input(|i| i.time);
            let last = ctx.data_mut(|d| d.get_temp::<f64>(key)).unwrap_or(-2.);
            if now - last > 2. && app.session.study.analysis.pending.is_empty() {
                run(app, "study.analysis_status", json!({}));
                ctx.data_mut(|d| d.insert_temp(key, now));
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }
    if !app.session.study.analysis.pending.is_empty() {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
}
fn text(ui: &mut egui::Ui, study: &str, id: &str, label: &str) -> String {
    let key = egui::Id::unique(("numerical_form", study, id));
    let mut value = ui.ctx().data_mut(|d| d.get_temp::<String>(key)).unwrap_or_default();
    crate::ui_kit::text_field(ui, &mut value, label);
    ui.ctx().data_mut(|d| d.insert_temp(key, value.clone()));
    value
}
fn state_label(kind: &str) -> String {
    tr(match kind {
        "queued" => "ui.gendesign.numerical.queued",
        "running" => "ui.gendesign.numerical.running",
        "completed" => "ui.gendesign.numerical.completed",
        "failed" => "ui.gendesign.numerical.failed",
        "cancelled" => "ui.gendesign.numerical.cancelled",
        _ => "ui.gendesign.numerical.refresh_required",
    })
    .into()
}
fn quantity_label(kind: &str) -> String {
    tr(match kind {
        "stress" => "ui.gendesign.numerical.stress",
        "strain" => "ui.gendesign.numerical.strain",
        "reaction" => "ui.gendesign.numerical.reaction",
        _ => "ui.gendesign.numerical.displacement",
    })
    .into()
}
pub fn panel(app: &mut SolveApp, ui: &mut egui::Ui, study: &str) {
    crate::ui_kit::section(ui, "numerical_verification", tr!("ui.gendesign.numerical.title"), false, |ui| {
        ui.label(tr!("ui.gendesign.numerical.scope"));
        let waiting = !app.session.study.analysis.pending.is_empty();
        let request = text(ui, study, "request", tr!("ui.gendesign.numerical.request"));
        let input = text(ui, study, "input", tr!("ui.gendesign.numerical.input"));
        let profile = text(ui, study, "profile", tr!("ui.gendesign.numerical.profile"));
        let ready = !waiting && app.session.study.revision.is_some() && [&request, &input, &profile].iter().all(|v| !v.is_empty());
        if crate::ui_kit::button(ui, tr!("cmd.study.analysis_register"), crate::ui_kit::Button::Enabled(ready)).clicked() {
            run(app, "study.analysis_register", json!({"request_path":request,"input_path":input,"profile_path":profile}));
        }
        let reconnect = text(ui, study, "run", tr!("ui.gendesign.numerical.run"));
        if crate::ui_kit::button(
            ui,
            tr!("ui.gendesign.reconnect"),
            crate::ui_kit::Button::Enabled(!waiting && gendesign_contracts::valid_id(&reconnect)),
        )
        .clicked()
        {
            run(app, "study.analysis_status", json!({"run_id":reconnect}));
        }
        let chosen = app.session.doc.gendesign_analysis.clone();
        if let Some(chosen) = &chosen {
            ui.small(&chosen.run_id);
            let status = app.session.study.analysis.status.clone();
            let state = status.as_ref().and_then(|v| v["run"]["state"]["kind"].as_str()).unwrap_or("unknown");
            let generation = status.as_ref().and_then(|v| v["run"]["generation"].as_u64());
            ui.label(state_label(state));
            if let Some(generation) = generation {
                ui.label(format!("{}: {generation}", tr!("ui.gendesign.numerical.generation")));
                if crate::ui_kit::button(ui, tr!("cmd.study.analysis_cancel"), crate::ui_kit::Button::Enabled(matches!(state, "queued" | "running")))
                    .clicked()
                {
                    run(app, "study.analysis_cancel", json!({"expected_generation":generation}));
                }
                if crate::ui_kit::button(
                    ui,
                    tr!("cmd.study.analysis_retry"),
                    crate::ui_kit::Button::Enabled(!waiting && matches!(state, "failed" | "cancelled")),
                )
                .clicked()
                {
                    run(app, "study.analysis_retry", json!({"expected_generation":generation}));
                }
            }
            if crate::ui_kit::button(ui, tr!("cmd.study.analysis_status"), crate::ui_kit::Button::Enabled(!waiting)).clicked() {
                run(app, "study.analysis_status", json!({}));
            }
            if let Some(status) = &status
                && let Some(detail) = status["run"]["state"]["detail"].as_str()
            {
                ui.colored_label(solidcraft_theme::Tokens::get().warning, detail);
            }
        }
        let bundle = text(ui, study, "bundle", tr!("ui.gendesign.numerical.bundle"));
        let complete = app.session.study.analysis.status.as_ref().is_some_and(|v| v["run"]["state"]["kind"] == "completed");
        if crate::ui_kit::button(
            ui,
            tr!("cmd.study.analysis_export"),
            crate::ui_kit::Button::Enabled(!waiting && chosen.is_some() && complete && !bundle.is_empty()),
        )
        .clicked()
        {
            run(app, "study.analysis_export", json!({"path":bundle}));
        }
        if crate::ui_kit::button(
            ui,
            tr!("cmd.study.inspect_analysis_bundle"),
            crate::ui_kit::Button::Enabled(!waiting && chosen.is_some() && !bundle.is_empty()),
        )
        .clicked()
        {
            run(app, "study.inspect_analysis_bundle", json!({"path":bundle}));
        }
        let case = text(ui, study, "case", tr!("ui.gendesign.numerical.case"));
        let key = egui::Id::unique(("numerical_quantity", study));
        let mut quantity = ui.ctx().data_mut(|d| d.get_temp::<String>(key)).unwrap_or_else(|| "displacement".into());
        crate::ui_kit::dropdown_menu(ui, "numerical_quantity_menu", &quantity_label(&quantity), |ui| {
            for name in ["displacement", "reaction", "strain", "stress"] {
                if crate::ui_kit::list_picker(ui, name, &quantity_label(name), quantity == name).clicked() {
                    quantity = name.into();
                }
            }
        });
        ui.ctx().data_mut(|d| d.insert_temp(key, quantity.clone()));
        let record = text(ui, study, "record", tr!("ui.gendesign.research_record"));
        if crate::ui_kit::button(
            ui,
            tr!("cmd.study.inspect_analysis_field"),
            crate::ui_kit::Button::Enabled(!waiting && chosen.is_some() && !bundle.is_empty() && !case.is_empty() && record.parse::<u64>().is_ok()),
        )
        .clicked()
            && let Ok(index) = record.parse::<u64>()
        {
            run(app, "study.inspect_analysis_field", json!({"path":bundle,"case_name":case,"quantity":quantity,"record_index":index}));
        }
        if waiting {
            ui.spinner();
            ui.label(tr!("ui.gendesign.working"));
        }
        if let Some(result) = &app.session.study.analysis.inspection {
            ui.label(tr!("ui.gendesign.numerical.verified"));
            if app.session.study.revision.as_ref().is_some_and(|r| result["revision_id"] != r.revision_id) {
                ui.colored_label(solidcraft_theme::Tokens::get().warning, tr!("ui.gendesign.historical"));
            }
            if let Some(values) = result["field"]["values"].as_array() {
                let values = values.iter().filter_map(|v| v.as_f64()).map(|v| format!("{v:.6e}")).collect::<Vec<_>>().join(", ");
                ui.label(format!(
                    "{} · {} · {}",
                    result["field"]["case_name"].as_str().unwrap_or(""),
                    result["field"]["quantity"].as_str().map(quantity_label).unwrap_or_default(),
                    result["field"]["units"].as_str().unwrap_or("")
                ));
                ui.label(values);
                ui.small(result["field"]["component_convention"].as_str().unwrap_or(""));
            }
        }
    });
}
