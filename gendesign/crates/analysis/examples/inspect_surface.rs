//! Inspect a tagged 3MF without claiming that it is solver-ready.
use gendesign_analysis::geometry::inspect_3mf;
use std::{env, fs};
fn run() -> Result<(), String> {
    let path = env::args()
        .nth(1)
        .ok_or("usage: inspect_surface file.3mf object_id")?;
    let id = env::args()
        .nth(2)
        .ok_or("object_id missing")?
        .parse()
        .map_err(|_| "invalid object_id")?;
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let s = inspect_3mf(&bytes, id, 1e-9)?;
    println!(
        "{}",
        serde_json::json!({"object_id":s.object_id,"vertices":s.points_m.len(),"triangles":s.triangles.len(),"area_by_face_m2":s.area_by_face_m2,"signed_volume_m3":s.signed_volume_m3,"bounds_min_m":s.bounds_min_m,"bounds_max_m":s.bounds_max_m,"weld_tolerance_m":s.weld_tolerance_m,"max_weld_displacement_m":s.max_weld_displacement_m,"self_intersections_checked":s.self_intersections_checked})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
