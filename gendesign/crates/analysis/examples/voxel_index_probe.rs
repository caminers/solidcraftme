//! Compare indexed and exhaustive classification and exercise a finer grid.
use gendesign_analysis::{
    geometry::inspect_3mf,
    voxel::{audit_indexed_ray_points, voxelize_experimental, voxelize_experimental_indexed},
};
use gendesign_contracts::{canonical, digest};
use serde_json::json;
use std::{env, fs, path::PathBuf};
fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() != 3 {
        return Err("usage: voxel_index_probe SURFACE_3MF OBJECT_ID NEW_OUTPUT_JSON".into());
    }
    let bytes = fs::read(&args[0]).map_err(|e| e.to_string())?;
    let object = args[1].parse().map_err(|_| "OBJECT_INVALID")?;
    let s = inspect_3mf(&bytes, object, 1e-9)?;
    let coarse = voxelize_experimental(&s, 0.01)?;
    let (coarse_indexed, coarse_stats) = voxelize_experimental_indexed(&s, 0.01)?;
    if canonical(&coarse)? != canonical(&coarse_indexed)? {
        return Err("INDEXED_COARSE_MISMATCH".into());
    }
    let mut points = Vec::new();
    for (spacing, samples) in [(0.01, 0usize), (0.002, 32usize)] {
        let dims: [usize; 3] = std::array::from_fn(|i| {
            ((s.bounds_max_m[i] - s.bounds_min_m[i]) / spacing).ceil() as usize
        });
        let count = dims[0] * dims[1] * dims[2];
        let numbers: Vec<usize> = if samples == 0 {
            (0..count).collect()
        } else {
            (0..samples)
                .map(|i| i * (count - 1) / (samples - 1))
                .collect()
        };
        for v in numbers {
            let index = [
                v % dims[0],
                (v / dims[0]) % dims[1],
                v / (dims[0] * dims[1]),
            ];
            points.push(std::array::from_fn(|i| {
                s.bounds_min_m[i]
                    + (index[i] as f64 + 0.5)
                        * ((s.bounds_max_m[i] - s.bounds_min_m[i]) / (dims[i] as f64))
            }));
        }
    }
    let audit = audit_indexed_ray_points(&s, &points)?;
    if audit["missed_relevant_triangles"] != 0
        || audit["ray_classification_mismatches"] != 0
        || audit["analysis_ready"] != false
    {
        return Err("INDEXED_AUDIT_FAILED".into());
    }
    let fine = match voxelize_experimental_indexed(&s, 0.002) {
        Ok((fine, stats)) => {
            json!({"status":"completed","grid_dimensions":fine.grid_dimensions,"nodes":fine.mesh.nodes_m.len(),"cells":fine.mesh.cells.len(),"relative_volume_difference":fine.relative_volume_difference,"mesh_sha256":digest(&canonical(&fine.mesh)?),"analysis_ready":fine.analysis_ready,"self_intersections_checked":fine.self_intersections_checked,"diagnostics":stats})
        }
        Err(error) => json!({"status":"refused","error":error,"analysis_ready":false}),
    };
    let report = json!({"source_surface_sha256":digest(&bytes),"coarse_mesh_sha256":digest(&canonical(&coarse.mesh)?),"coarse_indexed_exact_match":true,"coarse_diagnostics":coarse_stats,"audited_points":audit,"fine":fine,"limitations":["heuristic projected bounds are not proved conservative","sample audit shares original floating ray predicates and surface","fine classification not fully compared to exhaustive","no CAD, boundary or physical qualification"]});
    let dest = PathBuf::from(&args[2]);
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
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
        std::process::exit(1);
    }
}
