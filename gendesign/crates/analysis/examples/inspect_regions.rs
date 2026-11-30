//! Inspect explicitly named, exact face bindings for a captured SolidCraft revision.
use gendesign_analysis::geometry::{inspect_3mf, inspect_planar_region};
use serde_json::{Value, json};
use std::{env, fs};
fn run() -> Result<(), String> {
    let mut a = env::args().skip(1);
    let surface = fs::read(a.next().ok_or("3MF path missing")?).map_err(|e| e.to_string())?;
    let face_map: Value = serde_json::from_slice(
        &fs::read(a.next().ok_or("face map path missing")?).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let revision: Value = serde_json::from_slice(
        &fs::read(a.next().ok_or("revision path missing")?).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let bindings = face_map["bindings"].as_array().ok_or("bindings missing")?;
    let regions = revision["study"]["regions"]
        .as_array()
        .ok_or("study regions missing")?;
    let mut result = Vec::new();
    for region in regions {
        let body = region["body"].as_str().ok_or("body missing")?;
        let face = region["face"].as_str().ok_or("face missing")?;
        let matches: Vec<_> = bindings
            .iter()
            .filter(|b| b["body"].as_str() == Some(body) && b["face"].as_str() == Some(face))
            .collect();
        if matches.len() != 1 || matches[0]["exact"].as_bool() != Some(true) {
            return Err("REGION_AMBIGUOUS".into());
        }
        let b = matches[0];
        let object = b["object_id"].as_u64().ok_or("object missing")?;
        let tag = b["face_index"].as_u64().ok_or("face index missing")?;
        let area = b["area_mm2"].as_f64().ok_or("area missing")? * 1e-6;
        let inspected = inspect_3mf(&surface, object, 1e-9)?;
        let outcome = inspect_planar_region(&inspected, tag, area, 0.01, 1e-6);
        result.push(match outcome {
            Ok(r) => {
                json!({"name":region["name"],"role":region["role"],"inspection":r,"pass":true})
            }
            Err(e) => json!({"name":region["name"],"role":region["role"],"error":e,"pass":false}),
        });
    }
    println!(
        "{}",
        json!({"area_tolerance":0.01,"plane_tolerance_m":1e-6,"regions":result,"volume_mesh_transfer_checked":false,"self_intersections_checked":false})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
