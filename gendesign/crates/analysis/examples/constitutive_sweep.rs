//! Synthetic constitutive diagnostic; input is an array of explicit material tensors.
use gendesign_analysis::OrthotropicElastic;
use serde_json::json;
use std::{env, fs};

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 2 {
        return Err("usage: constitutive_sweep INPUT_JSON".into());
    }
    let bytes = fs::read(&args[1]).map_err(|e| e.to_string())?;
    if bytes.len() > 2_000_000 {
        return Err("INPUT_LIMIT".into());
    }
    let cases: Vec<OrthotropicElastic> =
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if cases.len() > 500 {
        return Err("CASE_LIMIT".into());
    }
    let reports: Vec<_> = cases
        .iter()
        .map(|material| match material.part_stiffness() {
            Ok(matrix) => json!({"stiffness":matrix}),
            Err(error) => json!({"error":error}),
        })
        .collect();
    println!(
        "{}",
        serde_json::to_string(&reports).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
