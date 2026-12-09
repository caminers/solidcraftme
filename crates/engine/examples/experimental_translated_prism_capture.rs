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
    let bracket = json!({"commands":[
        {"command":"sketch.create","params":{"plane":"XY","name":"Profile"}},
        {"command":"sketch.line","params":{"points":[[-125,125],[125,125],[125,250],[-125,250]],"closed":true,"ids":["a","b","c","d"]}},
        {"command":"sketch.finish","params":{}},
        {"command":"solid.extrude","params":{"distance":375,"body_name":"Bracket"}}
    ]});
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
        json!({"surface_sha256":gendesign_contracts::digest(&capture.surface.bytes), "tessellation":capture.face_map["tessellation"], "invalid_tolerance_refused":true, "scope":"request_captured_in_memory_no_service"})
    );
    Ok(())
}
fn main() -> Result<(), String> {
    solidcraft_engine_app::install();
    run()
}
