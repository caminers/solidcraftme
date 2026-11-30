//! Research probe for mapping exact tagged SolidCraft planar regions to voxels.
use gendesign_analysis::{
    geometry::{inspect_3mf, inspect_planar_region},
    voxel::{map_planar_region_experimental, voxelize_experimental},
};
use serde_json::{Value, json};
use std::{env, fs};
fn run() -> Result<(), String> {
    let mut a = env::args().skip(1);
    let surface = fs::read(a.next().ok_or("3mf missing")?).map_err(|e| e.to_string())?;
    let map: Value = serde_json::from_slice(
        &fs::read(a.next().ok_or("map missing")?).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let revision: Value = serde_json::from_slice(
        &fs::read(a.next().ok_or("revision missing")?).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let h = a
        .next()
        .ok_or("spacing missing")?
        .parse()
        .map_err(|_| "bad spacing")?;
    let bindings = map["bindings"].as_array().ok_or("bindings missing")?;
    let regions = revision["study"]["regions"]
        .as_array()
        .ok_or("regions missing")?;
    let s = inspect_3mf(&surface, 2, 1e-9)?;
    let v = voxelize_experimental(&s, h)?;
    let mut out = Vec::new();
    for region in regions {
        let body = region["body"].as_str().ok_or("body missing")?;
        let face = region["face"].as_str().ok_or("face missing")?;
        let matches: Vec<_> = bindings
            .iter()
            .filter(|b| b["body"].as_str() == Some(body) && b["face"].as_str() == Some(face))
            .collect();
        if matches.len() != 1
            || matches[0]["exact"].as_bool() != Some(true)
            || matches[0]["object_id"].as_u64() != Some(2)
        {
            return Err("REGION_AMBIGUOUS".into());
        }
        let b = matches[0];
        let tag = b["face_index"].as_u64().ok_or("face missing")?;
        let area = b["area_mm2"].as_f64().ok_or("area missing")? * 1e-6;
        let p = inspect_planar_region(&s, tag, area, 0.01, 1e-6)?;
        let t = map_planar_region_experimental(&s, &p, &v, 1.0)?;
        out.push(json!({"name":region["name"],"role":region["role"],"source_area_m2":t.source_area_m2,"transferred_area_m2":t.transferred_area_m2,"relative_area_difference":t.relative_area_difference,"voxel_faces":t.voxel_faces.len(),"passes_one_percent":t.relative_area_difference<=0.01}));
    }
    println!(
        "{}",
        json!({"spacing_m":v.spacing_m,"cells":v.mesh.cells.len(),"nodes":v.mesh.nodes_m.len(),"volume_error":v.relative_volume_difference,"regions":out,"analysis_ready":false,"self_intersections_checked":false})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
