//! Exercise native capture without a socket; the sink records the request only.
use gendesign_contracts::{LoadCase, Objective, Region, RegionRole, Request, Study, VERSION};
use serde_json::json;
use solidcraft_engine::{
    Session,
    study::{Host, Task},
};
use std::{
    env, fs,
    path::Path,
    sync::{Arc, Mutex},
};

#[derive(Default)]
struct Sink(Mutex<Vec<Request>>);
impl Host for Sink {
    fn submit(&self, task: Task) -> Result<String, String> {
        self.0.lock().map_err(|e| e.to_string())?.push(task()?);
        Ok(gendesign_contracts::id())
    }
    fn poll(&self, _: &str) -> Option<Result<serde_json::Value, String>> {
        None
    }
}
fn run() -> Result<(), String> {
    let output = env::args().nth(1).ok_or("output directory required")?;
    fs::create_dir(Path::new(&output)).map_err(|e| e.to_string())?;
    let mut s = Session::default();
    let bracket = serde_json::from_str(include_str!("../../../examples/bracket.json")).map_err(|e| e.to_string())?;
    s.run_script(&bracket).map_err(|e| e.to_string())?;
    let face_reply = s.execute("model.faces", &json!({"body":"Bracket"})).map_err(|e| e.to_string())?;
    let faces: Vec<_> = face_reply["faces"].as_array().ok_or("missing faces")?.iter().filter(|f| f["exact"] == true).collect();
    let support = faces.first().and_then(|f| f["name"].as_str()).ok_or("missing support face")?;
    let load = faces.get(1).and_then(|f| f["name"].as_str()).ok_or("missing load face")?;
    let study = Study {
        schema_version: VERSION,
        project_id: gendesign_contracts::id(),
        study_id: gendesign_contracts::id(),
        title: "Experimental capture".into(),
        regions: vec![
            Region { name: "support".into(), body: "Bracket".into(), face: support.into(), role: RegionRole::Support },
            Region { name: "load".into(), body: "Bracket".into(), face: load.into(), role: RegionRole::Load },
        ],
        load_cases: vec![
            LoadCase { name: "mount".into(), region: "support".into(), force_n: [0.; 3], fixed_dofs: [true; 3] },
            LoadCase { name: "service".into(), region: "load".into(), force_n: [0., -10., 0.], fixed_dofs: [false; 3] },
        ],
        process_profile: json!({"schema_version":1,"provisional":true}),
        material_card: None,
        objective: Objective { kind: "minimum_compliance".into(), material_fraction: 0.5 },
        service_temperature_k: 293.15,
        load_duration_s: 1.,
        build_rotation: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        generation: None,
    };
    s.execute("study.create", &json!({"study":study})).map_err(|e| e.to_string())?;
    let sink = Arc::new(Sink::default());
    s.study.host = Some(sink.clone());
    let binary_key = "capture-replay/state.bin";
    s.doc_mut().plugin_data.insert(binary_key.into(), vec![0, 255].into());
    let refusal = s.execute("study.capture", &json!({})).err().ok_or("binary plugin data was accepted")?.to_string();
    if !refusal.contains(solidcraft_io::JSON_CANT_CARRY)
        || !sink.0.lock().map_err(|e| e.to_string())?.is_empty()
        || s.doc.plugin_data.get(binary_key).map(|p| p.as_bytes()) != Some(&[0, 255][..])
    {
        return Err("binary plugin refusal lost data or submitted a request".into());
    }
    s.doc_mut().plugin_data.remove(binary_key);
    if s.execute("study.capture", &json!({"tessellation_tolerance_mm":0.00001})).is_ok() {
        return Err("invalid tolerance accepted".into());
    }
    s.execute("study.capture", &json!({"tessellation_tolerance_mm":0.00025})).map_err(|e| e.to_string())?;
    let mut requests = sink.0.lock().map_err(|e| e.to_string())?;
    if requests.len() != 1 {
        return Err("unexpected request count".into());
    }
    let Request::Capture { capture } = requests.remove(0) else { return Err("unexpected request".into()) };
    if capture.face_map["tessellation"]["tolerance_mm"] != 0.00025 || capture.face_map["tessellation"]["certified_cad_error_bound"] != false {
        return Err("missing provenance".into());
    }
    fs::write(Path::new(&output).join("surface.3mf"), &capture.surface.bytes).map_err(|e| e.to_string())?;
    fs::write(Path::new(&output).join("face-map.json"), serde_json::to_vec_pretty(&capture.face_map).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    fs::write(
        Path::new(&output).join("request.json"),
        serde_json::to_vec(&Request::Capture { capture: capture.clone() }).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    println!(
        "{}",
        json!({"surface_sha256":gendesign_contracts::digest(&capture.surface.bytes), "tessellation":capture.face_map["tessellation"], "invalid_tolerance_refused":true, "binary_plugin_refused_without_losing_data":true, "scope":"request_captured_in_memory_no_service"})
    );
    Ok(())
}
/// Re-open a retained synthetic source and ask the current host to capture it again.
/// Historical input bytes are never edited or relabelled.
fn recapture_fixture(input: &str, output: &str) -> Result<(), String> {
    let old: gendesign_contracts::Capture = serde_json::from_slice(&fs::read(input).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let out = Path::new(output);
    fs::create_dir(out).map_err(|e| e.to_string())?;
    let source = out.join("previous-source.sc");
    fs::write(&source, &old.source.bytes).map_err(|e| e.to_string())?;
    let mut session = Session::default();
    session.execute("doc.open", &json!({"path":source})).map_err(|e| e.to_string())?;
    session.execute("study.create", &json!({"study":old.study})).map_err(|e| e.to_string())?;
    let sink = Arc::new(Sink::default());
    session.study.host = Some(sink.clone());
    session.execute("study.capture", &json!({})).map_err(|e| e.to_string())?;
    let mut requests = sink.0.lock().map_err(|e| e.to_string())?;
    if requests.len() != 1 {
        return Err("unexpected fixture request count".into());
    }
    let Request::Capture { capture } = requests.remove(0) else { return Err("unexpected fixture request".into()) };
    if capture.study != old.study || capture.host_commit != gendesign_contracts::HOST_COMMIT {
        return Err("fixture study or current host identity changed unexpectedly".into());
    }
    fs::write(out.join("capture.json"), serde_json::to_vec(&capture).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let doc: serde_json::Value = serde_json::from_slice(&capture.source.bytes).map_err(|e| e.to_string())?;
    println!(
        "{}",
        json!({"host_commit":capture.host_commit,"source_format":doc["format"],"source_sha256":gendesign_contracts::digest(&capture.source.bytes),"study_preserved":true,"scope":"synthetic fixture recaptured by current host; not native-codec qualification"})
    );
    Ok(())
}
fn main() -> Result<(), String> {
    solidcraft_engine_app::install();
    let args: Vec<_> = env::args().skip(1).collect();
    if let [flag, input, output] = args.as_slice()
        && flag == "--recapture-fixture"
    {
        return recapture_fixture(input, output);
    }
    run()
}
