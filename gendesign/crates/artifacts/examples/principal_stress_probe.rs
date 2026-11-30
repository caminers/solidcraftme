//! Synthetic stress-invariant comparison probe; not a failure criterion.
use gendesign_artifacts::research_inspection::principal_stresses;
use std::{env, fs};
fn run() -> Result<(), String> {
    let path = env::args().nth(1).ok_or("input missing")?;
    let cases: Vec<[f64; 6]> = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if cases.len() > 1000 {
        return Err("CASE_LIMIT".into());
    }
    let values: Result<Vec<_>, _> = cases.into_iter().map(principal_stresses).collect();
    println!(
        "{}",
        serde_json::to_string(&values?).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
