//! Locate the first finite-grid classification problem using the exhaustive audit.
use gendesign_analysis::{geometry::inspect_3mf, voxel::audit_indexed_ray_points};
use gendesign_contracts::digest;
use serde_json::json;
use std::{env, fs};
fn run() -> Result<(), String> {
    let a: Vec<_> = env::args().skip(1).collect();
    if a.len() != 3 {
        return Err("usage: SURFACE OBJECT NEW_OUTPUT".into());
    }
    let raw = fs::read(&a[0]).map_err(|e| e.to_string())?;
    let surface = inspect_3mf(&raw, a[1].parse().map_err(|_| "OBJECT_INVALID")?, 1e-9)?;
    let dims = [30usize, 40, 20];
    let count = dims.iter().product::<usize>();
    let batch = 20_000_000usize
        .checked_div(
            surface
                .triangles
                .len()
                .checked_mul(4)
                .ok_or("TRIANGLE_LIMIT")?,
        )
        .ok_or("TRIANGLE_LIMIT")?
        .min(128);
    if batch == 0 {
        return Err("TRIANGLE_LIMIT".into());
    }
    let mut first = None;
    let mut checked = 0;
    let mut missed = 0u64;
    let mut mismatches = 0u64;
    for start in (0..count).step_by(batch) {
        let points: Vec<[f64; 3]> = (start..(start + batch).min(count))
            .map(|i| {
                let ijk = [
                    i % dims[0],
                    (i / dims[0]) % dims[1],
                    i / (dims[0] * dims[1]),
                ];
                std::array::from_fn(|axis| {
                    surface.bounds_min_m[axis]
                        + (ijk[axis] as f64 + 0.5)
                            * (surface.bounds_max_m[axis] - surface.bounds_min_m[axis])
                            / dims[axis] as f64
                })
            })
            .collect();
        let audit = audit_indexed_ray_points(&surface, &points)?;
        missed += audit["missed_relevant_triangles"]
            .as_u64()
            .ok_or("AUDIT_INVALID")?;
        mismatches += audit["ray_classification_mismatches"]
            .as_u64()
            .ok_or("AUDIT_INVALID")?;
        checked += points.len();
        for (offset, classification) in audit["classifications"]
            .as_array()
            .ok_or("AUDIT_INVALID")?
            .iter()
            .enumerate()
        {
            if classification != "inside" && classification != "outside" {
                let index = start + offset;
                first = Some(
                    json!({"linear_index":index,"ijk":[index % dims[0],(index / dims[0]) % dims[1],index / (dims[0]*dims[1])],"point_m":points[offset],"classification":classification}),
                );
                break;
            }
        }
        if first.is_some() {
            break;
        }
    }
    let report = json!({"dimensions":dims,"surface_sha256":digest(&raw),"points_audited":checked,"first_problem":first,"missed_relevant_triangles":missed,"ray_classification_mismatches":mismatches,"limitations":["finite prefix, shared floating parity predicate and captured triangles","no proof of CAD fidelity or general index conservativeness"]});
    let out = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&a[2])
        .map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(out, &report).map_err(|e| e.to_string())?;
    println!("{report}");
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
