//! Rebuild a saved native design and report B-rep face planes; diagnostic only.
use serde_json::json;
use solidcraft_engine::Session;
use solidcraft_engine::geom::PlaneGeom as _;
use std::{env, fs};
fn run() -> Result<(), String> {
    let path = env::args().nth(1).ok_or("native design path required")?;
    let bytes = fs::read(&path).map_err(|e| e.to_string())?;
    let doc = solidcraft_io::read_design(&bytes).map_err(|e| e.to_string())?;
    let mut session = Session::new(doc);
    session.refresh();
    if session.doc.features.iter().any(|f| session.model.result(f.id).is_some_and(|v| v.error.is_some())) {
        return Err("REBUILD_FAILED".into());
    }
    let state = session.world_state().map_err(|e| e.to_string())?;
    let mut bodies = Vec::new();
    for body in &state.bodies {
        let names = session.execute("model.faces", &json!({"body":body.name})).map_err(|e| e.to_string())?;
        let face_names = names["faces"].as_array().ok_or("FACE_LIST_INVALID")?;
        let mut faces = Vec::new();
        for face in face_names {
            let index = face["index"].as_u64().ok_or("FACE_INDEX_INVALID")? as usize;
            let plane = body.body.planar_face(index);
            faces.push(json!({"index":index,"name":face["name"],"exact_name":face["exact"],"area_mm2":face["area"],"native_line_loops":body.body.research_face_line_loops(index),"native_planar_surface":plane.map(|p|json!({"origin_mm":[p.origin.x,p.origin.y,p.origin.z],"normal":[p.normal().x,p.normal().y,p.normal().z]}))}));
        }
        bodies.push(json!({"name":body.name,"is_mesh":body.body.is_mesh(),"shells":body.body.shell_count(),"faces":body.body.face_count(),"edges":body.body.edge_count(),"vertices":body.body.vertex_count(),"validity":body.body.validity(),"face_planes":faces}));
    }
    println!(
        "{}",
        json!({"source_sha256":gendesign_contracts::digest(&bytes),"bodies":bodies,"scope":"host_kernel_native_line_loop_diagnostic_only"})
    );
    Ok(())
}
fn main() -> Result<(), String> {
    solidcraft_engine_app::install();
    run()
}
