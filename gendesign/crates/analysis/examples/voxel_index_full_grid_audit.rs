//! Exhaustive per-triangle comparison for every center of one captured grid.
use gendesign_analysis::{geometry::inspect_3mf, voxel::audit_indexed_ray_points};
use gendesign_contracts::{canonical, digest};
use serde_json::json;
use std::{env, fs, time::Instant};
fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() != 4 {
        return Err("usage: SURFACE OBJECT SPACING NEW_OUTPUT".into());
    }
    let raw = fs::read(&args[0]).map_err(|e| e.to_string())?;
    let object = args[1].parse().map_err(|_| "OBJECT_INVALID")?;
    let spacing: f64 = args[2].parse().map_err(|_| "SPACING_INVALID")?;
    if !spacing.is_finite() || spacing <= 0. {
        return Err("SPACING_INVALID".into());
    }
    let surface = inspect_3mf(&raw, object, 1e-9)?;
    let minimum: [usize; 3] = std::array::from_fn(|i| {
        ((surface.bounds_max_m[i] - surface.bounds_min_m[i]) / spacing).ceil() as usize
    });
    let dims: [usize; 3] = match env::var("GENDESIGN_TEST_VOXEL_DIMS") {
        Ok(v) => serde_json::from_str(&v).map_err(|e| e.to_string())?,
        Err(_) => minimum,
    };
    if (0..3).any(|i| dims[i] < minimum[i]) {
        return Err("GRID_TOO_COARSE".into());
    }
    if dims.contains(&0) || dims.iter().any(|n| *n > 200) {
        return Err("GRID_INVALID".into());
    }
    let count = dims
        .into_iter()
        .try_fold(1usize, |a, b| a.checked_mul(b))
        .ok_or("GRID_INVALID")?;
    if count > 200_000 {
        return Err("GRID_LIMIT".into());
    }
    let batch = 20_000_000usize
        .checked_div(
            surface
                .triangles
                .len()
                .checked_mul(4)
                .ok_or("TRIANGLE_LIMIT")?,
        )
        .ok_or("TRIANGLE_LIMIT")?
        .min(512);
    if batch == 0 {
        return Err("TRIANGLE_LIMIT".into());
    }
    let mut relevant = 0u64;
    let mut missed = 0u64;
    let mut mismatches = 0u64;
    let mut ambiguous = 0u64;
    let mut candidate = 0u64;
    let mut work = 0u64;
    let mut batches = 0usize;
    let mut inside_count = 0usize;
    let mut problem_count = 0usize;
    let mut first_problem = None;
    let mut problem_points = Vec::new();
    let start = Instant::now();
    for first in (0..count).step_by(batch) {
        let points: Vec<[f64; 3]> = (first..(first + batch).min(count))
            .map(|v| {
                let index = [
                    v % dims[0],
                    (v / dims[0]) % dims[1],
                    v / (dims[0] * dims[1]),
                ];
                std::array::from_fn(|i| {
                    surface.bounds_min_m[i]
                        + (index[i] as f64 + 0.5)
                            * ((surface.bounds_max_m[i] - surface.bounds_min_m[i])
                                / (dims[i] as f64))
                })
            })
            .collect();
        let r = audit_indexed_ray_points(&surface, &points)?;
        for (offset, status) in r["classifications"]
            .as_array()
            .ok_or("RESULT_INVALID")?
            .iter()
            .enumerate()
        {
            match status.as_str().ok_or("RESULT_INVALID")? {
                "inside" => inside_count += 1,
                "outside" => {}
                other => {
                    problem_count += 1;
                    let item = json!({"linear_index":first+offset,"point_m":points[offset],"classification":other});
                    if first_problem.is_none() {
                        first_problem = Some(item.clone());
                    }
                    if problem_points.len() < 64 {
                        problem_points.push(item);
                    }
                }
            }
        }
        relevant += r["relevant_triangles"].as_u64().ok_or("RESULT_INVALID")?;
        missed += r["missed_relevant_triangles"]
            .as_u64()
            .ok_or("RESULT_INVALID")?;
        mismatches += r["ray_classification_mismatches"]
            .as_u64()
            .ok_or("RESULT_INVALID")?;
        ambiguous += r["ambiguous_rays"].as_u64().ok_or("RESULT_INVALID")?;
        candidate += r["candidate_triangle_tests"]
            .as_u64()
            .ok_or("RESULT_INVALID")?;
        work += r["indexed_work"].as_u64().ok_or("RESULT_INVALID")?;
        batches += 1;
    }
    let report = json!({"status":if missed==0 && mismatches==0 {"passed"} else {"failed"},"source_surface_sha256":digest(&raw),"object_id":object,"spacing_m":spacing,"grid_dimensions":dims,"centers":count,"directions":4,"triangle_count":surface.triangles.len(),"batch_limit":batch,"batches":batches,"relevant_triangles":relevant,"missed_relevant_triangles":missed,"ray_classification_mismatches":mismatches,"ambiguous_rays":ambiguous,"inside_centers":inside_count,"problem_centers":problem_count,"first_problem":first_problem,"problem_points":problem_points,"candidate_triangle_tests":candidate,"aggregate_indexed_work":work,"elapsed_seconds":start.elapsed().as_secs_f64(),"analysis_ready":false,"conservative_bound_proven":false,"limitations":["complete for the specified finite grid only","uses existing floating predicate and captured tessellation","batch work includes repeated index construction, and excludes some construction costs","no proof of general conservativeness, CAD fidelity, boundary transfer or physical applicability"]});
    let output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&args[3])
        .map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(output, &report).map_err(|e| e.to_string())?;
    println!(
        "{}",
        String::from_utf8(canonical(&report)?).map_err(|e| e.to_string())?
    );
    if missed != 0 || mismatches != 0 {
        return Err("AUDIT_MISMATCH".into());
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
