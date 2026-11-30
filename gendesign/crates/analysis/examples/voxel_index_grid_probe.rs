//! Run one explicitly experimental indexed voxel grid and retain refusals.
use gendesign_analysis::{
    geometry::inspect_3mf, mesh_topology, voxel::voxelize_experimental_indexed,
};
use gendesign_contracts::{canonical, digest};
use serde_json::json;
use std::{env, fs};
fn run() -> Result<(), String> {
    let a: Vec<String> = env::args().skip(1).collect();
    if a.len() != 4 {
        return Err("usage: probe SURFACE OBJECT SPACING NEW_OUTPUT".into());
    }
    let raw = fs::read(&a[0]).map_err(|e| e.to_string())?;
    let object = a[1].parse().map_err(|_| "OBJECT_INVALID")?;
    let h: f64 = a[2].parse().map_err(|_| "SPACING_INVALID")?;
    let s = inspect_3mf(&raw, object, 1e-9)?;
    let result = match voxelize_experimental_indexed(&s, h) {
        Ok((v, d)) => {
            json!({"status":"completed","grid_dimensions":v.grid_dimensions,"nodes":v.mesh.nodes_m.len(),"cells":v.mesh.cells.len(),"volume_difference":v.relative_volume_difference,"mesh_sha256":digest(&canonical(&v.mesh)?),"topology":mesh_topology::inspect(&v.mesh)?,"diagnostics":d,"analysis_ready":false})
        }
        Err(error) => json!({"status":"refused","error":error,"analysis_ready":false}),
    };
    let report = json!({"source_sha256":digest(&raw),"requested_spacing_m":h,"result":result,"limitations":["heuristic broad-phase has no conservative proof","not compared exhaustively at this resolution","no source CAD or boundary qualification","no physical calibration"]});
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&a[3])
        .map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(file, &report).map_err(|e| e.to_string())?;
    println!(
        "{}",
        String::from_utf8(canonical(&report)?).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
