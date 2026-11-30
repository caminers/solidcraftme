//! Versioned numerical run controls. All file/network work belongs to the native Host.
use crate::{
    CommandSpec, EngineError, Result, Session,
    analysis_study::Pending,
    schema::{TypedContract, analysis as schema, output_schema_for},
};
use gendesign_contracts::{
    Request,
    analysis_contract::{AnalysisRun, RunState},
    analysis_selection::AnalysisSelection,
    canonical, valid_id,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
const REGISTER: TypedContract<schema::Register> = TypedContract::new();
const STATUS: TypedContract<schema::Status> = TypedContract::new();
const CONTROL: TypedContract<schema::Control> = TypedContract::new();
const PATH: TypedContract<schema::Path> = TypedContract::new();
const FIELD: TypedContract<schema::Field> = TypedContract::new();
const POLL: TypedContract<schema::Poll> = TypedContract::new();
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("study.analysis_register", "Register Numerical Analysis", crate::checked!("study.analysis_register", register))
        .icon("play")
        .doc_only()
        .noundo()
        .contract(&REGISTER)
        .output(output_schema_for::<schema::Ticket>),
    CommandSpec::new("study.analysis_status", "Numerical Analysis Status", crate::checked!("study.analysis_status", status))
        .icon("checkpoint")
        .doc_only()
        .noundo()
        .contract(&STATUS)
        .output(output_schema_for::<schema::Ticket>),
    CommandSpec::new("study.analysis_cancel", "Cancel Numerical Analysis", crate::checked!("study.analysis_cancel", cancel))
        .icon("stop")
        .doc_only()
        .noundo()
        .contract(&CONTROL)
        .output(output_schema_for::<schema::Ticket>),
    CommandSpec::new("study.analysis_retry", "Retry Numerical Analysis", crate::checked!("study.analysis_retry", retry))
        .icon("play")
        .doc_only()
        .noundo()
        .contract(&CONTROL)
        .output(output_schema_for::<schema::Ticket>),
    CommandSpec::new("study.analysis_export", "Export Numerical Analysis", crate::checked!("study.analysis_export", export))
        .icon("export")
        .doc_only()
        .noundo()
        .contract(&PATH)
        .output(output_schema_for::<schema::Ticket>),
    CommandSpec::new("study.inspect_analysis_bundle", "Inspect Numerical Analysis Bundle", crate::checked!("study.inspect_analysis_bundle", inspect))
        .icon("measure")
        .doc_only()
        .noundo()
        .contract(&PATH)
        .output(output_schema_for::<schema::Ticket>),
    CommandSpec::new("study.inspect_analysis_field", "Inspect Numerical Analysis Field", crate::checked!("study.inspect_analysis_field", field))
        .icon("measure")
        .doc_only()
        .noundo()
        .contract(&FIELD)
        .output(output_schema_for::<schema::Ticket>),
    CommandSpec::new("study.analysis_poll", "Receive Numerical Analysis Reply", crate::checked!("study.analysis_poll", poll))
        .icon("folder")
        .doc_only()
        .noundo()
        .contract(&POLL)
        .output(output_schema_for::<schema::PollReply>),
];
fn error(e: impl ToString) -> EngineError {
    EngineError::Other(e.to_string())
}
fn params<T: DeserializeOwned>(p: &Value) -> Result<T> {
    serde_json::from_value(p.clone()).map_err(error)
}
fn scope(s: &Session) -> Result<(String, String)> {
    let study = s.doc.gendesign_study.as_ref().ok_or_else(|| error("STUDY_MISSING"))?;
    study.validate_for_capture().map_err(error)?;
    if s.study.analysis.serial == u64::MAX {
        return Err(error("ANALYSIS_SERIAL_LIMIT"));
    }
    if s.study.pending.len() + s.study.analysis.pending.len() >= 16 {
        return Err(error("REQUEST_LIMIT"));
    }
    Ok((study.project_id.clone(), study.study_id.clone()))
}
fn selected(s: &Session) -> Result<AnalysisSelection> {
    let (project, study) = scope(s)?;
    let selected = s.doc.gendesign_analysis.clone().ok_or_else(|| error("ANALYSIS_SELECTION_MISSING"))?;
    selected.validate().map_err(error)?;
    if selected.project_id != project || selected.study_id != study {
        return Err(error("ANALYSIS_SELECTION_SCOPE_INVALID"));
    }
    Ok(selected)
}
fn path(value: &str) -> Result<()> {
    if value.is_empty() || value.len() > 4096 || value.chars().any(char::is_control) || !std::path::Path::new(value).is_absolute() {
        return Err(error("ANALYSIS_PATH_INVALID"));
    }
    solidcraft_io::vfs::check(value).map_err(error)
}
fn pending(s: &mut Session, operation: &'static str, expected: Option<AnalysisSelection>, context: Value, ticket: String) -> Result<Value> {
    let (project, study) = scope(s)?;
    if !valid_id(&ticket) || s.study.analysis.pending.contains_key(&ticket) {
        return Err(error("ANALYSIS_TICKET_INVALID"));
    }
    let serial = s.study.analysis.serial.checked_add(1).ok_or_else(|| error("ANALYSIS_SERIAL_LIMIT"))?;
    s.study.analysis.serial = serial;
    s.study.analysis.pending.insert(ticket.clone(), Pending { serial, project, study, operation, expected, context });
    Ok(json!({"ticket":ticket,"pending":true}))
}
fn register(s: &mut Session, p: &Value) -> Result<Value> {
    let p: schema::Register = params(p)?;
    scope(s)?;
    for value in [&p.request_path, &p.input_path, &p.profile_path] {
        path(value)?;
    }
    if s.study.pending.values().any(|p| p.operation == "capture") {
        return Err(error("CAPTURE_PENDING"));
    }
    let revision = s.study.revision.clone().ok_or_else(|| error("CAPTURE_REQUIRED"))?;
    if s.doc.gendesign_study.as_ref() != Some(&revision.study) || crate::study::fingerprint(s).map_err(error)? != revision.geometry_fingerprint {
        return Err(error("CAPTURE_STALE"));
    }
    let ticket = s
        .study
        .host
        .as_ref()
        .ok_or_else(|| error("SERVICE_UNAVAILABLE"))?
        .register_analysis_files(p.request_path, p.input_path, p.profile_path, revision)
        .map_err(error)?;
    pending(s, "register", None, Value::Null, ticket)
}
fn status(s: &mut Session, p: &Value) -> Result<Value> {
    let p: schema::Status = params(p)?;
    let (project, _) = scope(s)?;
    let current = s.doc.gendesign_analysis.clone();
    let run = p.run_id.or_else(|| current.as_ref().map(|v| v.run_id.clone())).ok_or_else(|| error("ANALYSIS_SELECTION_MISSING"))?;
    if !valid_id(&run) {
        return Err(error("ANALYSIS_RUN_ID_INVALID"));
    }
    let expected = current.filter(|v| v.run_id == run);
    let context = json!({"run_id":run});
    let ticket = s
        .study
        .host
        .as_ref()
        .ok_or_else(|| error("SERVICE_UNAVAILABLE"))?
        .submit(Box::new(move || Ok(Request::AnalysisStatus { project_id: project, run_id: run })))
        .map_err(error)?;
    pending(s, "status", expected, context, ticket)
}
fn cancel(s: &mut Session, p: &Value) -> Result<Value> {
    control(s, p, false)
}
fn retry(s: &mut Session, p: &Value) -> Result<Value> {
    control(s, p, true)
}
fn control(s: &mut Session, p: &Value, retry: bool) -> Result<Value> {
    let p: schema::Control = params(p)?;
    let chosen = selected(s)?;
    let last = s.study.analysis.status.as_ref().ok_or_else(|| error("ANALYSIS_STATUS_REQUIRED"))?;
    let (observed, run) = AnalysisSelection::from_status(last, &chosen.project_id, &chosen.study_id).map_err(error)?;
    if chosen != observed || run.generation != p.expected_generation {
        return Err(error("ANALYSIS_EXPECTED_GENERATION_MISMATCH"));
    }
    if if retry {
        !matches!(run.state, RunState::Failed { .. } | RunState::Cancelled { .. })
    } else {
        !matches!(run.state, RunState::Queued | RunState::Running { .. })
    } {
        return Err(error("ANALYSIS_CONTROL_STATE_INVALID"));
    }
    let project = chosen.project_id.clone();
    let id = chosen.run_id.clone();
    let ticket = s
        .study
        .host
        .as_ref()
        .ok_or_else(|| error("SERVICE_UNAVAILABLE"))?
        .submit(Box::new(move || {
            Ok(if retry {
                Request::AnalysisRetry { project_id: project, run_id: id, expected_generation: p.expected_generation }
            } else {
                Request::AnalysisCancel { project_id: project, run_id: id, expected_generation: p.expected_generation }
            })
        }))
        .map_err(error)?;
    pending(s, if retry { "retry" } else { "cancel" }, Some(chosen), json!({"generation":p.expected_generation}), ticket)
}
fn export(s: &mut Session, p: &Value) -> Result<Value> {
    let p: schema::Path = params(p)?;
    path(&p.path)?;
    let selected = selected(s)?;
    let last = s.study.analysis.status.as_ref().ok_or_else(|| error("ANALYSIS_STATUS_REQUIRED"))?;
    let (observed, run) = AnalysisSelection::from_status(last, &selected.project_id, &selected.study_id).map_err(error)?;
    if selected != observed || !matches!(run.state, RunState::Completed { .. }) {
        return Err(error("ANALYSIS_RUN_NOT_COMPLETED"));
    }
    let ticket =
        s.study.host.as_ref().ok_or_else(|| error("SERVICE_UNAVAILABLE"))?.export_analysis(selected.clone(), p.path.clone()).map_err(error)?;
    let result = pending(s, "export", Some(selected), json!({"path":p.path}), ticket)?;
    s.study.analysis.inspection = None;
    Ok(result)
}
fn inspect(s: &mut Session, p: &Value) -> Result<Value> {
    let p: schema::Path = params(p)?;
    inspect_request(s, p.path, None)
}
fn field(s: &mut Session, p: &Value) -> Result<Value> {
    let p: schema::Field = params(p)?;
    if p.case_name.is_empty()
        || p.case_name.len() > 128
        || p.case_name.chars().any(char::is_control)
        || !["displacement", "reaction", "strain", "stress"].contains(&p.quantity.as_str())
    {
        return Err(error("ANALYSIS_FIELD_SELECTION_INVALID"));
    }
    inspect_request(s, p.path, Some((p.case_name, p.quantity, p.record_index)))
}
fn inspect_request(s: &mut Session, file: String, field: Option<(String, String, u64)>) -> Result<Value> {
    path(&file)?;
    let selected = selected(s)?;
    let context = json!({"path":file,"field":field});
    let ticket = s.study.host.as_ref().ok_or_else(|| error("SERVICE_UNAVAILABLE"))?.inspect_analysis(selected.clone(), file, field).map_err(error)?;
    let result = pending(s, "inspect", Some(selected), context, ticket)?;
    s.study.analysis.inspection = None;
    Ok(result)
}
fn follows(prior: &AnalysisRun, next: &AnalysisRun) -> Result<()> {
    if next.generation < prior.generation || next.recorded_at_ms < prior.recorded_at_ms {
        return Err(error("ANALYSIS_STATUS_REGRESSED"));
    }
    if next.generation == prior.generation {
        if matches!(prior.state, RunState::Completed { .. } | RunState::Cancelled { .. } | RunState::Failed { .. })
            && canonical(prior).map_err(error)? != canonical(next).map_err(error)?
        {
            return Err(error("ANALYSIS_STATUS_REGRESSED"));
        }
        if matches!(prior.state, RunState::Running { .. }) && matches!(next.state, RunState::Queued) {
            return Err(error("ANALYSIS_STATUS_REGRESSED"));
        }
    }
    Ok(())
}
fn poll(s: &mut Session, p: &Value) -> Result<Value> {
    let p: schema::Poll = params(p)?;
    let ticket = p.ticket.clone();
    let result = poll_ticket(s, p);
    let outcome = match &result {
        Ok(value) if value["pending"] == false => {
            Some(json!({"ticket":ticket,"ok":value["superseded"]!=true,"superseded":value["superseded"]==true,"error":null}))
        }
        Err(error) => Some(json!({"ticket":ticket,"ok":false,"superseded":false,"error":error.to_string()})),
        _ => None,
    };
    if let Some(outcome) = outcome {
        if s.study.analysis.outcomes.len() >= 16 {
            s.study.analysis.outcomes.pop_front();
        }
        s.study.analysis.outcomes.push_back(outcome);
    }
    result
}
fn poll_ticket(s: &mut Session, p: schema::Poll) -> Result<Value> {
    let pending = s.study.analysis.pending.get(&p.ticket).cloned().ok_or_else(|| error("ANALYSIS_TICKET_UNKNOWN"))?;
    let Some(reply) = s.study.host.as_ref().and_then(|h| h.poll(&p.ticket)) else {
        return Ok(json!({"ticket":p.ticket,"pending":true}));
    };
    s.study.analysis.pending.remove(&p.ticket);
    let study = s.doc.gendesign_study.as_ref().ok_or_else(|| error("DOCUMENT_CHANGED"))?;
    if study.project_id != pending.project || study.study_id != pending.study {
        return Err(error("DOCUMENT_CHANGED"));
    }
    if pending.serial != s.study.analysis.serial {
        return Ok(json!({"ticket":p.ticket,"pending":false,"superseded":true}));
    }
    let result = reply.map_err(error)?;
    match pending.operation {
        "register" | "status" | "cancel" | "retry" => {
            let (chosen, run) = AnalysisSelection::from_status(&result, &pending.project, &pending.study).map_err(error)?;
            if pending.expected.as_ref().is_some_and(|v| v != &chosen) || pending.context["run_id"].as_str().is_some_and(|v| v != chosen.run_id) {
                return Err(error("ANALYSIS_REPLY_SELECTION_MISMATCH"));
            }
            if pending.operation == "cancel"
                && (!matches!(run.state, RunState::Cancelled { .. }) || pending.context["generation"].as_u64() != Some(run.generation))
            {
                return Err(error("ANALYSIS_CANCEL_RESPONSE_INVALID"));
            }
            if pending.operation == "retry"
                && (!matches!(run.state, RunState::Queued)
                    || pending.context["generation"].as_u64().and_then(|g| g.checked_add(1)) != Some(run.generation))
            {
                return Err(error("ANALYSIS_RETRY_RESPONSE_INVALID"));
            }
            if let Some(prior) = &s.study.analysis.status
                && prior["run"]["project_id"] == chosen.project_id
                && prior["run"]["study_id"] == chosen.study_id
            {
                let (old, prior) = AnalysisSelection::from_status(prior, &pending.project, &pending.study).map_err(error)?;
                if old == chosen {
                    follows(&prior, &run)?;
                }
            }
            s.study.analysis.status = Some(result.clone());
            if s.doc.gendesign_analysis.as_ref() != Some(&chosen) {
                s.study.analysis.inspection = None;
                s.doc_mut().gendesign_analysis = Some(chosen);
            }
        }
        "export" | "inspect" => {
            let selected = pending.expected.ok_or_else(|| error("ANALYSIS_REPLY_CONTEXT_MISSING"))?;
            selected.bind_summary(&result).map_err(error)?;
            if result["path"] != pending.context["path"] {
                return Err(error("ANALYSIS_REPLY_PATH_MISMATCH"));
            }
            if let Some(field) = pending.context["field"].as_array()
                && (field.len() != 3
                    || result["field"]["case_name"] != field[0]
                    || result["field"]["quantity"] != field[1]
                    || result["field"]["record_index"] != field[2])
            {
                return Err(error("ANALYSIS_REPLY_FIELD_MISMATCH"));
            }
            s.study.analysis.inspection = Some(result.clone());
        }
        _ => return Err(error("ANALYSIS_OPERATION_INVALID")),
    }
    Ok(json!({"ticket":p.ticket,"pending":false,"result":result}))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use std::{
        collections::BTreeMap,
        sync::{Arc, Mutex},
    };
    #[derive(Default)]
    struct Host {
        replies: Mutex<BTreeMap<String, std::result::Result<Value, String>>>,
        requests: Mutex<Vec<Request>>,
    }
    impl crate::study::Host for Host {
        fn submit(&self, task: crate::study::Task) -> std::result::Result<String, String> {
            self.requests.lock().unwrap().push(task()?);
            Ok(gendesign_contracts::id())
        }
        fn export(&self, _: Request, _: String) -> std::result::Result<String, String> {
            Err("unused".into())
        }
        fn poll(&self, ticket: &str) -> Option<std::result::Result<Value, String>> {
            self.replies.lock().unwrap().remove(ticket)
        }
    }
    fn setup() -> (Session, Arc<Host>, Value) {
        let fixture: Value = serde_json::from_str(include_str!("../../../../gendesign/crates/contracts/testdata/analysis-execution.json")).unwrap();
        let capture: gendesign_contracts::Capture =
            serde_json::from_str(include_str!("../../../../gendesign/crates/service/testdata/analysis-capture.json")).unwrap();
        let mut session = Session::default();
        session.doc_mut().gendesign_study = Some(capture.study);
        let host = Arc::new(Host::default());
        session.study.host = Some(host.clone());
        (session, host, fixture["run"].clone())
    }
    fn response(run: Value) -> Value {
        let bytes = canonical(&run).unwrap();
        let head =
            json!({"digest":gendesign_contracts::digest(&bytes),"bytes":bytes.len(),"role":"analysis_run_record","media_type":"application/json"});
        json!({"schema_version":1,"run":run,"request":{"digest":run["request_sha256"],"bytes":100,"role":"analysis_request","media_type":"application/json"},"run_record":head,"history":[head],"analysis_admitted":false,"purpose":"numerical_verification","solver":"rust_hex8_v1","qualification":"not_evaluated"})
    }
    fn receive(s: &mut Session, h: &Host, ticket: &str, v: Value) -> Result<Value> {
        h.replies.lock().unwrap().insert(ticket.into(), Ok(v));
        s.execute("study.analysis_poll", &json!({"ticket":ticket}))
    }
    fn start(s: &mut Session, id: &str) -> String {
        s.execute("study.analysis_status", &json!({"run_id":id})).unwrap()["ticket"].as_str().unwrap().into()
    }
    #[test]
    fn late_reply_is_superseded_and_selection_survives_real_document_round_trip() {
        let (mut s, h, run) = setup();
        let id = run["run_id"].as_str().unwrap();
        let fingerprint = crate::study::fingerprint(&s).unwrap();
        let old = start(&mut s, id);
        let new = start(&mut s, id);
        assert_eq!(receive(&mut s, &h, &old, response(run.clone())).unwrap()["superseded"], true);
        assert!(s.doc.gendesign_analysis.is_none());
        receive(&mut s, &h, &new, response(run)).unwrap();
        assert_eq!(crate::study::fingerprint(&s).unwrap(), fingerprint);
        let reopened = solidcraft_doc::format::read(&s.doc.to_json()).unwrap();
        let selected = reopened.gendesign_analysis.clone();
        let mut reopened = Session::new(reopened);
        reopened.study.host = Some(h);
        assert_eq!(reopened.doc.gendesign_analysis, selected);
        assert!(reopened.study.analysis.status.is_none());
        assert!(reopened.execute("study.analysis_cancel", &json!({"expected_generation":1})).is_err());
        assert!(reopened.execute("study.analysis_status", &json!({})).is_ok());
    }
    #[test]
    fn wrong_project_request_and_regressed_terminal_reply_leave_selection_unchanged() {
        let (mut s, h, run) = setup();
        let id = run["run_id"].as_str().unwrap().to_owned();
        let ticket = start(&mut s, &id);
        receive(&mut s, &h, &ticket, response(run.clone())).unwrap();
        let selected = s.doc.gendesign_analysis.clone();
        let mut bad = run.clone();
        bad["project_id"] = json!(gendesign_contracts::id());
        let ticket = start(&mut s, &id);
        assert!(receive(&mut s, &h, &ticket, response(bad)).is_err());
        assert_eq!(s.doc.gendesign_analysis, selected);
        let mut bad = run.clone();
        bad["request_sha256"] = json!("f".repeat(64));
        let ticket = start(&mut s, &id);
        assert!(receive(&mut s, &h, &ticket, response(bad)).is_err());
        assert_eq!(s.doc.gendesign_analysis, selected);
        let mut bad = run;
        bad["state"] = json!({"kind":"queued"});
        let ticket = start(&mut s, &id);
        assert!(receive(&mut s, &h, &ticket, response(bad)).is_err());
        assert_eq!(s.doc.gendesign_analysis, selected);
    }
    #[test]
    fn generation_bound_controls_and_schema_refusals_do_not_dispatch_bad_requests() {
        let (mut s, h, mut run) = setup();
        run["state"] = json!({"kind":"queued"});
        let id = run["run_id"].as_str().unwrap().to_owned();
        let t = start(&mut s, &id);
        receive(&mut s, &h, &t, response(run)).unwrap();
        let before = h.requests.lock().unwrap().len();
        for p in [json!({"expected_generation":2}), json!({"expected_generation":1,"extra":true}), json!({"expected_generation":-1})] {
            assert!(s.execute("study.analysis_cancel", &p).is_err());
        }
        assert_eq!(h.requests.lock().unwrap().len(), before);
        let v = s.execute("study.analysis_cancel", &json!({"expected_generation":1})).unwrap();
        assert!(v["pending"].as_bool().unwrap());
        assert!(matches!(h.requests.lock().unwrap().last(), Some(Request::AnalysisCancel { expected_generation: 1, .. })));
    }
    #[test]
    fn every_new_command_has_schemas_and_junk_params_cannot_mutate_selection() {
        let (mut s, _, _) = setup();
        for command in COMMANDS {
            assert!(command.contract.is_some());
            assert!(command.output.is_some());
        }
        for id in [
            "study.analysis_register",
            "study.analysis_status",
            "study.analysis_cancel",
            "study.analysis_retry",
            "study.analysis_export",
            "study.inspect_analysis_bundle",
            "study.inspect_analysis_field",
            "study.analysis_poll",
        ] {
            assert!(s.execute(id, &json!({"junk":[1,2,3]})).is_err(), "{id}");
            assert!(s.doc.gendesign_analysis.is_none());
        }
    }
    #[test]
    fn terminal_ticket_outcomes_distinguish_failure_and_are_bounded() {
        let (mut s, h, run) = setup();
        let id = run["run_id"].as_str().unwrap();
        let failed = start(&mut s, id);
        h.replies.lock().unwrap().insert(failed.clone(), Err("BACKGROUND_INPUT_REFUSED".into()));
        assert!(s.execute("study.analysis_poll", &json!({"ticket":failed})).is_err());
        let outcome = s.study.analysis.outcomes.back().unwrap();
        assert_eq!(outcome["ticket"], failed);
        assert_eq!(outcome["ok"], false);
        assert!(outcome["error"].as_str().unwrap().contains("BACKGROUND_INPUT_REFUSED"));
        for _ in 0..20 {
            let ticket = start(&mut s, id);
            receive(&mut s, &h, &ticket, response(run.clone())).unwrap();
        }
        assert_eq!(s.study.analysis.outcomes.len(), 16);
        assert!(s.study.analysis.outcomes.iter().all(|o| o["ok"] == true));
    }
}
