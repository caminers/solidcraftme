use crate::study::{Pending, Task};
use crate::{CommandSpec, EngineError, Result, Session};
use gendesign_contracts::{Candidate, Capture, HOST_COMMIT, Request, Revision, Study, Upload, VERSION};
use serde_json::{Value, json};

pub mod generation_setup;

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("study.create", "Create Generative Study", edit)
        .icon("new")
        .doc_only()
        .params("study: versioned study object; create or replace the design-owned definition"),
    CommandSpec::new("study.edit", "Edit Generative Study", edit).icon("params").doc_only().params("study: complete replacement definition"),
    CommandSpec::new("study.bind_selection", "Bind Study Interface", bind)
        .icon("select")
        .params("role: preserve|load|support|obstacle; force_n?: [x,y,z]; binds exactly selected faces"),
    CommandSpec::new("study.validate", "Check Generative Study", validate).icon("measure").doc_only().noundo(),
    CommandSpec::new("study.inspect", "Inspect Generative Study", inspect).icon("measure").doc_only().noundo(),
    CommandSpec::new("study.capture", "Capture Generative Study", capture)
        .icon("save")
        .doc_only()
        .noundo()
        .params("tessellation_tolerance_mm?: explicit experimental 0.00025..1 mm; omit for standard host export"),
    CommandSpec::new("study.analysis_preflight", "Inspect Analysis Readiness", analysis_preflight)
        .icon("measure")
        .doc_only()
        .noundo()
        .params("material_to_part: explicit 3x3 matrix, material axes in part-frame columns; revision_id?"),
    CommandSpec::new("study.calibration_preflight", "Screen Claimed Calibration Envelope", calibration_preflight)
        .icon("measure")
        .doc_only()
        .noundo()
        .params("dataset_id, claimed_envelope, material_to_part; revision_id?; unverified and never admits analysis"),
    CommandSpec::new("study.derive_research_boundary", "Derive Research Boundary", derive_research_boundary)
        .icon("measure")
        .doc_only()
        .noundo()
        .params("path: absolute Hex8 mesh JSON; case_name; revision_id?; cuboid research only"),
    CommandSpec::new("study.list_surface_pair_history", "List Surface Pair Records", list_surface_pair_history)
        .icon("measure")
        .doc_only()
        .noundo()
        .params("revision_id?; bounded retained research diagnostics"),
    CommandSpec::new("study.research_surface_pairs", "Check Captured Surface Pairs", research_surface_pairs)
        .icon("measure")
        .doc_only()
        .noundo()
        .params("object_id, work_budget 1..40000000, revision_id?; research diagnostic only"),
    CommandSpec::new("study.list_research_objects", "List Captured Research Objects", list_research_objects)
        .icon("measure")
        .doc_only()
        .noundo()
        .params("revision_id?; exact captured bindings, research only"),
    CommandSpec::new("study.inspect_support_footprint", "Inspect Support Node Footprint", inspect_support_footprint)
        .icon("measure")
        .doc_only()
        .noundo()
        .params("source: preparation JSON; case_name: exact preparation case; revision_id?; non-admitting"),
    CommandSpec::new("study.prepare_research_cuboid", "Prepare Cuboid Research Input", prepare_research_cuboid)
        .icon("params")
        .doc_only()
        .noundo()
        .params(
            "mesh: absolute mesh JSON; source: absolute cuboid settings JSON; destination: new absolute output JSON; revision_id?; research only",
        ),
    CommandSpec::new("study.prepare_research_input", "Prepare Research Input", prepare_research_input)
        .icon("params")
        .doc_only()
        .noundo()
        .params("source: absolute preparation JSON; destination: new absolute output JSON; revision_id?; research only"),
    CommandSpec::new("study.generate_research_indexed_voxel", "Generate Indexed Voxel Research Mesh", generate_research_indexed_voxel)
        .icon("new")
        .doc_only()
        .noundo()
        .params("path, object_id, max_spacing_m, dimensions, acknowledge_heuristic: true; revision_id?; research only"),
    CommandSpec::new("study.generate_research_cuboid_mesh", "Generate Research Cuboid Mesh", generate_research_cuboid_mesh)
        .icon("new")
        .doc_only()
        .noundo()
        .params("path: new absolute mesh JSON; object_id; divisions: [nx,ny,nz]; revision_id?; research only"),
    CommandSpec::new("study.screen_research_mesh", "Screen Research Mesh", screen_research_mesh)
        .icon("measure")
        .doc_only()
        .noundo()
        .params("path: absolute Hex8 mesh JSON; tolerance_m: explicit near-node distance; non-admitting"),
    CommandSpec::new("study.inspect_research_cuboid", "Inspect Research Cuboid", inspect_research_cuboid)
        .icon("measure")
        .doc_only()
        .noundo()
        .params("path: absolute research bundle folder; object_id: exactly bound object; diagnostic only"),
    CommandSpec::new("study.inspect_research_summary", "Inspect Research Summary", inspect_research_summary)
        .icon("measure")
        .doc_only()
        .noundo()
        .params("path: absolute research bundle folder; case_id: exact case name"),
    CommandSpec::new("study.inspect_research_displacement_extrema", "Inspect Nodal Displacement Maximum", inspect_research_displacement_extrema)
        .icon("measure")
        .doc_only()
        .noundo()
        .params("path: absolute research bundle folder; case_id: exact case name"),
    CommandSpec::new("study.inspect_research_stress_extrema", "Inspect Principal Stress Extrema", inspect_research_stress_extrema)
        .icon("measure")
        .doc_only()
        .noundo()
        .params("path: absolute research bundle folder; case_id: exact case name"),
    CommandSpec::new("study.inspect_research_field", "Inspect Research Field Record", inspect_research_field)
        .icon("measure")
        .doc_only()
        .noundo()
        .params("path, case_id, quantity, record_index: zero-based"),
    CommandSpec::new("study.research_submit", "Submit Research Analysis", research_submit)
        .icon("play")
        .doc_only()
        .noundo()
        .params("path: absolute explicit mesh input; idempotency_key; revision_id?"),
    CommandSpec::new("study.research_export", "Export Research Analysis", research_export)
        .icon("export")
        .doc_only()
        .noundo()
        .params("path: new absolute bundle folder for selected completed job"),
    CommandSpec::new("study.screen_research_job_mesh", "Screen Stored Job Mesh", screen_research_job_mesh)
        .icon("measure")
        .doc_only()
        .noundo()
        .params("tolerance_m: explicit near-node distance; selected job with refreshed status; non-admitting"),
    CommandSpec::new("study.research_status", "Research Analysis Status", research_status).icon("checkpoint").doc_only().noundo().params("job_id?"),
    CommandSpec::new("study.research_cancel", "Cancel Research Analysis", research_cancel).icon("stop").doc_only().noundo(),
    CommandSpec::new("study.research_retry", "Retry Interrupted Research Analysis", research_retry).icon("play").doc_only().noundo(),
    CommandSpec::new("study.solve", "Submit Generative Study", solve)
        .icon("play")
        .doc_only()
        .noundo()
        .params("revision_id?, idempotency_key: text, delay_ms?: 0..60000; Stage 1 mock only"),
    CommandSpec::new("study.generate", "Generate Outcome", generate)
        .icon("play")
        .doc_only()
        .noundo()
        .params("request: generation request (bodies, grouped load cases, orientation, material, SF, voxel_mm, volume_fraction); idempotency_key; limits?; revision_id?"),
    CommandSpec::new("study.generation_progress", "Generation Progress", generation_progress).icon("checkpoint").doc_only().noundo().params("job_id?"),
    CommandSpec::new("study.generation_body_role", "Set Generation Body Role", generation_setup::body_role)
        .icon("select")
        .doc_only()
        .params("role: design_space|preserve|obstacle|none; bodies?: names (default: the selected bodies and faces' bodies)"),
    CommandSpec::new("study.generation_face", "Use Face in Generation", generation_setup::bind_face)
        .icon("select")
        .params("use: support|interface|load; dofs?: subset of xyz (support); case?, force_n?, moment_nm?, at_mm? (load); name?; the selected faces"),
    CommandSpec::new("study.generation_case", "Edit Generation Load Case", generation_setup::edit_case)
        .icon("params")
        .doc_only()
        .params("name; weight?; rename?; remove?: true"),
    CommandSpec::new("study.generation_remove", "Remove Generation Item", generation_setup::remove)
        .icon("delete")
        .doc_only()
        .params("face? | case + load (index) | support? | interface?"),
    CommandSpec::new("study.generation_options", "Generation Options", generation_setup::options)
        .icon("params")
        .doc_only()
        .params("up?, rotate_z_deg?, material?: {preset?|datasheet?, safety_factor?} | material_preset?, safety_factor?, auto_strengthen?, voxel_mm?, volume_fraction?, min_feature_mm?, capture_chord_mm?, name?, settings?"),
    CommandSpec::new("study.generation_from_spec", "Load Generation Setup from Spec", generation_setup::from_spec)
        .icon("import")
        .doc_only()
        .params("path: gendesign generate spec JSON whose mesh bodies are design bodies of the same names"),
    CommandSpec::new("study.generation_request", "Show Generation Request", generation_setup::preview_request)
        .icon("measure")
        .doc_only()
        .noundo(),
    CommandSpec::new("study.generation_resume", "Resume Generation", generation_resume).icon("play").doc_only().noundo().params("job_id?; continues from the last checkpoint"),
    CommandSpec::new("study.status", "Generative Job Status", status)
        .icon("checkpoint")
        .doc_only()
        .noundo()
        .params("job_id?; operation?: status|jobs|revisions|events|retry; after?"),
    CommandSpec::new("study.cancel", "Cancel Generative Job", cancel).icon("stop").doc_only().noundo(),
    CommandSpec::new("study.results", "Generative Outcomes", results).icon("folder").doc_only().noundo(),
    CommandSpec::new("study.compare", "Compare Generative Outcomes", inspect).icon("compare").doc_only().noundo(),
    CommandSpec::new("study.import_candidate", "Import Generative Outcome", import).icon("import").doc_only().noundo().params("job_id?: an outcome of the list; default the current candidate"),
    CommandSpec::new("study.export", "Export Generative Outcome", export).icon("export").doc_only().noundo(),
    CommandSpec::new("study.poll", "Receive Generative Reply", poll)
        .icon("folder")
        .doc_only()
        .params("ticket: asynchronous request ID; candidate import is one undo step"),
];
fn error(e: impl ToString) -> EngineError {
    EngineError::Other(e.to_string())
}
fn definition(s: &Session) -> Result<Study> {
    s.doc.gendesign_study.clone().ok_or_else(|| error("STUDY_MISSING"))
}
fn edit(s: &mut Session, p: &Value) -> Result<Value> {
    let study: Study = serde_json::from_value(p.get("study").cloned().ok_or_else(|| error("study is required"))?).map_err(error)?;
    study.validate_for_capture().map_err(error)?;
    if s.doc.gendesign_study.as_ref() != Some(&study) {
        if s.doc.gendesign_study.as_ref().is_none_or(|old| old.project_id != study.project_id || old.study_id != study.study_id) {
            s.doc_mut().gendesign_analysis = None;
            s.study.analysis.status = None;
            s.study.analysis.inspection = None;
            s.study.analysis.serial = s.study.analysis.serial.saturating_add(1);
        }
        s.doc_mut().gendesign_study = Some(study);
    }
    Ok(crate::study::describe(s))
}
fn validate(s: &mut Session, _: &Value) -> Result<Value> {
    definition(s)?.validate_for_capture().map_err(error)?;
    Ok(json!({"valid":true,"mock_only":true,"analysis_solver_available":false}))
}
fn inspect(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(crate::study::describe(s))
}
fn screen_research_mesh(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.len() >= 16 {
        return Err(error("REQUEST_LIMIT"));
    }
    let path = p["path"].as_str().ok_or_else(|| error("RESEARCH_PATH_INVALID"))?;
    let tolerance = p["tolerance_m"].as_f64().filter(|v| v.is_finite() && *v > 0.).ok_or_else(|| error("NEAR_NODES_TOLERANCE_INVALID"))?;
    if path.len() > 4096 || !std::path::Path::new(path).is_absolute() {
        return Err(error("RESEARCH_INSPECTION_INPUT_INVALID"));
    }
    let ticket = s.study.host.as_ref().ok_or_else(|| error("SERVICE_UNAVAILABLE"))?.screen_research_mesh(path.into(), tolerance).map_err(error)?;
    s.study.serial = s.study.serial.saturating_add(1);
    s.study.pending.insert(
        ticket.clone(),
        Pending {
            serial: s.study.serial,
            operation: "screen_research_mesh".into(),
            study_id: study.study_id,
            candidate: None,
            expected_revision: None,
            readiness_generation: None,
            expected_calibration: None,
            expected_boundary: Some(json!({"path":path,"tolerance_m":tolerance})),
            boundary_generation: None,
        },
    );
    Ok(json!({"ticket":ticket,"pending":true}))
}
fn inspect_research_cuboid(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.len() >= 16 {
        return Err(error("REQUEST_LIMIT"));
    }
    let path = p["path"].as_str().ok_or_else(|| error("RESEARCH_PATH_INVALID"))?;
    let object = p["object_id"].as_u64().ok_or_else(|| error("RESEARCH_OBJECT_INVALID"))?;
    if path.len() > 4096 || !std::path::Path::new(path).is_absolute() {
        return Err(error("RESEARCH_INSPECTION_INPUT_INVALID"));
    }
    let ticket = s.study.host.as_ref().ok_or_else(|| error("SERVICE_UNAVAILABLE"))?.inspect_research_cuboid(path.into(), object).map_err(error)?;
    s.study.serial = s.study.serial.saturating_add(1);
    s.study.pending.insert(
        ticket.clone(),
        Pending {
            serial: s.study.serial,
            operation: "inspect_research_cuboid".into(),
            study_id: study.study_id,
            candidate: None,
            expected_revision: None,
            readiness_generation: None,
            expected_calibration: None,
            expected_boundary: Some(json!({"bundle_path":path,"object_id":object})),
            boundary_generation: None,
        },
    );
    Ok(json!({"ticket":ticket,"pending":true}))
}
fn inspect_research_summary(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.len() >= 16 {
        return Err(error("REQUEST_LIMIT"));
    }
    let path = p["path"].as_str().ok_or_else(|| error("RESEARCH_PATH_INVALID"))?;
    let case = p["case_id"].as_str().ok_or_else(|| error("RESEARCH_CASE_INVALID"))?;
    if path.len() > 4096 || !std::path::Path::new(path).is_absolute() || case.is_empty() || case.len() > 128 || case.chars().any(char::is_control) {
        return Err(error("RESEARCH_INSPECTION_INPUT_INVALID"));
    }
    let ticket =
        s.study.host.as_ref().ok_or_else(|| error("SERVICE_UNAVAILABLE"))?.inspect_research_summary(path.into(), case.into()).map_err(error)?;
    s.study.serial = s.study.serial.saturating_add(1);
    s.study.pending.insert(
        ticket.clone(),
        Pending {
            serial: s.study.serial,
            operation: "inspect_research_summary".into(),
            study_id: study.study_id,
            candidate: None,
            expected_revision: None,
            readiness_generation: None,
            expected_calibration: None,
            expected_boundary: Some(json!({"bundle_path":path,"case_id":case})),
            boundary_generation: None,
        },
    );
    Ok(json!({"ticket":ticket,"pending":true}))
}
fn inspect_research_displacement_extrema(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.len() >= 16 {
        return Err(error("REQUEST_LIMIT"));
    }
    let path = p["path"].as_str().ok_or_else(|| error("RESEARCH_PATH_INVALID"))?;
    let case = p["case_id"].as_str().ok_or_else(|| error("RESEARCH_CASE_INVALID"))?;
    if path.len() > 4096 || !std::path::Path::new(path).is_absolute() || case.is_empty() || case.len() > 128 || case.chars().any(char::is_control) {
        return Err(error("RESEARCH_INSPECTION_INPUT_INVALID"));
    }
    let ticket = s
        .study
        .host
        .as_ref()
        .ok_or_else(|| error("SERVICE_UNAVAILABLE"))?
        .inspect_research_displacement_extrema(path.into(), case.into())
        .map_err(error)?;
    s.study.serial = s.study.serial.saturating_add(1);
    s.study.pending.insert(
        ticket.clone(),
        Pending {
            serial: s.study.serial,
            operation: "inspect_research_displacement_extrema".into(),
            study_id: study.study_id,
            candidate: None,
            expected_revision: None,
            readiness_generation: None,
            expected_calibration: None,
            expected_boundary: Some(json!({"bundle_path":path,"case_id":case})),
            boundary_generation: None,
        },
    );
    Ok(json!({"ticket":ticket,"pending":true}))
}
fn inspect_research_stress_extrema(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.len() >= 16 {
        return Err(error("REQUEST_LIMIT"));
    }
    let path = p["path"].as_str().ok_or_else(|| error("RESEARCH_PATH_INVALID"))?;
    let case = p["case_id"].as_str().ok_or_else(|| error("RESEARCH_CASE_INVALID"))?;
    if path.len() > 4096 || !std::path::Path::new(path).is_absolute() || case.is_empty() || case.len() > 128 || case.chars().any(char::is_control) {
        return Err(error("RESEARCH_INSPECTION_INPUT_INVALID"));
    }
    let ticket = s
        .study
        .host
        .as_ref()
        .ok_or_else(|| error("SERVICE_UNAVAILABLE"))?
        .inspect_research_stress_extrema(path.into(), case.into())
        .map_err(error)?;
    s.study.serial = s.study.serial.saturating_add(1);
    s.study.pending.insert(
        ticket.clone(),
        Pending {
            serial: s.study.serial,
            operation: "inspect_research_stress_extrema".into(),
            study_id: study.study_id,
            candidate: None,
            expected_revision: None,
            readiness_generation: None,
            expected_calibration: None,
            expected_boundary: Some(json!({"bundle_path":path,"case_id":case})),
            boundary_generation: None,
        },
    );
    Ok(json!({"ticket":ticket,"pending":true}))
}
fn inspect_research_field(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.len() >= 16 {
        return Err(error("REQUEST_LIMIT"));
    }
    let path = p["path"].as_str().ok_or_else(|| error("RESEARCH_PATH_INVALID"))?;
    let case = p["case_id"].as_str().ok_or_else(|| error("RESEARCH_CASE_INVALID"))?;
    let quantity = p["quantity"].as_str().ok_or_else(|| error("RESEARCH_FIELD_INVALID"))?;
    let record = p["record_index"].as_u64().ok_or_else(|| error("RESEARCH_RECORD_INVALID"))?;
    if path.len() > 4096
        || !std::path::Path::new(path).is_absolute()
        || case.is_empty()
        || case.len() > 128
        || case.chars().any(char::is_control)
        || !matches!(quantity, "displacement" | "reaction" | "stress" | "strain")
    {
        return Err(error("RESEARCH_INSPECTION_INPUT_INVALID"));
    }
    let ticket = s
        .study
        .host
        .as_ref()
        .ok_or_else(|| error("SERVICE_UNAVAILABLE"))?
        .inspect_research_field(path.into(), case.into(), quantity.into(), record)
        .map_err(error)?;
    s.study.serial = s.study.serial.saturating_add(1);
    s.study.pending.insert(
        ticket.clone(),
        Pending {
            serial: s.study.serial,
            operation: "inspect_research_field".into(),
            study_id: study.study_id,
            candidate: None,
            expected_revision: None,
            readiness_generation: None,
            expected_calibration: None,
            expected_boundary: Some(json!({"bundle_path":path,"case_id":case,"quantity":quantity,"record_index":record})),
            boundary_generation: None,
        },
    );
    Ok(json!({"ticket":ticket,"pending":true}))
}
fn dispatch(s: &mut Session, operation: &str, task: Task) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.len() >= 16 {
        return Err(error("REQUEST_LIMIT"));
    }
    let ticket = s
        .study
        .host
        .as_ref()
        .ok_or_else(|| error("SERVICE_UNAVAILABLE: set GENDESIGN_SOCKET and start the local service"))?
        .submit(task)
        .map_err(error)?;
    if matches!(
        operation,
        "capture"
            | "submit"
            | "generation_submit"
            | "jobs"
            | "results"
            | "research_status"
            | "research_cancel"
            | "research_retry"
            | "screen_research_job_mesh"
    ) {
        s.study.serial = s.study.serial.saturating_add(1);
    }
    s.study.pending.insert(
        ticket.clone(),
        Pending {
            serial: s.study.serial,
            operation: operation.into(),
            study_id: study.study_id,
            candidate: s.study.candidate.clone(),
            expected_revision: None,
            readiness_generation: None,
            expected_calibration: None,
            expected_boundary: None,
            boundary_generation: None,
        },
    );
    Ok(json!({"ticket":ticket,"pending":true}))
}
fn capture(s: &mut Session, p: &Value) -> Result<Value> {
    definition(s)?.validate_for_capture().map_err(error)?;
    let tolerance = p.get("tessellation_tolerance_mm").map(|v| v.as_f64().ok_or_else(|| error("TESSELLATION_TOLERANCE_INVALID"))).transpose()?;
    if tolerance.is_some_and(|v| !v.is_finite() || !(0.00025..=1.0).contains(&v)) {
        return Err(error("TESSELLATION_TOLERANCE_INVALID"));
    }
    if s.active_sketch.is_some() || s.feature_edit_sketch.is_some() || !s.pending_moves.is_empty() {
        return Err(error("FINISH_ACTIVE_GESTURE"));
    }
    let mut scratch = s.scratch();
    dispatch(
        s,
        "capture",
        Box::new(move || {
            scratch.refresh();
            if scratch.doc.features.iter().any(|f| scratch.model.result(f.id).is_some_and(|r| r.error.is_some())) {
                return Err("GEOMETRY_EVALUATION_FAILED".into());
            }
            // The world placement can now refuse; a capture refuses with it.
            let state = scratch.world_state().map_err(|_| "GEOMETRY_EVALUATION_FAILED".to_string())?;
            if state.bodies.is_empty() {
                return Err("GEOMETRY_EMPTY".into());
            }
            let mut bindings = Vec::new();
            for (i, b) in state.bodies.iter().enumerate() {
                let faces = scratch.execute("model.faces", &json!({"body":b.name})).map_err(|e| e.to_string())?;
                for f in faces["faces"].as_array().ok_or("FACES_INVALID")? {
                    bindings.push(
                        json!({"body":b.name,"face":f["name"],"face_index":f["index"],"object_id":i+2,"exact":f["exact"],"area_mm2":f["area"]}),
                    );
                }
            }
            let source = solidcraft_io::write_design(&scratch.doc).map_err(|e| e.to_string())?;
            let (surface, tessellation) = if let Some(tolerance_mm) = tolerance {
                (
                    solidcraft_io::gendesign_capture::tagged_surface(&state, tolerance_mm).map_err(|e| e.to_string())?,
                    json!({"mode":"experimental_explicit_tolerance","tolerance_mm":tolerance_mm,"weld":"host_size_scaled","certified_cad_error_bound":false}),
                )
            } else {
                (
                    solidcraft_io::export(&state, &[], solidcraft_io::Format::ThreeMfTagged, "study").map_err(|e| e.to_string())?,
                    json!({"mode":"host_standard","certified_cad_error_bound":false}),
                )
            };
            Ok(Request::Capture {
                capture: Box::new(Capture {
                    study: scratch.doc.gendesign_study.clone().ok_or("STUDY_MISSING")?,
                    host_commit: HOST_COMMIT.into(),
                    source: Upload { media_type: "application/vnd.solidcraft+json".into(), bytes: source },
                    surface: Upload { media_type: "model/3mf".into(), bytes: surface },
                    face_map: json!({"schema_version":VERSION,"bindings":bindings,"tessellation":tessellation}),
                    geometry_fingerprint: crate::study::fingerprint(&scratch)?,
                    source_units: "millimeter".into(),
                    source_to_analysis_scale: 0.001,
                }),
            })
        }),
    )
}
fn job(s: &Session, p: &Value) -> Result<String> {
    p.get("job_id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| s.study.job.clone())
        .ok_or_else(|| error("JOB_MISSING: reconnect or provide job_id"))
}
fn analysis_preflight(s: &mut Session, p: &Value) -> Result<Value> {
    if s.study.pending.values().any(|p| p.operation == "capture") {
        return Err(error("CAPTURE_PENDING"));
    }
    let study = definition(s)?;
    let revision = if let Some(id) = p.get("revision_id") {
        id.as_str().ok_or_else(|| error("revision_id must be text"))?.to_owned()
    } else {
        let r = s.study.revision.as_ref().ok_or_else(|| error("CAPTURE_REQUIRED"))?;
        if s.doc.gendesign_study.as_ref() != Some(&r.study) || crate::study::fingerprint(s).map_err(error)? != r.geometry_fingerprint {
            return Err(error("CAPTURE_STALE: capture the current inputs before inspection"));
        }
        r.revision_id.clone()
    };
    let material_to_part: [[f64; 3]; 3] =
        serde_json::from_value(p.get("material_to_part").cloned().ok_or_else(|| error("material_to_part is required"))?).map_err(error)?;
    let expected_revision = revision.clone();
    let generation = s.study.readiness_generation.checked_add(1).ok_or_else(|| error("PREFLIGHT_GENERATION_LIMIT"))?;
    let response = dispatch(
        s,
        "analysis_preflight",
        Box::new(move || Ok(Request::AnalysisPreflight { project_id: study.project_id, revision_id: revision, material_to_part })),
    )?;
    let ticket = response["ticket"].as_str().ok_or_else(|| error("TICKET_UNKNOWN"))?;
    let pending = s.study.pending.get_mut(ticket).ok_or_else(|| error("TICKET_UNKNOWN"))?;
    pending.expected_revision = Some(expected_revision);
    pending.readiness_generation = Some(generation);
    s.study.readiness_generation = generation;
    Ok(response)
}
fn calibration_preflight(s: &mut Session, p: &Value) -> Result<Value> {
    if s.study.pending.values().any(|pending| pending.operation == "capture") {
        return Err(error("CAPTURE_PENDING"));
    }
    let study = definition(s)?;
    let revision = if let Some(id) = p.get("revision_id") {
        id.as_str().filter(|id| gendesign_contracts::valid_id(id)).ok_or_else(|| error("REVISION_ID_INVALID"))?.to_owned()
    } else {
        let r = s.study.revision.as_ref().ok_or_else(|| error("CAPTURE_REQUIRED"))?;
        if s.doc.gendesign_study.as_ref() != Some(&r.study) || crate::study::fingerprint(s).map_err(error)? != r.geometry_fingerprint {
            return Err(error("CAPTURE_STALE: capture the current inputs before inspection"));
        }
        r.revision_id.clone()
    };
    let dataset_id = p
        .get("dataset_id")
        .and_then(Value::as_str)
        .filter(|id| gendesign_contracts::valid_id(id))
        .ok_or_else(|| error("DATASET_ID_INVALID"))?
        .to_owned();
    let material_to_part: [[f64; 3]; 3] =
        serde_json::from_value(p.get("material_to_part").cloned().ok_or_else(|| error("material_to_part is required"))?).map_err(error)?;
    let claim: gendesign_contracts::calibration::ClaimedCalibrationEnvelope =
        serde_json::from_value(p.get("claimed_envelope").cloned().ok_or_else(|| error("claimed_envelope is required"))?).map_err(error)?;
    let expected = json!({"project_id":study.project_id,"revision_id":revision,"dataset_id":dataset_id,"material_to_part":material_to_part,"claimed_envelope":claim});
    let response = dispatch(
        s,
        "calibration_preflight",
        Box::new(move || {
            Ok(Request::AnalysisCalibrationPreflight {
                project_id: study.project_id,
                revision_id: revision,
                dataset_id,
                material_to_part,
                claimed_envelope: claim,
            })
        }),
    )?;
    let ticket = response["ticket"].as_str().ok_or_else(|| error("TICKET_UNKNOWN"))?;
    s.study.pending.get_mut(ticket).ok_or_else(|| error("TICKET_UNKNOWN"))?.expected_calibration = Some(expected);
    Ok(response)
}
fn list_surface_pair_history(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.values().any(|x| x.operation == "capture" || x.operation == "list_surface_pair_history") {
        return Err(error("SURFACE_PAIR_HISTORY_PENDING"));
    }
    let revision = if let Some(id) = p.get("revision_id") {
        id.as_str().filter(|v| gendesign_contracts::valid_id(v)).ok_or_else(|| error("REVISION_ID_INVALID"))?.to_owned()
    } else {
        let captured = s.study.revision.as_ref().ok_or_else(|| error("CAPTURE_REQUIRED"))?;
        if s.doc.gendesign_study.as_ref() != Some(&captured.study) || crate::study::fingerprint(s).map_err(error)? != captured.geometry_fingerprint {
            return Err(error("CAPTURE_STALE"));
        }
        captured.revision_id.clone()
    };
    let known = s.study.revision.as_ref().filter(|r| r.revision_id == revision);
    let expected = json!({"project_id":study.project_id,"revision_id":revision,"source_surface_sha256":known.map(|r|r.surface.digest.clone()),"face_map_sha256":known.map(|r|r.face_map.digest.clone())});
    let response = dispatch(
        s,
        "list_surface_pair_history",
        Box::new(move || Ok(Request::ResearchSurfacePairsHistory { project_id: study.project_id, revision_id: revision })),
    )?;
    let ticket = response["ticket"].as_str().ok_or_else(|| error("TICKET_UNKNOWN"))?;
    s.study.pending.get_mut(ticket).ok_or_else(|| error("TICKET_UNKNOWN"))?.expected_boundary = Some(expected);
    Ok(response)
}
fn research_surface_pairs(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.values().any(|x| x.operation == "capture" || x.operation == "research_surface_pairs") {
        return Err(error("SURFACE_PAIR_REQUEST_PENDING"));
    }
    let revision = if let Some(id) = p.get("revision_id") {
        id.as_str().filter(|v| gendesign_contracts::valid_id(v)).ok_or_else(|| error("REVISION_ID_INVALID"))?.to_owned()
    } else {
        let captured = s.study.revision.as_ref().ok_or_else(|| error("CAPTURE_REQUIRED"))?;
        if s.doc.gendesign_study.as_ref() != Some(&captured.study) || crate::study::fingerprint(s).map_err(error)? != captured.geometry_fingerprint {
            return Err(error("CAPTURE_STALE"));
        }
        captured.revision_id.clone()
    };
    let object = p.get("object_id").and_then(Value::as_u64).ok_or_else(|| error("OBJECT_ID_INVALID"))?;
    let budget =
        p.get("work_budget").and_then(Value::as_u64).filter(|n| (1..=40_000_000).contains(n)).ok_or_else(|| error("SURFACE_PAIR_BUDGET_INVALID"))?;
    let known = s.study.revision.as_ref().filter(|r| r.revision_id == revision);
    let expected = json!({"project_id":study.project_id,"revision_id":revision,"object_id":object,"work_budget":budget,"source_surface_sha256":known.map(|r|r.surface.digest.clone()),"face_map_sha256":known.map(|r|r.face_map.digest.clone())});
    let response = dispatch(
        s,
        "research_surface_pairs",
        Box::new(move || {
            Ok(Request::ResearchSurfacePairs { project_id: study.project_id, revision_id: revision, object_id: object, work_budget: budget })
        }),
    )?;
    let ticket = response["ticket"].as_str().ok_or_else(|| error("TICKET_UNKNOWN"))?;
    s.study.pending.get_mut(ticket).ok_or_else(|| error("TICKET_UNKNOWN"))?.expected_boundary = Some(expected);
    Ok(response)
}
fn list_research_objects(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.values().any(|x| x.operation == "capture" || x.operation == "list_research_objects") {
        return Err(error("OBJECT_CATALOG_REQUEST_PENDING"));
    }
    let revision = if let Some(id) = p.get("revision_id") {
        id.as_str().filter(|v| gendesign_contracts::valid_id(v)).ok_or_else(|| error("REVISION_ID_INVALID"))?.to_owned()
    } else {
        let captured = s.study.revision.as_ref().ok_or_else(|| error("CAPTURE_REQUIRED"))?;
        if s.doc.gendesign_study.as_ref() != Some(&captured.study) || crate::study::fingerprint(s).map_err(error)? != captured.geometry_fingerprint {
            return Err(error("CAPTURE_STALE"));
        }
        captured.revision_id.clone()
    };
    let expected = json!({"project_id":study.project_id,"revision_id":revision});
    let response = dispatch(
        s,
        "list_research_objects",
        Box::new(move || Ok(Request::ResearchCapturedObjects { project_id: study.project_id, revision_id: revision })),
    )?;
    let ticket = response["ticket"].as_str().ok_or_else(|| error("TICKET_UNKNOWN"))?;
    s.study.pending.get_mut(ticket).ok_or_else(|| error("TICKET_UNKNOWN"))?.expected_boundary = Some(expected);
    Ok(response)
}
fn inspect_support_footprint(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.len() >= 16 {
        return Err(error("REQUEST_LIMIT"));
    }
    if s.study.pending.values().any(|x| x.operation == "capture" || x.operation == "inspect_support_footprint") {
        return Err(error("FOOTPRINT_REQUEST_PENDING"));
    }
    let revision = if let Some(id) = p.get("revision_id") {
        id.as_str().filter(|v| gendesign_contracts::valid_id(v)).ok_or_else(|| error("REVISION_ID_INVALID"))?.to_owned()
    } else {
        let captured = s.study.revision.as_ref().ok_or_else(|| error("CAPTURE_REQUIRED"))?;
        if s.doc.gendesign_study.as_ref() != Some(&captured.study) || crate::study::fingerprint(s).map_err(error)? != captured.geometry_fingerprint {
            return Err(error("CAPTURE_STALE"));
        }
        captured.revision_id.clone()
    };
    let source = p
        .get("source")
        .and_then(Value::as_str)
        .filter(|v| v.len() <= 4096 && std::path::Path::new(v).is_absolute())
        .ok_or_else(|| error("RESEARCH_PATH_INVALID"))?;
    solidcraft_io::vfs::check(source).map_err(error)?;
    let case =
        p.get("case_name").and_then(Value::as_str).filter(|v| !v.is_empty() && v.len() <= 256).ok_or_else(|| error("RESEARCH_CASE_INVALID"))?;
    let ticket = s
        .study
        .host
        .as_ref()
        .ok_or_else(|| error("SERVICE_UNAVAILABLE"))?
        .inspect_support_footprint_file(source.into(), study.project_id.clone(), revision.clone(), case.into())
        .map_err(error)?;
    let expected = json!({"project_id":study.project_id,"revision_id":revision,"preparation_path":source,"preparation_case_name":case});
    s.study.pending.insert(
        ticket.clone(),
        Pending {
            serial: s.study.serial,
            operation: "inspect_support_footprint".into(),
            study_id: study.study_id,
            candidate: None,
            expected_revision: None,
            readiness_generation: None,
            expected_calibration: None,
            expected_boundary: Some(expected),
            boundary_generation: None,
        },
    );
    Ok(json!({"ticket":ticket,"pending":true}))
}
fn prepare_research_input(s: &mut Session, p: &Value) -> Result<Value> {
    prepare_research(s, p, false)
}
fn prepare_research_cuboid(s: &mut Session, p: &Value) -> Result<Value> {
    prepare_research(s, p, true)
}
fn prepare_research(s: &mut Session, p: &Value, cuboid: bool) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.len() >= 16 {
        return Err(error("REQUEST_LIMIT"));
    }
    if s.study.pending.values().any(|x| x.operation == "capture" || x.operation == "prepare_research_input") {
        return Err(error("PREPARATION_REQUEST_PENDING"));
    }
    let revision = if let Some(id) = p.get("revision_id") {
        id.as_str().filter(|v| gendesign_contracts::valid_id(v)).ok_or_else(|| error("REVISION_ID_INVALID"))?.to_owned()
    } else {
        let captured = s.study.revision.as_ref().ok_or_else(|| error("CAPTURE_REQUIRED"))?;
        if s.doc.gendesign_study.as_ref() != Some(&captured.study) || crate::study::fingerprint(s).map_err(error)? != captured.geometry_fingerprint {
            return Err(error("CAPTURE_STALE"));
        }
        captured.revision_id.clone()
    };
    let path = |key: &str| -> Result<String> {
        let path = p
            .get(key)
            .and_then(Value::as_str)
            .filter(|v| v.len() <= 4096 && std::path::Path::new(v).is_absolute())
            .ok_or_else(|| error("RESEARCH_PATH_INVALID"))?;
        solidcraft_io::vfs::check(path).map_err(error)?;
        Ok(path.to_owned())
    };
    let source = path("source")?;
    let destination = path("destination")?;
    if source == destination {
        return Err(error("RESEARCH_DESTINATION_INVALID"));
    }
    let mesh_tolerance_m = match p.get("mesh_tolerance_m") {
        None => None,
        Some(v) => Some(v.as_f64().filter(|x| x.is_finite() && *x > 0.).ok_or_else(|| error("RESEARCH_MESH_TOLERANCE_INVALID"))?),
    };
    let require_rectilinear = match p.get("require_rectilinear_partition") {
        None => false,
        Some(v) => v.as_bool().ok_or_else(|| error("RESEARCH_RECTILINEAR_POLICY_INVALID"))?,
    };
    let require_cell_injectivity = match p.get("require_cell_injectivity") {
        None => false,
        Some(v) => v.as_bool().ok_or_else(|| error("RESEARCH_CELL_POLICY_INVALID"))?,
    };
    if (require_rectilinear || require_cell_injectivity) && mesh_tolerance_m.is_none() {
        return Err(error("RESEARCH_MESH_TOLERANCE_REQUIRED"));
    }
    let include_guard = match p.get("include_captured_cuboid_guard") {
        None => false,
        Some(v) => v.as_bool().ok_or_else(|| error("RESEARCH_CUBOID_GUARD_INVALID"))?,
    };
    if include_guard && !cuboid {
        return Err(error("RESEARCH_CUBOID_GUARD_SCOPE_INVALID"));
    }
    let host = s.study.host.as_ref().ok_or_else(|| error("SERVICE_UNAVAILABLE"))?;
    let ticket = if cuboid {
        let mesh = path("mesh")?;
        if mesh == destination {
            return Err(error("RESEARCH_DESTINATION_INVALID"));
        }
        host.prepare_cuboid_research_file(
            mesh,
            source,
            destination.clone(),
            study.project_id.clone(),
            revision.clone(),
            mesh_tolerance_m,
            require_rectilinear,
            require_cell_injectivity,
            include_guard,
        )
        .map_err(error)?
    } else {
        host.prepare_research_file(
            source,
            destination.clone(),
            study.project_id.clone(),
            revision.clone(),
            mesh_tolerance_m,
            require_rectilinear,
            require_cell_injectivity,
        )
        .map_err(error)?
    };
    let expected = json!({"project_id":study.project_id,"revision_id":revision,"path":destination,"cuboid":cuboid,"mesh_tolerance_m":mesh_tolerance_m,"require_rectilinear_partition":require_rectilinear,"require_cell_injectivity":require_cell_injectivity,"include_captured_cuboid_guard":include_guard});
    s.study.pending.insert(
        ticket.clone(),
        Pending {
            serial: s.study.serial,
            operation: "prepare_research_input".into(),
            study_id: study.study_id,
            candidate: None,
            expected_revision: None,
            readiness_generation: None,
            expected_calibration: None,
            expected_boundary: Some(expected),
            boundary_generation: None,
        },
    );
    Ok(json!({"ticket":ticket,"pending":true}))
}
fn generate_research_indexed_voxel(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.len() >= 16 {
        return Err(error("REQUEST_LIMIT"));
    }
    if s.study.pending.values().any(|x| x.operation == "capture" || x.operation == "generate_research_indexed_voxel") {
        return Err(error("VOXEL_REQUEST_PENDING"));
    }
    if p.get("acknowledge_heuristic") != Some(&json!(true)) {
        return Err(error("VOXEL_ACK_REQUIRED"));
    }
    let revision = if let Some(id) = p.get("revision_id") {
        id.as_str().filter(|v| gendesign_contracts::valid_id(v)).ok_or_else(|| error("REVISION_ID_INVALID"))?.to_owned()
    } else {
        let captured = s.study.revision.as_ref().ok_or_else(|| error("CAPTURE_REQUIRED"))?;
        if s.doc.gendesign_study.as_ref() != Some(&captured.study) || crate::study::fingerprint(s).map_err(error)? != captured.geometry_fingerprint {
            return Err(error("CAPTURE_STALE"));
        }
        captured.revision_id.clone()
    };
    let path = p
        .get("path")
        .and_then(Value::as_str)
        .filter(|v| v.len() <= 4096 && std::path::Path::new(v).is_absolute())
        .ok_or_else(|| error("RESEARCH_PATH_INVALID"))?;
    solidcraft_io::vfs::check(path).map_err(error)?;
    let object = p.get("object_id").and_then(Value::as_u64).ok_or_else(|| error("VOXEL_OBJECT_INVALID"))?;
    let spacing = p
        .get("max_spacing_m")
        .and_then(Value::as_f64)
        .filter(|x| x.is_finite() && (1e-6..=1.).contains(x))
        .ok_or_else(|| error("VOXEL_SPACING_INVALID"))?;
    let dims: [usize; 3] = serde_json::from_value(p.get("dimensions").cloned().ok_or_else(|| error("VOXEL_DIMENSIONS_INVALID"))?).map_err(error)?;
    if dims.contains(&0) || dims.iter().any(|x| *x > 200) || dims.iter().product::<usize>() > 200_000 {
        return Err(error("VOXEL_DIMENSIONS_INVALID"));
    }
    let ticket = s
        .study
        .host
        .as_ref()
        .ok_or_else(|| error("SERVICE_UNAVAILABLE"))?
        .generate_indexed_voxel_file(path.into(), study.project_id.clone(), revision.clone(), object, spacing, dims)
        .map_err(error)?;
    let expected = json!({"project_id":study.project_id,"revision_id":revision,"object_id":object,"grid_dimensions":dims,"path":path});
    s.study.pending.insert(
        ticket.clone(),
        Pending {
            serial: s.study.serial,
            operation: "generate_research_indexed_voxel".into(),
            study_id: study.study_id,
            candidate: None,
            expected_revision: None,
            readiness_generation: None,
            expected_calibration: None,
            expected_boundary: Some(expected),
            boundary_generation: None,
        },
    );
    Ok(json!({"ticket":ticket,"pending":true}))
}
fn generate_research_cuboid_mesh(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.len() >= 16 {
        return Err(error("REQUEST_LIMIT"));
    }
    if s.study.pending.values().any(|x| x.operation == "capture" || x.operation == "generate_research_cuboid_mesh") {
        return Err(error("CUBOID_REQUEST_PENDING"));
    }
    let revision = if let Some(id) = p.get("revision_id") {
        id.as_str().filter(|v| gendesign_contracts::valid_id(v)).ok_or_else(|| error("REVISION_ID_INVALID"))?.to_owned()
    } else {
        let captured = s.study.revision.as_ref().ok_or_else(|| error("CAPTURE_REQUIRED"))?;
        if s.doc.gendesign_study.as_ref() != Some(&captured.study) || crate::study::fingerprint(s).map_err(error)? != captured.geometry_fingerprint {
            return Err(error("CAPTURE_STALE"));
        }
        captured.revision_id.clone()
    };
    let path = p
        .get("path")
        .and_then(Value::as_str)
        .filter(|v| v.len() <= 4096 && std::path::Path::new(v).is_absolute())
        .ok_or_else(|| error("RESEARCH_PATH_INVALID"))?;
    solidcraft_io::vfs::check(path).map_err(error)?;
    let object = p.get("object_id").and_then(Value::as_u64).ok_or_else(|| error("CUBOID_OBJECT_INVALID"))?;
    if p.get("fractions").is_some() && p.get("divisions").is_some() {
        return Err(error("CUBOID_GRID_AMBIGUOUS"));
    }
    let fractions: Option<[Vec<f64>; 3]> = p.get("fractions").map(|v| serde_json::from_value(v.clone()).map_err(error)).transpose()?;
    let divisions: [usize; 3] = if let Some(f) = &fractions {
        for axis in f {
            if axis.len() < 2
                || axis.len() > 120_001
                || axis.first() != Some(&0.)
                || axis.last() != Some(&1.)
                || axis.iter().any(|x| !x.is_finite() || *x < 0. || *x > 1.)
                || axis.windows(2).any(|w| w[0] >= w[1])
            {
                return Err(error("CUBOID_FRACTIONS_INVALID"));
            }
        }
        f.each_ref().map(|v| v.len() - 1)
    } else {
        serde_json::from_value(p.get("divisions").cloned().ok_or_else(|| error("CUBOID_DIVISIONS_INVALID"))?).map_err(error)?
    };
    let cells = divisions.iter().try_fold(1usize, |a, b| a.checked_mul(*b)).ok_or_else(|| error("CUBOID_DIVISIONS_INVALID"))?;
    let nodes =
        divisions.iter().try_fold(1usize, |a, b| b.checked_add(1).and_then(|x| a.checked_mul(x))).ok_or_else(|| error("CUBOID_DIVISIONS_INVALID"))?;
    if divisions.contains(&0) || cells > 120_000 || nodes > 135_000 {
        return Err(error("CUBOID_DIVISIONS_INVALID"));
    }
    let host = s.study.host.as_ref().ok_or_else(|| error("SERVICE_UNAVAILABLE"))?;
    let ticket = if let Some(f) = &fractions {
        host.generate_cuboid_fractions_file(path.into(), study.project_id.clone(), revision.clone(), object, f.clone())
    } else {
        host.generate_cuboid_file(path.into(), study.project_id.clone(), revision.clone(), object, divisions)
    }
    .map_err(error)?;
    let mut expected = json!({"project_id":study.project_id,"revision_id":revision,"object_id":object,"divisions":divisions,"path":path});
    if let Some(f) = fractions {
        expected["fractions"] = json!(f);
    }
    s.study.pending.insert(
        ticket.clone(),
        Pending {
            serial: s.study.serial,
            operation: "generate_research_cuboid_mesh".into(),
            study_id: study.study_id,
            candidate: None,
            expected_revision: None,
            readiness_generation: None,
            expected_calibration: None,
            expected_boundary: Some(expected),
            boundary_generation: None,
        },
    );
    Ok(json!({"ticket":ticket,"pending":true}))
}
fn derive_research_boundary(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.len() >= 16 {
        return Err(error("REQUEST_LIMIT"));
    }
    if s.study.pending.values().any(|x| x.operation == "capture") {
        return Err(error("CAPTURE_PENDING"));
    }
    let revision = if let Some(id) = p.get("revision_id") {
        id.as_str().filter(|v| gendesign_contracts::valid_id(v)).ok_or_else(|| error("REVISION_ID_INVALID"))?.to_owned()
    } else {
        let captured = s.study.revision.as_ref().ok_or_else(|| error("CAPTURE_REQUIRED"))?;
        if s.doc.gendesign_study.as_ref() != Some(&captured.study) || crate::study::fingerprint(s).map_err(error)? != captured.geometry_fingerprint {
            return Err(error("CAPTURE_STALE"));
        }
        captured.revision_id.clone()
    };
    let path = p
        .get("path")
        .and_then(Value::as_str)
        .filter(|v| v.len() <= 4096 && std::path::Path::new(v).is_absolute())
        .ok_or_else(|| error("RESEARCH_PATH_INVALID"))?;
    solidcraft_io::vfs::check(path).map_err(error)?;
    let case = p
        .get("case_name")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty() && v.len() <= 128 && !v.chars().any(char::is_control))
        .ok_or_else(|| error("RESEARCH_CASE_INVALID"))?;
    let generation = s.study.boundary_generation.checked_add(1).ok_or_else(|| error("BOUNDARY_GENERATION_LIMIT"))?;
    let ticket = s
        .study
        .host
        .as_ref()
        .ok_or_else(|| error("SERVICE_UNAVAILABLE"))?
        .derive_rectilinear_file(path.into(), study.project_id.clone(), revision.clone(), case.into())
        .map_err(error)?;
    let expected = json!({"project_id":study.project_id,"revision_id":revision,"case_name":case});
    s.study.pending.insert(
        ticket.clone(),
        Pending {
            serial: s.study.serial,
            operation: "derive_research_boundary".into(),
            study_id: study.study_id,
            candidate: None,
            expected_revision: None,
            readiness_generation: None,
            expected_calibration: None,
            expected_boundary: Some(expected),
            boundary_generation: Some(generation),
        },
    );
    s.study.boundary_generation = generation;
    Ok(json!({"ticket":ticket,"pending":true}))
}
fn research_submit(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.len() >= 16 {
        return Err(error("REQUEST_LIMIT"));
    }
    if p.get("revision_id").is_none()
        && let Some(r) = &s.study.revision
        && (s.doc.gendesign_study.as_ref() != Some(&r.study) || crate::study::fingerprint(s).map_err(error)? != r.geometry_fingerprint)
    {
        return Err(error("CAPTURE_STALE"));
    }
    if s.study.pending.values().any(|x| x.operation == "capture") {
        return Err(error("CAPTURE_PENDING"));
    }
    let revision = p
        .get("revision_id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| s.study.revision.as_ref().map(|r| r.revision_id.clone()))
        .ok_or_else(|| error("CAPTURE_REQUIRED"))?;
    let path = p["path"].as_str().ok_or_else(|| error("RESEARCH_PATH_INVALID"))?;
    let key = p["idempotency_key"].as_str().ok_or_else(|| error("RESEARCH_KEY_INVALID"))?;
    if path.len() > 4096
        || !std::path::Path::new(path).is_absolute()
        || key.is_empty()
        || key.len() > 128
        || key.chars().any(char::is_control)
        || !gendesign_contracts::valid_id(&revision)
    {
        return Err(error("RESEARCH_SUBMISSION_INPUT_INVALID"));
    }
    let ticket = s
        .study
        .host
        .as_ref()
        .ok_or_else(|| error("SERVICE_UNAVAILABLE"))?
        .submit_research_file(path.into(), study.project_id, revision, key.into())
        .map_err(error)?;
    s.study.serial = s.study.serial.saturating_add(1);
    s.study.pending.insert(
        ticket.clone(),
        Pending {
            serial: s.study.serial,
            operation: "research_submit".into(),
            study_id: study.study_id,
            candidate: None,
            expected_revision: None,
            readiness_generation: None,
            expected_calibration: None,
            expected_boundary: None,
            boundary_generation: None,
        },
    );
    Ok(json!({"ticket":ticket,"pending":true}))
}
fn research_export(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    if s.study.pending.len() >= 16 {
        return Err(error("REQUEST_LIMIT"));
    }
    let job = s.study.research_job.clone().ok_or_else(|| error("RESEARCH_JOB_MISSING"))?;
    if s.study.research_status.as_ref().is_none_or(|status| status["job_id"] != job || status["state"] != "completed") {
        return Err(error("RESEARCH_RESULT_NOT_COMPLETE"));
    }
    let path = p["path"].as_str().ok_or_else(|| error("RESEARCH_PATH_INVALID"))?;
    if path.len() > 4096 || !std::path::Path::new(path).is_absolute() {
        return Err(error("RESEARCH_PATH_INVALID"));
    }
    solidcraft_io::vfs::check(path).map_err(error)?;
    let record = match p.get("surface_record_sha256") {
        None | Some(Value::Null) => None,
        Some(Value::String(v)) if gendesign_contracts::valid_digest(v) => Some(v.clone()),
        _ => return Err(error("SURFACE_PAIR_EXPORT_SELECTION_INVALID")),
    };
    let host = s.study.host.as_ref().ok_or_else(|| error("SERVICE_UNAVAILABLE"))?;
    let expected = json!({"job_id":job,"path":path,"surface_pair_records":record.iter().collect::<Vec<_>>()});
    let ticket = if let Some(hash) = &record {
        host.export_research_with_surface(study.project_id, study.study_id.clone(), job, path.into(), hash.clone())
    } else {
        host.export_research(study.project_id, study.study_id.clone(), job, path.into())
    }
    .map_err(error)?;
    s.study.serial = s.study.serial.saturating_add(1);
    s.study.pending.insert(
        ticket.clone(),
        Pending {
            serial: s.study.serial,
            operation: "research_export".into(),
            study_id: study.study_id,
            candidate: None,
            expected_revision: None,
            readiness_generation: None,
            expected_calibration: None,
            expected_boundary: Some(expected),
            boundary_generation: None,
        },
    );
    Ok(json!({"ticket":ticket,"pending":true}))
}
fn screen_research_job_mesh(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    let job = s.study.research_job.clone().ok_or_else(|| error("RESEARCH_JOB_MISSING"))?;
    let tolerance = p["tolerance_m"].as_f64().filter(|v| v.is_finite() && *v > 0.).ok_or_else(|| error("NEAR_NODES_TOLERANCE_INVALID"))?;
    let status = s
        .study
        .research_status
        .as_ref()
        .filter(|v| v["job_id"] == job && v["project_id"] == study.project_id && v["study_id"] == study.study_id)
        .ok_or_else(|| error("RESEARCH_STATUS_REQUIRED"))?;
    let revision =
        status["revision_id"].as_str().filter(|v| gendesign_contracts::valid_id(v)).ok_or_else(|| error("RESEARCH_STATUS_REQUIRED"))?.to_owned();
    let input =
        status["input_sha256"].as_str().filter(|v| gendesign_contracts::valid_digest(v)).ok_or_else(|| error("RESEARCH_STATUS_REQUIRED"))?.to_owned();
    let expected = json!({"project_id":study.project_id,"study_id":study.study_id,"job_id":job,"revision_id":revision,"input_sha256":input,"tolerance_m":tolerance});
    let project = study.project_id.clone();
    let request_job = job.clone();
    let response = dispatch(
        s,
        "screen_research_job_mesh",
        Box::new(move || Ok(Request::ResearchScreenJobMesh { project_id: project, job_id: request_job, tolerance_m: tolerance })),
    )?;
    let ticket = response["ticket"].as_str().ok_or_else(|| error("TICKET_MISSING"))?;
    s.study.pending.get_mut(ticket).ok_or_else(|| error("TICKET_UNKNOWN"))?.expected_boundary = Some(expected);
    Ok(response)
}
fn research_status(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    let job = p["job_id"].as_str().map(str::to_owned).or_else(|| s.study.research_job.clone()).ok_or_else(|| error("RESEARCH_JOB_MISSING"))?;
    if !gendesign_contracts::valid_id(&job) {
        return Err(error("RESEARCH_JOB_INVALID"));
    }
    dispatch(s, "research_status", Box::new(move || Ok(Request::ResearchStatus { project_id: study.project_id, job_id: job })))
}
fn research_cancel(s: &mut Session, _: &Value) -> Result<Value> {
    let study = definition(s)?;
    let job = s.study.research_job.clone().ok_or_else(|| error("RESEARCH_JOB_MISSING"))?;
    dispatch(s, "research_cancel", Box::new(move || Ok(Request::ResearchCancel { project_id: study.project_id, job_id: job })))
}
fn research_retry(s: &mut Session, _: &Value) -> Result<Value> {
    let study = definition(s)?;
    let job = s.study.research_job.clone().ok_or_else(|| error("RESEARCH_JOB_MISSING"))?;
    if s.study.research_status.as_ref().is_none_or(|status| status["job_id"] != job || status["state"] != "interrupted") {
        return Err(error("RESEARCH_JOB_NOT_INTERRUPTED"));
    }
    dispatch(s, "research_retry", Box::new(move || Ok(Request::ResearchRetry { project_id: study.project_id, job_id: job })))
}
fn solve(s: &mut Session, p: &Value) -> Result<Value> {
    if p.get("revision_id").is_none()
        && let Some(r) = &s.study.revision
        && (s.doc.gendesign_study.as_ref() != Some(&r.study) || crate::study::fingerprint(s).map_err(error)? != r.geometry_fingerprint)
    {
        return Err(error("CAPTURE_STALE: capture the current inputs before submission"));
    }
    if s.study.pending.values().any(|p| p.operation == "capture") {
        return Err(error("CAPTURE_PENDING"));
    }
    let study = definition(s)?;
    let revision = p
        .get("revision_id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| s.study.revision.as_ref().map(|r| r.revision_id.clone()))
        .ok_or_else(|| error("CAPTURE_REQUIRED"))?;
    let key = p.get("idempotency_key").and_then(Value::as_str).ok_or_else(|| error("idempotency_key is required"))?.to_owned();
    let delay = p.get("delay_ms").and_then(Value::as_u64).unwrap_or(2000);
    dispatch(
        s,
        "submit",
        Box::new(move || Ok(Request::Submit { project_id: study.project_id, revision_id: revision, idempotency_key: key, delay_ms: delay })),
    )
}
fn generate(s: &mut Session, p: &Value) -> Result<Value> {
    use gendesign_contracts::generation::{GenerationLimits, GenerationRequest};
    if p.get("revision_id").is_none()
        && let Some(r) = &s.study.revision
        && (s.doc.gendesign_study.as_ref() != Some(&r.study) || crate::study::fingerprint(s).map_err(error)? != r.geometry_fingerprint)
    {
        return Err(error("CAPTURE_STALE: capture the current inputs before submission"));
    }
    if s.study.pending.values().any(|p| p.operation == "capture") {
        return Err(error("CAPTURE_PENDING"));
    }
    if p.get("revision_id").is_none() && s.study.revision.is_none() {
        return Err(error("CAPTURE_REQUIRED: capture the design before generating"));
    }
    let study = definition(s)?;
    // Without an explicit request, the study's generation setup is the request.
    let request: GenerationRequest = match p.get("request") {
        Some(r) => serde_json::from_value(r.clone()).map_err(error)?,
        None => generation_setup::request(s)?,
    };
    request.validate().map_err(error)?;
    let limits: Option<GenerationLimits> = p.get("limits").cloned().map(serde_json::from_value).transpose().map_err(error)?;
    if let Some(l) = &limits {
        l.validate().map_err(error)?;
    }
    let revision = p
        .get("revision_id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| s.study.revision.as_ref().map(|r| r.revision_id.clone()))
        .ok_or_else(|| error("CAPTURE_REQUIRED"))?;
    let key = p.get("idempotency_key").and_then(Value::as_str).map(str::to_owned).unwrap_or_else(|| {
        gendesign_contracts::digest(
            &gendesign_contracts::canonical(&json!({"revision":revision,"request":request,"limits":limits})).unwrap_or_default(),
        )
    });
    dispatch(
        s,
        "generation_submit",
        Box::new(move || {
            Ok(Request::GenerationSubmit {
                project_id: study.project_id,
                revision_id: revision,
                idempotency_key: key,
                request: Box::new(request),
                limits,
            })
        }),
    )
}
fn generation_progress(s: &mut Session, p: &Value) -> Result<Value> {
    let req = Request::GenerationProgress { project_id: definition(s)?.project_id, job_id: job(s, p)? };
    dispatch(s, "generation_progress", Box::new(move || Ok(req)))
}
fn generation_resume(s: &mut Session, p: &Value) -> Result<Value> {
    let req = Request::GenerationResume { project_id: definition(s)?.project_id, job_id: job(s, p)? };
    dispatch(s, "retry", Box::new(move || Ok(req)))
}
fn status(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    let operation = p.get("operation").and_then(Value::as_str).unwrap_or("status");
    let req = match operation {
        "jobs" => Request::Jobs { project_id: study.project_id, study_id: study.study_id },
        "revisions" => Request::Revisions { project_id: study.project_id, study_id: study.study_id },
        "events" => Request::Events { project_id: study.project_id, job_id: job(s, p)?, after: p.get("after").and_then(Value::as_u64).unwrap_or(0) },
        "retry" => Request::Retry { project_id: study.project_id, job_id: job(s, p)? },
        "status" => Request::Status { project_id: study.project_id, job_id: job(s, p)? },
        _ => return Err(error("OPERATION_UNSUPPORTED")),
    };
    dispatch(s, operation, Box::new(move || Ok(req)))
}
fn cancel(s: &mut Session, p: &Value) -> Result<Value> {
    let req = Request::Cancel { project_id: definition(s)?.project_id, job_id: job(s, p)? };
    dispatch(s, "cancel", Box::new(move || Ok(req)))
}
fn results(s: &mut Session, p: &Value) -> Result<Value> {
    let req = Request::Results { project_id: definition(s)?.project_id, job_id: job(s, p)? };
    dispatch(s, "results", Box::new(move || Ok(req)))
}
fn import(s: &mut Session, p: &Value) -> Result<Value> {
    // A chosen outcome of the list becomes the current candidate first.
    if let Some(job) = p.get("job_id").and_then(Value::as_str) {
        let (c, r) = s.study.outcomes.get(job).cloned().ok_or_else(|| error("OUTCOME_UNKNOWN: list the outcomes first"))?;
        s.study.job = Some(job.to_owned());
        s.study.candidate = Some(c);
        s.study.candidate_revision = Some(r);
    }
    let c = s.study.candidate.clone().ok_or_else(|| error("CANDIDATE_MISSING"))?;
    let req = Request::Artifact { project_id: definition(s)?.project_id, digest: c.geometry.digest };
    dispatch(s, "import", Box::new(move || Ok(req)))
}
fn export(s: &mut Session, p: &Value) -> Result<Value> {
    let study = definition(s)?;
    let c = s.study.candidate.clone().ok_or_else(|| error("CANDIDATE_MISSING"))?;
    let req = Request::Export { project_id: study.project_id, candidate_id: c.candidate_id.clone() };
    if let Some(path) = p.get("path").and_then(Value::as_str) {
        solidcraft_io::vfs::check(path).map_err(error)?;
        let ticket = s.study.host.as_ref().ok_or_else(|| error("SERVICE_UNAVAILABLE"))?.export(req, path.into()).map_err(error)?;
        s.study.pending.insert(
            ticket.clone(),
            Pending {
                serial: s.study.serial,
                operation: "export_file".into(),
                study_id: study.study_id,
                candidate: Some(c),
                expected_revision: None,
                readiness_generation: None,
                expected_calibration: None,
                expected_boundary: None,
                boundary_generation: None,
            },
        );
        Ok(json!({"ticket":ticket,"pending":true}))
    } else {
        dispatch(s, "export", Box::new(move || Ok(req)))
    }
}
fn poll(s: &mut Session, p: &Value) -> Result<Value> {
    let ticket = p.get("ticket").and_then(Value::as_str).ok_or_else(|| error("ticket required"))?;
    let pending = s.study.pending.get(ticket).cloned().ok_or_else(|| error("TICKET_UNKNOWN"))?;
    let reply = s.study.host.as_ref().and_then(|h| h.poll(ticket));
    let Some(reply) = reply else { return Ok(json!({"pending":true,"ticket":ticket})) };
    s.study.pending.remove(ticket);
    if s.doc.gendesign_study.as_ref().map(|d| &d.study_id) != Some(&pending.study_id) {
        return Err(error("DOCUMENT_CHANGED"));
    }
    if pending.serial != s.study.serial
        && !matches!(pending.operation.as_str(), "generate_research_cuboid_mesh" | "generate_research_indexed_voxel" | "prepare_research_input")
    {
        return Ok(json!({"pending":false,"ticket":ticket,"superseded":true}));
    }
    if pending.operation == "analysis_preflight" && pending.readiness_generation != Some(s.study.readiness_generation) {
        return Ok(json!({"pending":false,"ticket":ticket,"superseded":true}));
    }
    if pending.operation == "derive_research_boundary" && pending.boundary_generation != Some(s.study.boundary_generation) {
        return Ok(json!({"pending":false,"ticket":ticket,"superseded":true}));
    }
    let mut result = reply.map_err(error)?;
    match pending.operation.as_str() {
        "list_surface_pair_history" => {
            let expected = pending.expected_boundary.as_ref().ok_or_else(|| error("SURFACE_PAIR_HISTORY_CONTEXT_MISSING"))?;
            if result["schema_version"] != 1
                || ["project_id", "revision_id"].iter().any(|key| result.get(*key) != expected.get(*key))
                || result["analysis_admitted"] != false
                || result["qualification"] != "research_only_unqualified"
            {
                return Err(error("SURFACE_PAIR_HISTORY_INVALID"));
            }
            let records = result["records"].as_array().filter(|v| v.len() <= 128).ok_or_else(|| error("SURFACE_PAIR_HISTORY_INVALID"))?;
            let mut seen = std::collections::BTreeSet::new();
            for item in records {
                let hash = item["record_sha256"]
                    .as_str()
                    .filter(|v| gendesign_contracts::valid_digest(v))
                    .ok_or_else(|| error("SURFACE_PAIR_HISTORY_INVALID"))?;
                let record = &item["record"];
                let stored = &record["result"];
                if !seen.insert(hash.to_owned())
                    || gendesign_contracts::digest(&gendesign_contracts::canonical(record).map_err(error)?) != hash
                    || record["schema_version"] != 1
                    || record["kind"] != "research_surface_pair_diagnostic"
                    || record["algorithm"] != "exact_dyadic_surface_pairs_v1"
                    || ["project_id", "revision_id"].iter().any(|key| stored.get(*key) != expected.get(*key))
                    || ["source_surface_sha256", "face_map_sha256"]
                        .iter()
                        .any(|key| expected[*key].as_str().is_some_and(|v| stored[*key].as_str() != Some(v)))
                    || stored["analysis_admitted"] != false
                    || stored["diagnostic"]["analysis_ready"] != false
                {
                    return Err(error("SURFACE_PAIR_HISTORY_INVALID"));
                }
            }
            s.study.surface_pair_history = Some(result.clone());
            s.study.surface_pair_history_study_id = Some(pending.study_id.clone());
        }
        "research_surface_pairs" => {
            let expected = pending.expected_boundary.as_ref().ok_or_else(|| error("SURFACE_PAIR_CONTEXT_MISSING"))?;
            let d = &result["diagnostic"];
            let triangles = d["triangle_count"].as_u64().filter(|n| (1..=100_000).contains(n));
            let candidates = d["aabb_candidate_pairs"].as_u64().filter(|n| *n <= 1_000_000);
            let valid_first = d["first_intersections"].as_array().is_some_and(|v| {
                v.len() <= 25
                    && d["intersecting_pairs"].as_u64().is_some_and(|n| v.len() as u64 <= n)
                    && v.iter().all(|pair| {
                        pair.as_array().is_some_and(|p| {
                            p.len() == 2 && p[0].as_u64().zip(p[1].as_u64()).zip(triangles).is_some_and(|((a, b), n)| a < b && b < n)
                        })
                    })
            });
            if ["project_id", "revision_id", "object_id", "work_budget"].iter().any(|key| result.get(*key) != expected.get(*key))
                || ["source_surface_sha256", "face_map_sha256"]
                    .iter()
                    .any(|key| expected[*key].as_str().is_some_and(|v| result[*key].as_str() != Some(v)))
                || ["source_surface_sha256", "face_map_sha256", "inspection_sha256"]
                    .iter()
                    .any(|key| result[*key].as_str().is_none_or(|v| !gendesign_contracts::valid_digest(v)))
                || result["record_sha256"].as_str().is_some_and(|v| !gendesign_contracts::valid_digest(v))
                || (!result["record_sha256"].is_null() && result["record_sha256"].as_str().is_none())
                || result["schema_version"] != 1
                || result["analysis_admitted"] != false
                || result["qualification"] != "research_only_unqualified"
                || d["analysis_ready"] != false
                || d["qualification"] != "research_only_exact_parsed_binary64"
                || d["broad_phase"] != "spatial_hierarchy"
                || d["work_limit"] != expected["work_budget"]
                || d["sweep_visits"].as_u64().zip(expected["work_budget"].as_u64()).is_none_or(|(n, limit)| n > limit)
                || triangles.is_none()
                || candidates.is_none()
                || d["shared_pairs"].as_u64().zip(candidates).is_none_or(|(n, c)| n > c)
                || d["intersecting_pairs"].as_u64().zip(candidates).is_none_or(|(n, c)| n > c)
                || !valid_first
            {
                return Err(error("SURFACE_PAIR_RESPONSE_INVALID"));
            }
            s.study.surface_pairs = Some(result.clone());
            s.study.surface_pairs_study_id = Some(pending.study_id.clone());
        }
        "list_research_objects" => {
            let expected = pending.expected_boundary.as_ref().ok_or_else(|| error("OBJECT_CATALOG_CONTEXT_MISSING"))?;
            if ["project_id", "revision_id"].iter().any(|key| result.get(*key) != expected.get(*key))
                || result["analysis_admitted"] != false
                || result["qualification"] != "research_only_unqualified"
                || result["status"] != "captured_object_catalog"
                || ["face_map_sha256", "source_surface_sha256"]
                    .iter()
                    .any(|key| result[*key].as_str().is_none_or(|v| !gendesign_contracts::valid_digest(v)))
                || result["objects"].as_array().is_none_or(|items| {
                    items
                        .iter()
                        .any(|v| v["object_id"].as_u64().is_none() || v["bodies"].as_array().is_none_or(|b| b.iter().any(|x| x.as_str().is_none())))
                })
            {
                return Err(error("OBJECT_CATALOG_RESPONSE_INVALID"));
            }
            s.study.captured_objects = Some(result.clone());
            s.study.captured_objects_study_id = Some(pending.study_id.clone());
        }
        "prepare_research_input" => {
            let expected = pending.expected_boundary.as_ref().ok_or_else(|| error("PREPARATION_CONTEXT_MISSING"))?;
            if ["project_id", "revision_id", "path"].iter().any(|key| result.get(*key) != expected.get(*key))
                || result["analysis_admitted"] != false
                || result["qualification"] != "research_only_unqualified"
                || result["status"] != "research_input_file_created"
                || result["input_sha256"].as_str().is_none_or(|v| !gendesign_contracts::valid_digest(v))
            {
                return Err(error("PREPARATION_RESPONSE_INVALID"));
            }
            if let Some(tolerance) = expected["mesh_tolerance_m"].as_f64()
                && (result["mesh_screen_policy"]["schema_version"] != 1
                    || result["mesh_screen_policy"]["near_node_tolerance_m"].as_f64() != Some(tolerance))
            {
                return Err(error("PREPARATION_RESPONSE_INVALID"));
            }
            if expected["require_rectilinear_partition"] == true && result["mesh_screen_policy"]["require_rectilinear_partition"] != true {
                return Err(error("PREPARATION_RESPONSE_INVALID"));
            }
            if expected["require_cell_injectivity"] == true && result["mesh_screen_policy"]["require_cell_injectivity"] != true {
                return Err(error("PREPARATION_RESPONSE_INVALID"));
            }
            if expected["include_captured_cuboid_guard"] == true && result["captured_cuboid_guard"] != true {
                return Err(error("PREPARATION_RESPONSE_INVALID"));
            }
            if expected["cuboid"] == true
                && (result["geometry_scope"] != "captured_cuboid_tessellation_only"
                    || ["mesh_sha256", "parsed_spec_sha256", "face_map_sha256", "source_surface_sha256"]
                        .iter()
                        .any(|key| result[*key].as_str().is_none_or(|v| !gendesign_contracts::valid_digest(v)))
                    || result["object_id"].as_u64().is_none())
            {
                return Err(error("PREPARATION_RESPONSE_INVALID"));
            }
            s.study.prepared_input = Some(result.clone());
            s.study.prepared_input_study_id = Some(pending.study_id.clone());
        }
        "screen_research_job_mesh" => {
            let expected = pending.expected_boundary.as_ref().ok_or_else(|| error("MESH_SCREEN_CONTEXT_MISSING"))?;
            let topology = &result["topology"];
            let near = &result["near_nodes"];
            let jac = &result["result"];
            let cells = topology["cells"].as_u64().filter(|v| *v > 0).ok_or_else(|| error("MESH_SCREEN_RESPONSE_INVALID"))?;
            let positive = jac["strictly_positive_cells"].as_u64().ok_or_else(|| error("MESH_SCREEN_RESPONSE_INVALID"))?;
            let inconclusive = jac["inconclusive_cells"].as_u64().ok_or_else(|| error("MESH_SCREEN_RESPONSE_INVALID"))?;
            let coincident = topology["exact_coincident_extra_nodes"].as_u64().ok_or_else(|| error("MESH_SCREEN_RESPONSE_INVALID"))?;
            let exact = near["exact_pairs"].as_u64().ok_or_else(|| error("MESH_SCREEN_RESPONSE_INVALID"))?;
            let nonzero = near["nonzero_pairs_within_tolerance"].as_u64().ok_or_else(|| error("MESH_SCREEN_RESPONSE_INVALID"))?;
            let combinatorial = topology["combinatorial_checks_passed"].as_bool().ok_or_else(|| error("MESH_SCREEN_RESPONSE_INVALID"))?;
            let passed = combinatorial && coincident == 0 && exact == 0 && nonzero == 0 && inconclusive == 0;
            if ["project_id", "study_id", "job_id", "revision_id", "input_sha256"].iter().any(|key| result.get(*key) != expected.get(*key))
                || near["tolerance_m"] != expected["tolerance_m"]
                || result["analysis_admitted"] != false
                || result["qualification"] != "research_only_unqualified"
                || result["screen_passed"].as_bool() != Some(passed)
                || jac["cells"].as_u64() != Some(cells)
                || positive.checked_add(inconclusive) != Some(cells)
                || topology["nodes"].as_u64().is_none_or(|n| n == 0 || near["node_count"].as_u64() != Some(n))
                || result["mesh_sha256"].as_str().is_none_or(|v| !gendesign_contracts::valid_digest(v))
                || result["mesh_sha256"] != result["mesh_bytes_sha256"]
            {
                return Err(error("MESH_SCREEN_RESPONSE_INVALID"));
            }
            let study = definition(s)?;
            result["host_revision_status"] = json!(match &s.study.revision {
                None => "unknown",
                Some(revision)
                    if result["revision_id"] == revision.revision_id
                        && revision.study == study
                        && crate::study::fingerprint(s).ok().as_deref() == Some(&revision.geometry_fingerprint) =>
                    "current",
                Some(_) => "historical_or_changed",
            });
        }
        "screen_research_mesh" => {
            let expected = pending.expected_boundary.as_ref().ok_or_else(|| error("MESH_SCREEN_CONTEXT_MISSING"))?;
            let topology = &result["topology"];
            let near = &result["near_nodes"];
            let jac = &result["result"];
            let passed = topology["combinatorial_checks_passed"].as_bool().ok_or_else(|| error("MESH_SCREEN_RESPONSE_INVALID"))?
                && topology["exact_coincident_extra_nodes"].as_u64() == Some(0)
                && near["exact_pairs"].as_u64() == Some(0)
                && near["nonzero_pairs_within_tolerance"].as_u64() == Some(0)
                && jac["inconclusive_cells"].as_u64() == Some(0);
            let cells = topology["cells"].as_u64().ok_or_else(|| error("MESH_SCREEN_RESPONSE_INVALID"))?;
            let positive = jac["strictly_positive_cells"].as_u64().ok_or_else(|| error("MESH_SCREEN_RESPONSE_INVALID"))?;
            let inconclusive = jac["inconclusive_cells"].as_u64().ok_or_else(|| error("MESH_SCREEN_RESPONSE_INVALID"))?;
            if cells == 0
                || jac["cells"].as_u64() != Some(cells)
                || positive.checked_add(inconclusive) != Some(cells)
                || topology["nodes"].as_u64().is_none_or(|n| n == 0 || near["node_count"].as_u64() != Some(n))
                || result["path"] != expected["path"]
                || near["tolerance_m"] != expected["tolerance_m"]
                || result["analysis_admitted"] != false
                || result["qualification"] != "research_only_unqualified"
                || result["screen_passed"].as_bool() != Some(passed)
                || ["input_sha256", "mesh_sha256"].iter().any(|key| result[*key].as_str().is_none_or(|v| !gendesign_contracts::valid_digest(v)))
                || topology["exact_coincident_extra_nodes"].as_u64().is_none()
                || near["exact_pairs"].as_u64().is_none()
                || near["nonzero_pairs_within_tolerance"].as_u64().is_none()
                || jac["inconclusive_cells"].as_u64().is_none()
            {
                return Err(error("MESH_SCREEN_RESPONSE_INVALID"));
            }
            result["study_context_id"] = json!(pending.study_id);
        }
        "inspect_support_footprint" => {
            let expected = pending.expected_boundary.as_ref().ok_or_else(|| error("FOOTPRINT_CONTEXT_MISSING"))?;
            if ["project_id", "revision_id", "preparation_path", "preparation_case_name"].iter().any(|key| result.get(*key) != expected.get(*key))
                || result["analysis_admitted"] != false
                || result["qualification"] != "research_only_unqualified"
                || result["status"] != "planar_support_node_distances_only"
                || result["support_request_sha256"].as_str().is_none_or(|v| !gendesign_contracts::valid_digest(v))
                || result["footprint"]["summary"]["max_distance_m"].as_f64().is_none_or(|v| !v.is_finite() || v < 0.)
            {
                return Err(error("FOOTPRINT_RESPONSE_INVALID"));
            }
            s.study.support_footprint = Some(result.clone());
            s.study.support_footprint_study_id = Some(pending.study_id.clone());
        }
        "generate_research_indexed_voxel" => {
            let expected = pending.expected_boundary.as_ref().ok_or_else(|| error("VOXEL_CONTEXT_MISSING"))?;
            if ["project_id", "revision_id", "object_id", "grid_dimensions", "path"].iter().any(|key| result.get(*key) != expected.get(*key))
                || result["analysis_admitted"] != false
                || result["qualification"] != "research_only_unqualified"
                || result["status"] != "mesh_file_created"
                || result["mesh_sha256"].as_str().is_none_or(|v| !gendesign_contracts::valid_digest(v))
            {
                return Err(error("VOXEL_RESPONSE_INVALID"));
            }
            s.study.generated_mesh = Some(result.clone());
            s.study.generated_mesh_study_id = Some(pending.study_id.clone());
        }
        "generate_research_cuboid_mesh" => {
            let expected = pending.expected_boundary.as_ref().ok_or_else(|| error("CUBOID_CONTEXT_MISSING"))?;
            if ["project_id", "revision_id", "object_id", "divisions", "path"].iter().any(|key| result.get(*key) != expected.get(*key))
                || result["analysis_admitted"] != false
                || result["qualification"] != "research_only_unqualified"
                || result["status"] != "mesh_file_created"
                || result["mesh_sha256"].as_str().is_none_or(|v| !gendesign_contracts::valid_digest(v))
            {
                return Err(error("CUBOID_RESPONSE_INVALID"));
            }
            if expected.get("fractions").is_some() && result.get("fractions") != expected.get("fractions") {
                return Err(error("CUBOID_RESPONSE_INVALID"));
            }
            s.study.generated_mesh = Some(result.clone());
            s.study.generated_mesh_study_id = Some(pending.study_id.clone());
        }
        "derive_research_boundary" => {
            let expected = pending.expected_boundary.as_ref().ok_or_else(|| error("RECTILINEAR_CONTEXT_MISSING"))?;
            if ["project_id", "revision_id", "case_name"].iter().any(|key| result.get(*key) != expected.get(*key))
                || result["analysis_admitted"] != false
                || result["qualification"] != "research_only_unqualified"
                || result["boundary"]["analysis_ready"] != false
                || result["mesh_sha256"].as_str().is_none_or(|v| !gendesign_contracts::valid_digest(v))
            {
                return Err(error("RECTILINEAR_RESPONSE_INVALID"));
            }
            s.study.derived_boundary = Some(result.clone());
            s.study.derived_boundary_study_id = Some(pending.study_id.clone());
        }
        "calibration_preflight" => {
            let expected = pending.expected_calibration.as_ref().ok_or_else(|| error("CALIBRATION_PREFLIGHT_CONTEXT_MISSING"))?;
            if ["project_id", "revision_id", "dataset_id", "material_to_part", "claimed_envelope"]
                .iter()
                .any(|key| result.get(*key) != expected.get(*key))
                || result["admitted"] != false
                || result["analysis_available"] != false
                || result["status"] != "claim_screen_only"
                || result["envelope_basis"] != "caller_claim_not_verified_or_derived"
                || result["measurement_provenance"] != "unverified"
            {
                return Err(error("CALIBRATION_PREFLIGHT_IDENTITY_OR_ADMISSION_INVALID"));
            }
        }
        "analysis_preflight" => {
            if result["revision_id"].as_str() != pending.expected_revision.as_deref()
                || result["admitted"] != false
                || result["analysis_available"] != false
                || result["status"] != "experimental_preflight_only"
            {
                return Err(error("PREFLIGHT_IDENTITY_OR_ADMISSION_INVALID"));
            }
            s.study.readiness = Some(result.clone());
            s.study.readiness_study_id = Some(pending.study_id.clone());
        }
        "capture" => {
            s.study.revision = Some(serde_json::from_value::<Revision>(result.clone()).map_err(error)?);
        }
        "submit" => {
            s.study.job = result["job_id"].as_str().map(str::to_owned);
            s.study.candidate = None;
            s.study.candidate_revision = None;
            s.study.job_status = None;
        }
        "generation_submit" => {
            s.study.job = result["job_id"].as_str().map(str::to_owned);
            s.study.generation_job = s.study.job.clone();
            s.study.generation_progress = None;
            s.study.candidate = None;
            s.study.candidate_revision = None;
            s.study.job_status = None;
        }
        "generation_progress" => {
            if result["job"]["job_id"].as_str() == s.study.generation_job.as_deref() {
                s.study.job_status = Some(result["job"].clone());
            }
            s.study.generation_progress = Some(result.clone());
        }
        "jobs" => {
            s.study.generation_jobs =
                result["jobs"].as_array().map(|v| v.iter().filter(|j| j["generation"] == true).cloned().collect()).unwrap_or_default();
            if s.study.generation_job.is_none() {
                s.study.generation_job = s.study.generation_jobs.last().and_then(|j| j["job_id"].as_str()).map(str::to_owned);
            }
            let old_job = s.study.job.clone();
            s.study.job_status = result["jobs"].as_array().and_then(|v| v.last()).cloned();
            s.study.job = s.study.job_status.as_ref().and_then(|v| v["job_id"].as_str()).map(str::to_owned);
            if old_job != s.study.job {
                s.study.candidate = None;
                s.study.candidate_revision = None;
            }
        }
        "status" | "cancel" | "retry" => {
            s.study.job_status = Some(result.clone());
        }
        "revisions" => {
            s.study.revision =
                result["revisions"].as_array().and_then(|v| v.last()).cloned().map(serde_json::from_value).transpose().map_err(error)?;
        }
        "results" => {
            s.study.job = result["job"]["job_id"].as_str().map(str::to_owned);
            s.study.job_status = Some(result["job"].clone());
            if !result["candidate"].is_null() {
                let c: Candidate = serde_json::from_value(result["candidate"].clone()).map_err(error)?;
                let revision: Revision = serde_json::from_value(result["revision"].clone()).map_err(error)?;
                if revision.revision_id != c.revision_id || result["job"]["job_id"] != c.job_id || revision.study.study_id != definition(s)?.study_id
                {
                    return Err(error("CANDIDATE_REVISION_MISMATCH"));
                }
                if c.generation.is_some() {
                    s.study.outcomes.insert(c.job_id.clone(), (c.clone(), revision.clone()));
                }
                s.study.candidate_revision = Some(revision);
                s.study.candidate = Some(c);
            }
        }
        "import" => {
            let bytes: Vec<u8> = serde_json::from_value(result["bytes"].clone()).map_err(error)?;
            let c = pending.candidate.as_ref().ok_or_else(|| error("CANDIDATE_MISSING"))?;
            if gendesign_contracts::digest(&bytes) != c.geometry.digest {
                return Err(error("ARTIFACT_CORRUPT"));
            }
            let feature = solidcraft_io::mesh_import_feature(&bytes, "candidate.3mf")?;
            let label = if c.generation.is_some() {
                "Generated outcome — nominal strength screen, not print tested"
            } else {
                "Stage 1 mock outcome — unvalidated"
            };
            s.doc_mut().add_feature(feature.kind, Some(label))?;
        }
        "research_submit" | "research_status" => {
            let study = definition(s)?;
            if result["project_id"] != study.project_id
                || result["study_id"] != study.study_id
                || result["analysis_admitted"] != false
                || result["qualification"] != "research_only_unqualified"
                || result["job_id"].as_str().is_none_or(|v| !gendesign_contracts::valid_id(v))
            {
                return Err(error("RESEARCH_JOB_STUDY_MISMATCH"));
            }
            s.study.research_job = result["job_id"].as_str().map(str::to_owned);
            s.study.research_status = Some(result.clone());
        }
        "research_export" => {
            let study = definition(s)?;
            if result["project_id"] != study.project_id
                || result["study_id"] != study.study_id
                || result["analysis_admitted"] != false
                || result["qualification"] != "research_only_unqualified"
                || result["verified"] != true
            {
                return Err(error("RESEARCH_EXPORT_STUDY_MISMATCH"));
            }
            let expected = pending.expected_boundary.as_ref().ok_or_else(|| error("RESEARCH_EXPORT_CONTEXT_MISSING"))?;
            if result["job_id"] != expected["job_id"]
                || result["path"] != expected["path"]
                || result["surface_pair_records"] != expected["surface_pair_records"]
            {
                return Err(error("RESEARCH_EXPORT_SELECTION_MISMATCH"));
            }
        }
        "research_cancel" | "research_retry" => {
            if result["qualification"] != "research_only_unqualified" || result["job_id"].as_str() != s.study.research_job.as_deref() {
                return Err(error("RESEARCH_JOB_MISMATCH"));
            }
            if pending.operation == "research_retry" && result["state"] != "queued" {
                return Err(error("RESEARCH_RETRY_RESPONSE_INVALID"));
            }
            s.study.research_status = Some(result.clone());
        }
        "inspect_research_cuboid"
        | "inspect_research_summary"
        | "inspect_research_field"
        | "inspect_research_displacement_extrema"
        | "inspect_research_stress_extrema" => {
            let study = definition(s)?;
            if result["project_id"] != study.project_id
                || result["study_id"] != study.study_id
                || result["analysis_admitted"] != false
                || result["qualification"] != "research_only_unqualified"
            {
                return Err(error("RESEARCH_BUNDLE_STUDY_MISMATCH"));
            }
            let expected = pending.expected_boundary.as_ref().ok_or_else(|| error("RESEARCH_INSPECTION_CONTEXT_MISSING"))?;
            if result["bundle_path"] != expected["bundle_path"] {
                return Err(error("RESEARCH_INSPECTION_PATH_MISMATCH"));
            }
            if pending.operation == "inspect_research_cuboid"
                && pending.expected_boundary.as_ref().and_then(|v| v["object_id"].as_u64()) != result["object_id"].as_u64()
            {
                return Err(error("RESEARCH_BUNDLE_OBJECT_MISMATCH"));
            }
            if pending.operation != "inspect_research_cuboid" {
                let expected = pending.expected_boundary.as_ref().ok_or_else(|| error("RESEARCH_INSPECTION_CONTEXT_MISSING"))?;
                if result["case_id"] != expected["case_id"]
                    || (pending.operation == "inspect_research_field"
                        && (result["quantity"] != expected["quantity"] || result["record_index"] != expected["record_index"]))
                {
                    return Err(error("RESEARCH_INSPECTION_SELECTION_MISMATCH"));
                }
            }
            let status = match &s.study.revision {
                None => "unknown",
                Some(revision)
                    if result["revision_id"] == revision.revision_id
                        && revision.study == study
                        && crate::study::fingerprint(s).ok().as_deref() == Some(&revision.geometry_fingerprint) =>
                {
                    "current"
                }
                Some(_) => "historical_or_changed",
            };
            result["host_revision_status"] = json!(status);
        }
        _ => {}
    }
    s.study.last = if pending.operation == "import" {
        json!({"imported":true,"evidence":"not_run"})
    } else if pending.operation == "export" {
        json!({"candidate_id":result["candidate"]["candidate_id"],"export_bundle_available":true})
    } else {
        result.clone()
    };
    Ok(json!({"pending":false,"ticket":ticket,"operation":pending.operation,"result":result,"historical":crate::study::historical(s)}))
}

fn bind(s: &mut Session, p: &Value) -> Result<Value> {
    use gendesign_contracts::{LoadCase, Region, RegionRole};
    let mut study = definition(s)?;
    let role: RegionRole = serde_json::from_value(p.get("role").cloned().ok_or_else(|| error("role required"))?).map_err(error)?;
    let force: [f64; 3] = serde_json::from_value(p.get("force_n").cloned().unwrap_or(json!([0, 0, 0]))).map_err(error)?;
    let selected = s.selection.clone();
    let mut count = 0;
    for sel in selected {
        if let crate::Sel::Face { body, index, .. } = sel {
            let reply = s.execute("model.faces", &json!({"body":body}))?;
            let face = reply["faces"]
                .as_array()
                .and_then(|fs| fs.iter().find(|f| f["index"].as_u64() == Some(index as u64)))
                .ok_or_else(|| error("FACE_MISSING"))?;
            if face["exact"] != true {
                return Err(error("REGION_AMBIGUOUS"));
            }
            let name = format!("interface-{}", study.regions.len() + 1);
            study.regions.push(Region {
                name: name.clone(),
                body,
                face: face["name"].as_str().ok_or_else(|| error("FACE_UNNAMED"))?.into(),
                role: role.clone(),
            });
            // A support is a region only: it holds every load case, so it no
            // longer gets a load case of its own (Stage 3 M4). Load cases are
            // grouped with their supports in the generation request.
            if role == RegionRole::Load {
                study.load_cases.push(LoadCase { name: name.clone(), region: name, force_n: force, fixed_dofs: [false; 3] });
            }
            count += 1;
        }
    }
    if count == 0 {
        return Err(error("SELECT_FACES_FIRST"));
    }
    study.validate_for_capture().map_err(error)?;
    s.doc_mut().gendesign_study = Some(study);
    Ok(crate::study::describe(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};
    #[derive(Default)]
    struct FakeHost {
        replies: Mutex<BTreeMap<String, std::result::Result<Value, String>>>,
        requests: Mutex<Vec<Request>>,
    }
    impl crate::study::Host for FakeHost {
        fn generate_indexed_voxel_file(
            &self,
            _path: String,
            _project: String,
            _revision: String,
            _object: u64,
            _spacing: f64,
            _dimensions: [usize; 3],
        ) -> std::result::Result<String, String> {
            Ok(gendesign_contracts::id())
        }
        fn inspect_support_footprint_file(
            &self,
            _path: String,
            _project: String,
            _revision: String,
            _case: String,
        ) -> std::result::Result<String, String> {
            Ok(gendesign_contracts::id())
        }
        fn generate_cuboid_fractions_file(
            &self,
            _path: String,
            _project: String,
            _revision: String,
            _object: u64,
            _fractions: [Vec<f64>; 3],
        ) -> std::result::Result<String, String> {
            Ok(gendesign_contracts::id())
        }
        fn export_research_with_surface(
            &self,
            _project: String,
            _study: String,
            _job: String,
            _destination: String,
            _record: String,
        ) -> std::result::Result<String, String> {
            Ok(gendesign_contracts::id())
        }
        fn submit_research_file(&self, _path: String, _project: String, _revision: String, _key: String) -> std::result::Result<String, String> {
            Ok(gendesign_contracts::id())
        }
        fn derive_rectilinear_file(&self, _path: String, _project: String, _revision: String, _case: String) -> std::result::Result<String, String> {
            Ok(gendesign_contracts::id())
        }
        fn prepare_cuboid_research_file(
            &self,
            _mesh: String,
            _source: String,
            _dest: String,
            _project: String,
            _revision: String,
            _mesh_tolerance_m: Option<f64>,
            _require_rectilinear: bool,
            _require_cell_injectivity: bool,
            _include_cuboid_guard: bool,
        ) -> std::result::Result<String, String> {
            Ok(gendesign_contracts::id())
        }
        fn prepare_research_file(
            &self,
            _source: String,
            _dest: String,
            _project: String,
            _revision: String,
            _mesh_tolerance_m: Option<f64>,
            _require_rectilinear: bool,
            _require_cell_injectivity: bool,
        ) -> std::result::Result<String, String> {
            Ok(gendesign_contracts::id())
        }
        fn generate_cuboid_file(
            &self,
            _path: String,
            _project: String,
            _revision: String,
            _object: u64,
            _divisions: [usize; 3],
        ) -> std::result::Result<String, String> {
            Ok(gendesign_contracts::id())
        }
        fn screen_research_mesh(&self, _path: String, _tolerance: f64) -> std::result::Result<String, String> {
            Ok(gendesign_contracts::id())
        }
        fn inspect_research_cuboid(&self, _path: String, _object: u64) -> std::result::Result<String, String> {
            Ok(gendesign_contracts::id())
        }
        fn inspect_research_field(&self, _path: String, _case: String, _quantity: String, _record: u64) -> std::result::Result<String, String> {
            Ok(gendesign_contracts::id())
        }
        fn inspect_research_summary(&self, _path: String, _case: String) -> std::result::Result<String, String> {
            Ok(gendesign_contracts::id())
        }
        fn inspect_research_displacement_extrema(&self, _path: String, _case: String) -> std::result::Result<String, String> {
            Ok(gendesign_contracts::id())
        }
        fn inspect_research_stress_extrema(&self, _path: String, _case: String) -> std::result::Result<String, String> {
            Ok(gendesign_contracts::id())
        }
        fn submit(&self, task: Task) -> std::result::Result<String, String> {
            self.requests.lock().unwrap().push(task()?);
            Ok(gendesign_contracts::id())
        }
        fn poll(&self, ticket: &str) -> Option<std::result::Result<Value, String>> {
            self.replies.lock().unwrap().remove(ticket)
        }
    }
    #[test]
    fn research_export_requires_and_checks_selected_surface_record() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let job = gendesign_contracts::id();
        s.study.research_job = Some(job.clone());
        s.study.research_status = Some(json!({"job_id":job,"state":"completed"}));
        assert!(s.execute("study.research_export", &json!({"path":"/tmp/export","surface_record_sha256":"bad"})).is_err());
        let hash = "a".repeat(64);
        let ticket = s.execute("study.research_export", &json!({"path":"/tmp/export","surface_record_sha256":hash})).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(),Ok(json!({"project_id":fixture["project_id"],"study_id":fixture["study_id"],"job_id":job,"qualification":"research_only_unqualified","analysis_admitted":false,"verified":true,"path":"/tmp/export","surface_pair_records":["b".repeat(64)]})));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        let ticket = s.execute("study.research_export", &json!({"path":"/tmp/export","surface_record_sha256":hash})).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(),Ok(json!({"project_id":fixture["project_id"],"study_id":fixture["study_id"],"job_id":gendesign_contracts::id(),"qualification":"research_only_unqualified","analysis_admitted":false,"verified":true,"path":"/tmp/export","surface_pair_records":[hash]})));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        let ticket = s.execute("study.research_export", &json!({"path":"/tmp/export","surface_record_sha256":hash})).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(),Ok(json!({"project_id":fixture["project_id"],"study_id":fixture["study_id"],"job_id":job,"qualification":"research_only_unqualified","analysis_admitted":false,"verified":true,"path":"/tmp/other","surface_pair_records":[hash]})));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        let ticket = s.execute("study.research_export", &json!({"path":"/tmp/export","surface_record_sha256":hash})).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(),Ok(json!({"project_id":fixture["project_id"],"study_id":fixture["study_id"],"job_id":job,"qualification":"research_only_unqualified","analysis_admitted":false,"verified":true,"path":"/tmp/export","surface_pair_records":[hash]})));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_ok());
    }
    #[test]
    fn support_footprint_checks_context_and_nonadmission() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let revision = gendesign_contracts::id();
        let params = json!({"source":"/tmp/prep.json","revision_id":revision,"case_name":"service"});
        let ticket = s.execute("study.inspect_support_footprint", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        let mut result = json!({"project_id":fixture["project_id"],"revision_id":revision,"preparation_path":"/tmp/prep.json","preparation_case_name":"wrong","support_request_sha256":"a".repeat(64),"analysis_admitted":false,"qualification":"research_only_unqualified","status":"planar_support_node_distances_only","footprint":{"summary":{"max_distance_m":0.001}}});
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(result.clone()));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        let ticket = s.execute("study.inspect_support_footprint", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        result["preparation_case_name"] = json!("service");
        result["analysis_admitted"] = json!(true);
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(result.clone()));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        let ticket = s.execute("study.inspect_support_footprint", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        result["analysis_admitted"] = json!(false);
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(result));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_ok());
        assert_eq!(s.study.support_footprint.as_ref().unwrap()["preparation_case_name"], "service");
    }
    #[test]
    fn research_status_retains_virtual_limit_request() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let job = gendesign_contracts::id();
        let ticket = s.execute("study.research_status", &json!({"job_id":job})).unwrap()["ticket"].as_str().unwrap().to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(json!({"project_id":fixture["project_id"],"study_id":fixture["study_id"],"job_id":job,"state":"completed","qualification":"research_only_unqualified","analysis_admitted":false,"last_attempt":{"virtual_limit_request_status":"requested","requested_virtual_limit_bytes":134217728,"cpu_limit_request_status":"requested","requested_cpu_limit_seconds":30,"file_limit_request_status":"requested","requested_file_limit_bytes":33554432,"launcher_configured":true}})));
        s.execute("study.poll", &json!({"ticket":ticket})).unwrap();
        let status = s.study.research_status.as_ref().unwrap();
        assert_eq!(status["last_attempt"]["virtual_limit_request_status"], "requested");
        assert_eq!(status["last_attempt"]["requested_virtual_limit_bytes"], 134217728);
        assert_eq!(status["last_attempt"]["requested_cpu_limit_seconds"], 30);
        assert_eq!(status["last_attempt"]["requested_file_limit_bytes"], 33554432);
        assert_eq!(status["last_attempt"]["launcher_configured"], true);
    }
    #[test]
    fn research_jobs_are_study_scoped_and_separate_from_mock_jobs() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let revision = gendesign_contracts::id();
        let job = gendesign_contracts::id();
        assert!(s.execute("study.research_submit", &json!({"path":"relative","revision_id":revision,"idempotency_key":"key"})).is_err());
        let ticket =
            s.execute("study.research_submit", &json!({"path":"/tmp/input.json","revision_id":revision,"idempotency_key":"key"})).unwrap()["ticket"]
                .as_str()
                .unwrap()
                .to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(),Ok(json!({"project_id":fixture["project_id"],"study_id":fixture["study_id"],"revision_id":revision,"job_id":job,"qualification":"research_only_unqualified","analysis_admitted":false})));
        s.execute("study.poll", &json!({"ticket":ticket})).unwrap();
        assert_eq!(s.study.research_job.as_deref(), Some(job.as_str()));
        assert!(s.study.job.is_none());
        let ticket = s.execute("study.research_status", &json!({})).unwrap()["ticket"].as_str().unwrap().to_owned();
        assert!(matches!(&host.requests.lock().unwrap()[0],Request::ResearchStatus {job_id,..} if job_id==&job));
        host.replies.lock().unwrap().insert(ticket.clone(),Ok(json!({"project_id":fixture["project_id"],"study_id":gendesign_contracts::id(),"job_id":job,"qualification":"research_only_unqualified","analysis_admitted":false})));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        let ticket = s.execute("study.research_cancel", &json!({})).unwrap()["ticket"].as_str().unwrap().to_owned();
        assert!(matches!(&host.requests.lock().unwrap()[1],Request::ResearchCancel {job_id,..} if job_id==&job));
        host.replies
            .lock()
            .unwrap()
            .insert(ticket.clone(), Ok(json!({"job_id":job,"state":"cancelled","qualification":"research_only_unqualified"})));
        s.execute("study.poll", &json!({"ticket":ticket})).unwrap();
        assert_eq!(s.study.research_status.as_ref().unwrap()["state"], "cancelled");
        assert!(s.execute("study.research_retry", &json!({})).is_err());
        s.study.research_status = Some(json!({"job_id":job,"state":"interrupted"}));
        let ticket = s.execute("study.research_retry", &json!({})).unwrap()["ticket"].as_str().unwrap().to_owned();
        assert!(
            matches!(&host.requests.lock().unwrap()[2],Request::ResearchRetry {project_id,job_id} if project_id==fixture["project_id"].as_str().unwrap() && job_id==&job)
        );
        host.replies
            .lock()
            .unwrap()
            .insert(ticket.clone(), Ok(json!({"job_id":gendesign_contracts::id(),"state":"queued","qualification":"research_only_unqualified"})));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        let ticket = s.execute("study.research_retry", &json!({})).unwrap()["ticket"].as_str().unwrap().to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(json!({"job_id":job,"state":"queued","qualification":"research_only_unqualified"})));
        s.execute("study.poll", &json!({"ticket":ticket})).unwrap();
        assert_eq!(s.study.research_status.as_ref().unwrap()["state"], "queued");
    }
    #[test]
    fn research_summary_is_scoped_and_unqualified() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        assert!(s.execute("study.inspect_research_summary", &json!({"path":"relative","case_id":"case"})).is_err());
        let ticket = s.execute("study.inspect_research_summary", &json!({"path":"/tmp/example","case_id":"case"})).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(json!({"bundle_path":"/tmp/example","project_id":fixture["project_id"],"study_id":fixture["study_id"],"revision_id":"historical","case_id":"case","qualification":"research_only_unqualified","analysis_admitted":false,"summary":{}})));
        let reply = s.execute("study.poll", &json!({"ticket":ticket})).unwrap();
        assert_eq!(reply["result"]["host_revision_status"], "unknown");
        let ticket = s.execute("study.inspect_research_summary", &json!({"path":"/tmp/example","case_id":"case"})).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(json!({"project_id":gendesign_contracts::id(),"study_id":fixture["study_id"],"qualification":"research_only_unqualified","analysis_admitted":false})));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        let old = s.execute("study.inspect_research_summary", &json!({"path":"/tmp/example","case_id":"old"})).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        let new = s.execute("study.inspect_research_summary", &json!({"path":"/tmp/example","case_id":"new"})).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        host.replies.lock().unwrap().insert(new.clone(), Ok(json!({"bundle_path":"/tmp/example","project_id":fixture["project_id"],"study_id":fixture["study_id"],"revision_id":"r","qualification":"research_only_unqualified","analysis_admitted":false,"case_id":"new","summary":{}})));
        s.execute("study.poll", &json!({"ticket":new})).unwrap();
        host.replies.lock().unwrap().insert(old.clone(), Ok(json!({"bundle_path":"/tmp/example","project_id":fixture["project_id"],"study_id":fixture["study_id"],"revision_id":"r","qualification":"research_only_unqualified","analysis_admitted":false,"case_id":"old","summary":{}})));
        assert_eq!(s.execute("study.poll", &json!({"ticket":old})).unwrap()["superseded"], true);
        assert_eq!(s.study.last["case_id"], "new");
        assert!(s.execute("study.inspect_research_displacement_extrema", &json!({"path":"relative","case_id":"case"})).is_err());
        let ticket = s.execute("study.inspect_research_displacement_extrema", &json!({"path":"/tmp/example","case_id":"case"})).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(json!({"project_id":gendesign_contracts::id(),"study_id":fixture["study_id"],"qualification":"research_only_unqualified","analysis_admitted":false})));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
    }
    #[test]
    fn research_field_inspection_rejects_wrong_selection() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let request = json!({"path":"/tmp/example","case_id":"load","quantity":"stress","record_index":7});
        let good = json!({"bundle_path":"/tmp/example","project_id":fixture["project_id"],"study_id":fixture["study_id"],"revision_id":"r","qualification":"research_only_unqualified","analysis_admitted":false,"case_id":"load","quantity":"stress","record_index":7});
        for key in ["bundle_path", "case_id", "quantity", "record_index"] {
            let ticket = s.execute("study.inspect_research_field", &request).unwrap()["ticket"].as_str().unwrap().to_owned();
            let mut reply = good.clone();
            reply[key] = if key == "record_index" { json!(8) } else { json!("wrong") };
            host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply));
            assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        }
        let ticket = s.execute("study.inspect_research_field", &request).unwrap()["ticket"].as_str().unwrap().to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(good));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_ok());
    }
    #[test]
    fn stored_job_screen_checks_frozen_context_and_reply() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let job = gendesign_contracts::id();
        let rev = gendesign_contracts::id();
        s.study.research_job = Some(job.clone());
        assert!(s.execute("study.screen_research_job_mesh", &json!({"tolerance_m":1e-9})).is_err());
        s.study.research_status = Some(
            json!({"job_id":job,"project_id":fixture["project_id"],"study_id":fixture["study_id"],"revision_id":rev,"input_sha256":"1".repeat(64)}),
        );
        let good = json!({"project_id":fixture["project_id"],"study_id":fixture["study_id"],"job_id":job,"revision_id":rev,"input_sha256":"1".repeat(64),"mesh_sha256":"2".repeat(64),"mesh_bytes_sha256":"2".repeat(64),"analysis_admitted":false,"qualification":"research_only_unqualified","screen_passed":true,"topology":{"nodes":8,"cells":1,"combinatorial_checks_passed":true,"exact_coincident_extra_nodes":0},"near_nodes":{"tolerance_m":1e-9,"node_count":8,"exact_pairs":0,"nonzero_pairs_within_tolerance":0},"result":{"cells":1,"strictly_positive_cells":1,"inconclusive_cells":0}});
        for field in ["job_id", "input_sha256", "study_id", "counts"] {
            let mut reply = good.clone();
            match field {
                "job_id" => reply["job_id"] = json!(gendesign_contracts::id()),
                "input_sha256" => reply["input_sha256"] = json!("3".repeat(64)),
                "study_id" => reply["study_id"] = json!(gendesign_contracts::id()),
                _ => reply["result"]["cells"] = json!(2),
            }
            let ticket = s.execute("study.screen_research_job_mesh", &json!({"tolerance_m":1e-9})).unwrap()["ticket"].as_str().unwrap().to_owned();
            host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply));
            assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        }
        let ticket = s.execute("study.screen_research_job_mesh", &json!({"tolerance_m":1e-9})).unwrap()["ticket"].as_str().unwrap().to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(good));
        let result = s.execute("study.poll", &json!({"ticket":ticket})).unwrap();
        assert_eq!(result["result"]["host_revision_status"], "unknown");
        assert!(matches!(host.requests.lock().unwrap().last(),Some(Request::ResearchScreenJobMesh {job_id,..}) if job_id==&job));
    }
    #[test]
    fn mesh_screen_rejects_wrong_context_and_inconsistent_claims() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        assert!(s.execute("study.screen_research_mesh", &json!({"path":"relative","tolerance_m":1e-9})).is_err());
        assert!(s.execute("study.screen_research_mesh", &json!({"path":"/tmp/mesh","tolerance_m":0.})).is_err());
        let valid = json!({"path":"/tmp/mesh","input_sha256":"1".repeat(64),"mesh_sha256":"2".repeat(64),"analysis_admitted":false,"qualification":"research_only_unqualified","screen_passed":true,"topology":{"nodes":8,"cells":1,"combinatorial_checks_passed":true,"exact_coincident_extra_nodes":0},"near_nodes":{"tolerance_m":1e-9,"node_count":8,"exact_pairs":0,"nonzero_pairs_within_tolerance":0},"result":{"cells":1,"strictly_positive_cells":1,"inconclusive_cells":0}});
        for field in ["path", "tolerance", "status", "count"] {
            let mut reply = valid.clone();
            match field {
                "path" => reply["path"] = json!("/tmp/other"),
                "tolerance" => reply["near_nodes"]["tolerance_m"] = json!(1e-8),
                "status" => reply["near_nodes"]["exact_pairs"] = json!(1),
                _ => reply["result"]["cells"] = json!(2),
            }
            let ticket = s.execute("study.screen_research_mesh", &json!({"path":"/tmp/mesh","tolerance_m":1e-9})).unwrap()["ticket"]
                .as_str()
                .unwrap()
                .to_owned();
            host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply));
            assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        }
        let ticket =
            s.execute("study.screen_research_mesh", &json!({"path":"/tmp/mesh","tolerance_m":1e-9})).unwrap()["ticket"].as_str().unwrap().to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(valid));
        let result = s.execute("study.poll", &json!({"ticket":ticket})).unwrap();
        assert_eq!(result["result"]["study_context_id"], fixture["study_id"]);
    }
    #[test]
    fn cuboid_inspection_checks_selected_object_and_study() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        assert!(s.execute("study.inspect_research_cuboid", &json!({"path":"relative","object_id":2})).is_err());
        assert!(s.execute("study.inspect_research_cuboid", &json!({"path":"/tmp/bundle","object_id":-1})).is_err());
        for response in [
            json!({"bundle_path":"/tmp/bundle","project_id":fixture["project_id"],"study_id":fixture["study_id"],"object_id":3,"analysis_admitted":false,"qualification":"research_only_unqualified"}),
            json!({"bundle_path":"/tmp/bundle","project_id":fixture["project_id"],"study_id":fixture["study_id"],"analysis_admitted":false,"qualification":"research_only_unqualified"}),
            json!({"project_id":fixture["project_id"],"study_id":gendesign_contracts::id(),"object_id":2,"analysis_admitted":false,"qualification":"research_only_unqualified"}),
        ] {
            let ticket = s.execute("study.inspect_research_cuboid", &json!({"path":"/tmp/bundle","object_id":2})).unwrap()["ticket"]
                .as_str()
                .unwrap()
                .to_owned();
            host.replies.lock().unwrap().insert(ticket.clone(), Ok(response));
            assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        }
        let ticket =
            s.execute("study.inspect_research_cuboid", &json!({"path":"/tmp/bundle","object_id":2})).unwrap()["ticket"].as_str().unwrap().to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(),Ok(json!({"bundle_path":"/tmp/bundle","project_id":fixture["project_id"],"study_id":fixture["study_id"],"object_id":2,"analysis_admitted":false,"qualification":"research_only_unqualified"})));
        assert_eq!(s.execute("study.poll", &json!({"ticket":ticket})).unwrap()["result"]["host_revision_status"], "unknown");
    }
    #[test]
    fn stress_extrema_checks_inputs_and_scope() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        assert!(s.execute("study.inspect_research_stress_extrema", &json!({"path":"relative","case_id":"case"})).is_err());
        let ticket = s.execute("study.inspect_research_stress_extrema", &json!({"path":"/tmp/bundle","case_id":"case"})).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(),Ok(json!({"project_id":gendesign_contracts::id(),"study_id":fixture["study_id"],"analysis_admitted":false,"qualification":"research_only_unqualified"})));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
    }
    #[test]
    fn research_field_checks_inputs_and_study_scope() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        assert!(
            s.execute("study.inspect_research_field", &json!({"path":"/tmp/bundle","case_id":"c","quantity":"density","record_index":0})).is_err()
        );
        assert!(
            s.execute("study.inspect_research_field", &json!({"path":"/tmp/bundle","case_id":"c","quantity":"stress","record_index":-1})).is_err()
        );
        let ticket = s
            .execute("study.inspect_research_field", &json!({"path":"/tmp/bundle","case_id":"c","quantity":"stress","record_index":0}))
            .unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(),Ok(json!({"bundle_path":"/tmp/bundle","project_id":fixture["project_id"],"study_id":fixture["study_id"],"revision_id":"r","qualification":"research_only_unqualified","analysis_admitted":false,"case_id":"c","quantity":"stress","record_index":0,"values":[0,0,0,0,0,0]})));
        let result = s.execute("study.poll", &json!({"ticket":ticket})).unwrap();
        assert_eq!(result["result"]["host_revision_status"], "unknown");
    }
    #[test]
    fn surface_pair_history_rejects_tampered_or_wrong_context() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let revision = gendesign_contracts::id();
        let params = json!({"revision_id":revision});
        let ticket = s.execute("study.list_surface_pair_history", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        let record = json!({"schema_version":1,"kind":"research_surface_pair_diagnostic","algorithm":"exact_dyadic_surface_pairs_v1","result":{"project_id":fixture["project_id"],"revision_id":revision,"analysis_admitted":false,"diagnostic":{"analysis_ready":false}}});
        let hash = gendesign_contracts::digest(&gendesign_contracts::canonical(&record).unwrap());
        let mut reply = json!({"schema_version":1,"project_id":fixture["project_id"],"revision_id":revision,"analysis_admitted":false,"qualification":"research_only_unqualified","records":[{"record_sha256":hash,"record":record}]});
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply.clone()));
        s.execute("study.poll", &json!({"ticket":ticket})).unwrap();
        assert_eq!(s.study.surface_pair_history.as_ref().unwrap()["records"].as_array().unwrap().len(), 1);
        let ticket = s.execute("study.list_surface_pair_history", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        reply["records"][0]["record"]["result"]["analysis_admitted"] = json!(true);
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply.clone()));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        let ticket = s.execute("study.list_surface_pair_history", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        reply["records"][0]["record"]["result"]["project_id"] = json!(gendesign_contracts::id());
        reply["records"][0]["record"]["result"]["analysis_admitted"] = json!(false);
        reply["records"][0]["record_sha256"] =
            json!(gendesign_contracts::digest(&gendesign_contracts::canonical(&reply["records"][0]["record"]).unwrap()));
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
    }
    #[test]
    fn surface_pair_results_are_bound_and_nonadmitting() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let revision = gendesign_contracts::id();
        let mut params = json!({"revision_id":revision,"object_id":2,"work_budget":4000000});
        let ticket = s.execute("study.research_surface_pairs", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        assert!(s.execute("study.research_surface_pairs", &params).is_err());
        let mut reply = json!({"schema_version":1,"project_id":fixture["project_id"],"revision_id":revision,"object_id":2,"work_budget":4000000,"source_surface_sha256":"a".repeat(64),"face_map_sha256":"b".repeat(64),"inspection_sha256":"c".repeat(64),"analysis_admitted":false,"qualification":"research_only_unqualified","diagnostic":{"analysis_ready":false,"qualification":"research_only_exact_parsed_binary64","broad_phase":"spatial_hierarchy","work_limit":4000000,"sweep_visits":30,"triangle_count":12,"aabb_candidate_pairs":20,"shared_pairs":10,"intersecting_pairs":1,"first_intersections":[[0,1]]}});
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply.clone()));
        assert_eq!(s.execute("study.poll", &json!({"ticket":ticket})).unwrap()["result"]["analysis_admitted"], false);
        assert_eq!(s.study.surface_pairs.as_ref().unwrap()["diagnostic"]["intersecting_pairs"], 1);
        let ticket = s.execute("study.research_surface_pairs", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        reply["diagnostic"]["analysis_ready"] = json!(true);
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        params["work_budget"] = json!(40000001);
        assert!(s.execute("study.research_surface_pairs", &params).is_err());
    }
    #[test]
    fn generated_cuboid_mesh_reply_is_bound_and_nonadmitting() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let revision = gendesign_contracts::id();
        let mut params = json!({"revision_id":revision,"path":"/tmp/cube.json","object_id":2,"divisions":[2,2,2]});
        let ticket = s.execute("study.generate_research_cuboid_mesh", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        assert!(s.execute("study.generate_research_cuboid_mesh", &params).is_err());
        let mut reply = json!({"project_id":fixture["project_id"],"revision_id":revision,"path":"/tmp/cube.json","object_id":2,"divisions":[2,2,2],"mesh_sha256":"a".repeat(64),"analysis_admitted":false,"qualification":"research_only_unqualified","status":"mesh_file_created"});
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply.clone()));
        assert_eq!(s.execute("study.poll", &json!({"ticket":ticket})).unwrap()["result"]["analysis_admitted"], false);
        assert_eq!(s.study.generated_mesh.as_ref().unwrap()["path"], "/tmp/cube.json");
        let ticket = s.execute("study.generate_research_cuboid_mesh", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        reply["object_id"] = json!(3);
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        params["divisions"] = json!([0, 2, 2]);
        assert!(s.execute("study.generate_research_cuboid_mesh", &params).is_err());
    }
    #[test]
    fn indexed_voxel_requires_ack_and_binds_reply() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let revision = gendesign_contracts::id();
        let mut p = json!({"revision_id":revision,"path":"/tmp/voxel.json","object_id":2,"max_spacing_m":0.002,"dimensions":[40,31,20]});
        assert!(s.execute("study.generate_research_indexed_voxel", &p).is_err());
        p["acknowledge_heuristic"] = json!(true);
        let ticket = s.execute("study.generate_research_indexed_voxel", &p).unwrap()["ticket"].as_str().unwrap().to_owned();
        let mut reply = json!({"project_id":fixture["project_id"],"revision_id":revision,"path":"/tmp/voxel.json","object_id":2,"grid_dimensions":[40,31,20],"mesh_sha256":"a".repeat(64),"analysis_admitted":false,"qualification":"research_only_unqualified","status":"mesh_file_created"});
        reply["object_id"] = json!(3);
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply.clone()));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        let ticket = s.execute("study.generate_research_indexed_voxel", &p).unwrap()["ticket"].as_str().unwrap().to_owned();
        reply["object_id"] = json!(2);
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_ok());
    }
    #[test]
    fn cuboid_fraction_request_checks_planes_and_response() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let revision = gendesign_contracts::id();
        let fractions = json!([[0., 0.25, 1.], [0., 1.], [0., 1.]]);
        let params = json!({"revision_id":revision,"path":"/tmp/cube.json","object_id":2,"fractions":fractions});
        let mut invalid = params.clone();
        invalid["fractions"] = json!([[0., 0.5, 0.5, 1.], [0., 1.], [0., 1.]]);
        assert!(s.execute("study.generate_research_cuboid_mesh", &invalid).is_err());
        invalid = params.clone();
        invalid["divisions"] = json!([2, 1, 1]);
        assert!(s.execute("study.generate_research_cuboid_mesh", &invalid).is_err());
        let ticket = s.execute("study.generate_research_cuboid_mesh", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        let mut reply = json!({"project_id":fixture["project_id"],"revision_id":revision,"path":"/tmp/cube.json","object_id":2,"divisions":[2,1,1],"fractions":[[0.,0.5,1.],[0.,1.],[0.,1.]],"mesh_sha256":"a".repeat(64),"analysis_admitted":false,"qualification":"research_only_unqualified","status":"mesh_file_created"});
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply.clone()));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        let ticket = s.execute("study.generate_research_cuboid_mesh", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        reply["fractions"] = fractions;
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_ok());
    }
    #[test]
    fn newest_boundary_result_wins_out_of_order() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let revision = gendesign_contracts::id();
        let params = json!({"revision_id":revision,"path":"/tmp/mesh.json","case_name":"load"});
        let first = s.execute("study.derive_research_boundary", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        let second = s.execute("study.derive_research_boundary", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        for (ticket, marker) in [(&first, "old"), (&second, "new")] {
            host.replies.lock().unwrap().insert(ticket.clone(),Ok(json!({"project_id":fixture["project_id"],"revision_id":revision,"case_name":"load","mesh_sha256":"a".repeat(64),"analysis_admitted":false,"qualification":"research_only_unqualified","boundary":{"analysis_ready":false},"marker":marker})));
        }
        s.execute("study.poll", &json!({"ticket":second})).unwrap();
        assert_eq!(s.execute("study.poll", &json!({"ticket":first})).unwrap()["superseded"], true);
        assert_eq!(s.study.derived_boundary.as_ref().unwrap()["marker"], "new");
    }
    #[test]
    fn derived_boundary_reply_is_bound_to_request_and_nonadmitting() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let revision = gendesign_contracts::id();
        assert!(s.execute("study.derive_research_boundary", &json!({"revision_id":revision,"path":"relative","case_name":"load"})).is_err());
        let params = json!({"revision_id":revision,"path":"/tmp/mesh.json","case_name":"load"});
        let ticket = s.execute("study.derive_research_boundary", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        let mut reply = json!({"project_id":fixture["project_id"],"revision_id":revision,"case_name":"load","mesh_sha256":"a".repeat(64),"analysis_admitted":false,"qualification":"research_only_unqualified","boundary":{"analysis_ready":false}});
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply.clone()));
        assert_eq!(s.execute("study.poll", &json!({"ticket":ticket})).unwrap()["result"]["analysis_admitted"], false);
        let ticket = s.execute("study.derive_research_boundary", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        reply["case_name"] = json!("other");
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
    }
    #[test]
    fn binding_a_support_adds_a_region_but_no_load_case() {
        let mut s = Session::default();
        let script: Value = serde_json::from_str(include_str!("../../../../examples/bracket.json")).unwrap();
        s.run_script(&script).unwrap();
        s.execute("study.create", &json!({"study":study()})).unwrap();
        let faces = s.execute("model.faces", &json!({"body":"Bracket"})).unwrap();
        let exact: Vec<usize> =
            faces["faces"].as_array().unwrap().iter().filter(|f| f["exact"] == true).map(|f| f["index"].as_u64().unwrap() as usize).collect();
        let pick = |i: usize| crate::Sel::Face { body: "Bracket".into(), index: i, point: Default::default() };
        s.selection = vec![pick(exact[0])];
        s.execute("study.bind_selection", &json!({"role":"support"})).unwrap();
        let st = s.doc.gendesign_study.clone().unwrap();
        assert_eq!(st.regions.len(), 1);
        assert!(st.load_cases.is_empty(), "a support must not create its own load case");
        s.selection = vec![pick(exact[1])];
        s.execute("study.bind_selection", &json!({"role":"load","force_n":[0,-10,0]})).unwrap();
        let st = s.doc.gendesign_study.clone().unwrap();
        assert_eq!(st.regions.len(), 2);
        assert_eq!(st.load_cases.len(), 1);
        assert_eq!(st.load_cases[0].region, st.regions[1].name);
        assert_eq!(st.load_cases[0].fixed_dofs, [false; 3]);
    }
    #[test]
    fn ambiguous_load_names_are_refused_on_create_and_edit() {
        let mut s = Session::default();
        let mut valid = study();
        valid["regions"] = json!([{"name":"mount","body":"Body","face":"F1","role":"support"}]);
        valid["load_cases"] = json!([{"name":"fixed","region":"mount","force_n":[0,0,0],"fixed_dofs":[true,true,true]}]);
        let mut duplicate = valid.clone();
        let case = duplicate["load_cases"][0].clone();
        duplicate["load_cases"].as_array_mut().unwrap().push(case);
        assert!(s.execute("study.create", &json!({"study":duplicate})).is_err());
        s.execute("study.create", &json!({"study":valid})).unwrap();
        assert!(s.execute("study.edit", &json!({"study":duplicate})).is_err());
        assert_eq!(s.doc.gendesign_study.as_ref().unwrap().load_cases.len(), 1);
    }
    #[test]
    fn cuboid_preparation_reply_requires_requested_scope_and_identity() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let revision = gendesign_contracts::id();
        let params = json!({"revision_id":revision,"mesh":"/tmp/mesh.json","source":"/tmp/spec.json","destination":"/tmp/output.json"});
        let invalid =
            json!({"revision_id":revision,"mesh":"/tmp/mesh.json","source":"/tmp/spec.json","destination":"/tmp/output.json","mesh_tolerance_m":0});
        assert!(s.execute("study.prepare_research_cuboid", &invalid).is_err());
        let without_tolerance = json!({"revision_id":revision,"mesh":"/tmp/mesh.json","source":"/tmp/spec.json","destination":"/tmp/output.json","require_rectilinear_partition":true});
        assert!(s.execute("study.prepare_research_cuboid", &without_tolerance).is_err());
        let invalid_flag = json!({"revision_id":revision,"mesh":"/tmp/mesh.json","source":"/tmp/spec.json","destination":"/tmp/output.json","mesh_tolerance_m":1e-9,"require_rectilinear_partition":"yes"});
        assert!(s.execute("study.prepare_research_cuboid", &invalid_flag).is_err());
        let strict = json!({"revision_id":revision,"mesh":"/tmp/mesh.json","source":"/tmp/spec.json","destination":"/tmp/output.json","mesh_tolerance_m":1e-9,"require_rectilinear_partition":true});
        let strict_ticket = s.execute("study.prepare_research_cuboid", &strict).unwrap()["ticket"].as_str().unwrap().to_owned();
        let stripped = json!({"project_id":fixture["project_id"],"revision_id":revision,"path":"/tmp/output.json","status":"research_input_file_created","analysis_admitted":false,"qualification":"research_only_unqualified","input_sha256":"a".repeat(64),"mesh_screen_policy":{"schema_version":1,"near_node_tolerance_m":1e-9},"geometry_scope":"captured_cuboid_tessellation_only","mesh_sha256":"b".repeat(64),"parsed_spec_sha256":"c".repeat(64),"face_map_sha256":"d".repeat(64),"source_surface_sha256":"e".repeat(64),"object_id":2});
        host.replies.lock().unwrap().insert(strict_ticket.clone(), Ok(stripped.clone()));
        assert!(s.execute("study.poll", &json!({"ticket":strict_ticket})).is_err());
        let accepted = s.execute("study.prepare_research_cuboid", &strict).unwrap()["ticket"].as_str().unwrap().to_owned();
        let mut full = stripped;
        full["mesh_screen_policy"]["require_rectilinear_partition"] = json!(true);
        host.replies.lock().unwrap().insert(accepted.clone(), Ok(full.clone()));
        assert_eq!(
            s.execute("study.poll", &json!({"ticket":accepted})).unwrap()["result"]["mesh_screen_policy"]["require_rectilinear_partition"],
            true
        );
        let cell_missing = json!({"revision_id":revision,"mesh":"/tmp/mesh.json","source":"/tmp/spec.json","destination":"/tmp/output.json","require_cell_injectivity":true});
        assert!(s.execute("study.prepare_research_cuboid", &cell_missing).is_err());
        let cell_invalid = json!({"revision_id":revision,"mesh":"/tmp/mesh.json","source":"/tmp/spec.json","destination":"/tmp/output.json","mesh_tolerance_m":1e-9,"require_cell_injectivity":"yes"});
        assert!(s.execute("study.prepare_research_cuboid", &cell_invalid).is_err());
        let cell = json!({"revision_id":revision,"mesh":"/tmp/mesh.json","source":"/tmp/spec.json","destination":"/tmp/output.json","mesh_tolerance_m":1e-9,"require_cell_injectivity":true});
        let ticket = s.execute("study.prepare_research_cuboid", &cell).unwrap()["ticket"].as_str().unwrap().to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(full.clone()));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        let ticket = s.execute("study.prepare_research_cuboid", &cell).unwrap()["ticket"].as_str().unwrap().to_owned();
        let mut cell_full = full.clone();
        cell_full["mesh_screen_policy"]["require_cell_injectivity"] = json!(true);
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(cell_full));
        assert_eq!(s.execute("study.poll", &json!({"ticket":ticket})).unwrap()["result"]["mesh_screen_policy"]["require_cell_injectivity"], true);
        assert!(
            s.execute(
                "study.prepare_research_input",
                &json!({"revision_id":revision,"source":"/tmp/spec.json","destination":"/tmp/out.json","include_captured_cuboid_guard":true})
            )
            .is_err()
        );
        let guarded = json!({"revision_id":revision,"mesh":"/tmp/mesh.json","source":"/tmp/spec.json","destination":"/tmp/output.json","mesh_tolerance_m":1e-9,"require_rectilinear_partition":true,"include_captured_cuboid_guard":true});
        let ticket = s.execute("study.prepare_research_cuboid", &guarded).unwrap()["ticket"].as_str().unwrap().to_owned();
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(full.clone()));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        let ticket = s.execute("study.prepare_research_cuboid", &guarded).unwrap()["ticket"].as_str().unwrap().to_owned();
        full["captured_cuboid_guard"] = json!(true);
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(full));
        assert_eq!(s.execute("study.poll", &json!({"ticket":ticket})).unwrap()["result"]["captured_cuboid_guard"], true);
        let required = json!({"revision_id":revision,"mesh":"/tmp/mesh.json","source":"/tmp/spec.json","destination":"/tmp/output.json","mesh_tolerance_m":1e-9});
        let checked = s.execute("study.prepare_research_cuboid", &required).unwrap()["ticket"].as_str().unwrap().to_owned();
        let wrong = json!({"project_id":fixture["project_id"],"revision_id":revision,"path":"/tmp/output.json","status":"research_input_file_created","analysis_admitted":false,"qualification":"research_only_unqualified","input_sha256":"a".repeat(64)});
        host.replies.lock().unwrap().insert(checked.clone(), Ok(wrong));
        assert!(s.execute("study.poll", &json!({"ticket":checked})).is_err());
        let ticket = s.execute("study.prepare_research_cuboid", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        assert!(
            s.execute("study.prepare_research_input", &json!({"revision_id":revision,"source":"/tmp/spec.json","destination":"/tmp/other.json"}))
                .is_err()
        );
        let mut reply = json!({"project_id":fixture["project_id"],"revision_id":revision,"path":"/tmp/output.json","status":"research_input_file_created","analysis_admitted":false,"qualification":"research_only_unqualified","geometry_scope":"captured_cuboid_tessellation_only","input_sha256":"a".repeat(64),"mesh_sha256":"b".repeat(64),"parsed_spec_sha256":"c".repeat(64),"face_map_sha256":"d".repeat(64),"source_surface_sha256":"e".repeat(64),"object_id":2});
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply.clone()));
        assert_eq!(s.execute("study.poll", &json!({"ticket":ticket})).unwrap()["result"]["analysis_admitted"], false);
        let ticket = s.execute("study.prepare_research_cuboid", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        reply["geometry_scope"] = json!("qualified");
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(reply));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        assert_eq!(s.study.prepared_input.as_ref().unwrap()["geometry_scope"], "captured_cuboid_tessellation_only");
    }
    #[test]
    fn calibration_preflight_binds_reply_to_request_and_never_admits() {
        let mut s = Session::default();
        let fixture = study();
        s.execute("study.create", &json!({"study":fixture})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let revision = gendesign_contracts::id();
        let dataset = gendesign_contracts::id();
        let frame = json!([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);
        let claim =
            json!({"raw_sha256":"a".repeat(64),"temperature_min_k":290.,"temperature_max_k":300.,"max_load_duration_s":2.,"inferred_constants":[]});
        let params = json!({"revision_id":revision,"dataset_id":dataset,"material_to_part":frame,"claimed_envelope":claim});
        assert!(s.execute("study.calibration_preflight", &json!({"revision_id":revision})).is_err());
        let ticket = s.execute("study.calibration_preflight", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        assert!(
            matches!(&host.requests.lock().unwrap()[0],Request::AnalysisCalibrationPreflight{dataset_id,revision_id,..} if dataset_id==&dataset && revision_id==&revision)
        );
        let mut response = json!({"project_id":fixture["project_id"],"revision_id":revision,"dataset_id":dataset,"material_to_part":frame,"claimed_envelope":claim,"admitted":false,"analysis_available":false,"status":"claim_screen_only","envelope_basis":"caller_claim_not_verified_or_derived","measurement_provenance":"unverified"});
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(response.clone()));
        assert_eq!(s.execute("study.poll", &json!({"ticket":ticket})).unwrap()["result"]["admitted"], false);
        let ticket = s.execute("study.calibration_preflight", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        response["dataset_id"] = json!(gendesign_contracts::id());
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(response.clone()));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        let ticket = s.execute("study.calibration_preflight", &params).unwrap()["ticket"].as_str().unwrap().to_owned();
        response["dataset_id"] = json!(dataset);
        response["admitted"] = json!(true);
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(response));
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
    }
    #[test]
    fn analysis_preflight_requires_explicit_frame_and_preserves_revision() {
        let mut s = Session::default();
        s.execute("study.create", &json!({"study":study()})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let revision = gendesign_contracts::id();
        assert!(s.execute("study.analysis_preflight", &json!({"revision_id":revision})).is_err());
        let matrix = [[0., -1., 0.], [1., 0., 0.], [0., 0., 1.]];
        let ticket = s.execute("study.analysis_preflight", &json!({"revision_id":revision,"material_to_part":matrix})).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            matches!(&host.requests.lock().unwrap()[0], Request::AnalysisPreflight { revision_id, material_to_part, .. } if revision_id == &revision && material_to_part == &matrix)
        );
        host.replies.lock().unwrap().insert(ticket.clone(), Ok(json!({"revision_id":revision,"analysis_available":false,"admitted":false,"status":"experimental_preflight_only","blockers":["BACKEND_NOT_QUALIFIED"]})));
        let result = s.execute("study.poll", &json!({"ticket":ticket})).unwrap();
        assert_eq!(result["result"]["admitted"], false);
        assert_eq!(s.study.last["revision_id"], revision);
        assert_eq!(s.study.readiness.as_ref().unwrap()["revision_id"], revision);
        s.study.last = json!({"state":"running"});
        assert_eq!(s.study.readiness.as_ref().unwrap()["revision_id"], revision);
        let ticket = s.execute("study.analysis_preflight", &json!({"revision_id":revision,"material_to_part":matrix})).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        host.replies.lock().unwrap().insert(
            ticket.clone(),
            Ok(json!({"revision_id":gendesign_contracts::id(),"analysis_available":false,"admitted":false,"status":"experimental_preflight_only"})),
        );
        assert!(s.execute("study.poll", &json!({"ticket":ticket})).is_err());
        assert_eq!(s.study.readiness.as_ref().unwrap()["revision_id"], revision);
    }
    #[test]
    fn latest_preflight_wins_when_responses_arrive_out_of_order() {
        let mut s = Session::default();
        s.execute("study.create", &json!({"study":study()})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let revision = gendesign_contracts::id();
        let a =
            s.execute("study.analysis_preflight", &json!({"revision_id":revision,"material_to_part":[[1,0,0],[0,1,0],[0,0,1]]})).unwrap()["ticket"]
                .as_str()
                .unwrap()
                .to_owned();
        let b =
            s.execute("study.analysis_preflight", &json!({"revision_id":revision,"material_to_part":[[0,-1,0],[1,0,0],[0,0,1]]})).unwrap()["ticket"]
                .as_str()
                .unwrap()
                .to_owned();
        for (ticket, marker) in [(&a, "old"), (&b, "new")] {
            host.replies.lock().unwrap().insert(ticket.clone(),Ok(json!({"revision_id":revision,"status":"experimental_preflight_only","admitted":false,"analysis_available":false,"marker":marker})));
        }
        s.execute("study.poll", &json!({"ticket":b})).unwrap();
        assert_eq!(s.study.readiness.as_ref().unwrap()["marker"], "new");
        assert_eq!(s.execute("study.poll", &json!({"ticket":a})).unwrap()["superseded"], true);
        assert_eq!(s.study.readiness.as_ref().unwrap()["marker"], "new");
    }
    fn study() -> Value {
        json!({"schema_version":1,"project_id":gendesign_contracts::id(),"study_id":gendesign_contracts::id(),"title":"Study fixture","regions":[],"load_cases":[],"process_profile":{"schema_version":1,"provisional":true},"material_card":null,"objective":{"kind":"minimum_compliance","material_fraction":0.5},"service_temperature_k":293.15,"load_duration_s":1.0,"build_rotation":[[1,0,0],[0,1,0],[0,0,1]]})
    }
    #[test]
    fn capture_refuses_binary_plugin_data_without_submitting_or_losing_it() {
        let mut s = Session::default();
        s.execute("study.create", &json!({"study":study()})).unwrap();
        s.execute("solid.box", &json!({"length":2,"width":3,"height":4})).unwrap();
        s.doc_mut().plugin_data.insert("capture-test/state.bin".into(), vec![0, 255].into());
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let refusal = s.execute("study.capture", &json!({})).unwrap_err().to_string();
        assert!(refusal.contains(solidcraft_io::JSON_CANT_CARRY), "{refusal}");
        assert!(host.requests.lock().unwrap().is_empty());
        assert!(s.study.pending.is_empty());
        assert_eq!(s.doc.plugin_data["capture-test/state.bin"].as_bytes(), &[0, 255]);
    }
    #[test]
    fn study_definition_is_native_undoable_and_validated_on_reopen() {
        let mut s = Session::default();
        let original = study();
        s.execute("study.create", &json!({"study":original})).unwrap();
        let mut edited = original.clone();
        edited["title"] = json!("Edited");
        s.execute("study.edit", &json!({"study":edited})).unwrap();
        s.execute("edit.undo", &json!({})).unwrap();
        assert_eq!(s.doc.gendesign_study.as_ref().unwrap().title, "Study fixture");
        s.execute("edit.redo", &json!({})).unwrap();
        assert_eq!(s.doc.gendesign_study.as_ref().unwrap().title, "Edited");
        let mut saved = serde_json::to_value(&*s.doc).unwrap();
        saved["gendesign_study"]["schema_version"] = json!(999);
        assert!(solidcraft_doc::Document::from_json(&saved.to_string()).is_err());
    }
    #[test]
    fn late_submission_reply_cannot_replace_newer_job() {
        let mut s = Session::default();
        s.execute("study.create", &json!({"study":study()})).unwrap();
        let host = Arc::new(FakeHost::default());
        s.study.host = Some(host.clone());
        let old = s.execute("study.solve", &json!({"revision_id":gendesign_contracts::id(),"idempotency_key":"old"})).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        let new = s.execute("study.solve", &json!({"revision_id":gendesign_contracts::id(),"idempotency_key":"new"})).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        host.replies.lock().unwrap().insert(new.clone(), Ok(json!({"job_id":"new-job"})));
        s.execute("study.poll", &json!({"ticket":new})).unwrap();
        host.replies.lock().unwrap().insert(old.clone(), Ok(json!({"job_id":"old-job"})));
        let result = s.execute("study.poll", &json!({"ticket":old})).unwrap();
        assert_eq!(result["superseded"], true);
        assert_eq!(s.study.job.as_deref(), Some("new-job"));
    }
}
