//! Bounded research diagnostic of exact parsed-coordinate surface intersections.
use gendesign_analysis::{
    geometry::{SurfaceInspection, inspect_3mf},
    surface_intersections::{inspect, inspect_spatial, inspect_spatial_with_budget},
};
use std::{env, fs};
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.len() == 2 && (args[0] == "--batch" || args[0] == "--batch-spatial") {
        let surfaces: Vec<SurfaceInspection> =
            serde_json::from_slice(&fs::read(&args[1]).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        if surfaces.len() > 10_000 {
            return Err("BATCH_LIMIT".into());
        }
        let output: Vec<_> = surfaces
            .iter()
            .map(if args[0] == "--batch-spatial" {
                inspect_spatial
            } else {
                inspect
            })
            .collect::<Result<_, _>>()?;
        println!(
            "{}",
            serde_json::to_string(&output).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    let (spatial, budget, input) = if args.len() == 4 && args[0] == "--spatial-budget" {
        (
            true,
            Some(
                args[1]
                    .parse::<usize>()
                    .map_err(|_| "invalid work budget")?,
            ),
            &args[2..],
        )
    } else if args.len() == 3 && args[0] == "--spatial" {
        (true, None, &args[1..])
    } else if args.len() == 2 {
        (false, None, &args[..])
    } else {
        return Err(
            "expected [--spatial] 3mf path and object id, or --batch[-spatial] JSON".into(),
        );
    };
    let raw = fs::read(&input[0]).map_err(|e| e.to_string())?;
    let id = input[1].parse().map_err(|_| "invalid object id")?;
    let surface = inspect_3mf(&raw, id, 1e-9)?;
    let inspection = serde_json::to_vec(&surface).map_err(|e| e.to_string())?;
    let report = if let Some(limit) = budget {
        inspect_spatial_with_budget(&surface, limit)?
    } else if spatial {
        inspect_spatial(&surface)?
    } else {
        inspect(&surface)?
    };
    let mut value = serde_json::to_value(&report).map_err(|e| e.to_string())?;
    value
        .as_object_mut()
        .ok_or("report is not an object")?
        .insert(
            "inspection_sha256".into(),
            serde_json::Value::String(gendesign_contracts::digest(&inspection)),
        );
    println!(
        "{}",
        serde_json::to_string(&value).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
