//! Captured-bracket host command using an in-process service, not a desktop/socket test.
use gendesign_contracts::{Request, Revision, canonical, digest};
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
struct InProcess {
    service: Service,
    replies: Arc<Mutex<BTreeMap<String, Result<Value, String>>>>,
}
impl Host for InProcess {
    fn submit(&self, _task: Task) -> Result<String, String> {
        Err("UNSUPPORTED".into())
    }
    fn poll(&self, ticket: &str) -> Option<Result<Value, String>> {
        self.replies.lock().ok()?.remove(ticket)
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
                    let wire = canonical(req)?;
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
}
fn execute(s: &mut Session, name: &str, p: Value) -> Result<Value, String> {
    s.execute(name, &p).map_err(|e| e.to_string())
}
fn await_ticket(s: &mut Session, ticket: &str) -> Result<Value, String> {
    let start = Instant::now();
    loop {
        let r = execute(s, "study.poll", json!({"ticket":ticket}))?;
        if r["pending"] == false {
            return Ok(r);
        }
        if start.elapsed() > Duration::from_secs(60) {
            return Err("TIMEOUT".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("usage: CAPTURE_JSON NEW_OUTPUT_DIR".into());
    }
    let raw = fs::read(&args[0]).map_err(|e| e.to_string())?;
    let request: Request = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let Request::Capture { capture } = request else { return Err("CAPTURE_REQUIRED".into()) };
    let study = capture.study.clone();
    fs::create_dir(&args[1]).map_err(|e| e.to_string())?;
    let output = Path::new(&args[1]);
    let service = Service::open(&output.join("service"))?;
    let revision: Revision = serde_json::from_value(service.handle(Request::Capture { capture })?).map_err(|e| e.to_string())?;
    let catalog =
        service.handle(Request::ResearchCapturedObjects { project_id: study.project_id.clone(), revision_id: revision.revision_id.clone() })?;
    let object = catalog["objects"][0]["object_id"].as_u64().ok_or("OBJECT_MISSING")?;
    let mut session = Session::default();
    session.study.host = Some(Arc::new(InProcess { service, replies: Default::default() }));
    execute(&mut session, "study.create", json!({"study":study}))?;
    let mesh = output.join("mesh.json");
    let mut params = json!({"path":mesh.to_str().ok_or("PATH_INVALID")?,"object_id":object,"revision_id":revision.revision_id,"max_spacing_m":0.002,"dimensions":[40,31,20]});
    if execute(&mut session, "study.generate_research_indexed_voxel", params.clone()).is_ok() {
        return Err("ACK_NOT_REQUIRED".into());
    }
    params["acknowledge_heuristic"] = json!(true);
    let start = Instant::now();
    let pending = execute(&mut session, "study.generate_research_indexed_voxel", params.clone())?;
    let dispatch_ms = start.elapsed().as_secs_f64() * 1000.;
    let reply = await_ticket(&mut session, pending["ticket"].as_str().ok_or("TICKET_MISSING")?)?;
    let data = fs::read(&mesh).map_err(|e| e.to_string())?;
    let result = &reply["result"];
    if result["analysis_admitted"] != false
        || result["revision_id"] != revision.revision_id
        || result["project_id"] != revision.study.project_id
        || result["source_surface_sha256"] != revision.surface.digest
        || result["face_map_sha256"] != revision.face_map.digest
        || result["mesh_sha256"] != digest(&data)
        || result["topology"]["cells"] != 7728
    {
        return Err("BRACKET_RESPONSE_INVALID".into());
    }
    let retry = execute(&mut session, "study.generate_research_indexed_voxel", params.clone())?;
    if await_ticket(&mut session, retry["ticket"].as_str().ok_or("TICKET_MISSING")?).is_ok() {
        return Err("OVERWRITE_ACCEPTED".into());
    }
    params["path"] = json!(output.join("wrong-object.json").to_str().ok_or("PATH_INVALID")?);
    params["object_id"] = json!(u64::MAX);
    let wrong = execute(&mut session, "study.generate_research_indexed_voxel", params)?;
    if await_ticket(&mut session, wrong["ticket"].as_str().ok_or("TICKET_MISSING")?).is_ok() {
        return Err("WRONG_OBJECT_ACCEPTED".into());
    }
    let report = json!({"status":"passed_in_process","capture_sha256":digest(&raw),"source_surface_sha256":revision.surface.digest,"face_map_sha256":revision.face_map.digest,"mesh_sha256":digest(&data),"mesh_bytes":data.len(),"cells":result["topology"]["cells"],"nodes":result["topology"]["nodes"],"analysis_admitted":false,"explicit_historical_revision":true,"ack_required":true,"existing_destination_refused":true,"wrong_object_refused":true,"dispatch_milliseconds":dispatch_ms,"limitations":["in-process service and host, no socket or interactive desktop","captured tessellation and heuristic voxel mesh are unqualified","load and support transfer still fail full qualification","no physical material calibration"]});
    fs::write(output.join("receipt.json"), serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}
fn main() -> Result<(), String> {
    solidcraft_engine_app::install();
    run()
}
