//! Synthetic single-element zero-load support-rank comparison, not admission.
use gendesign_analysis::{
    fem::{self, ElasticCase},
    tetra::{self, TetraCase},
};
use serde_json::{Value, json};
use std::{env, fs};
fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 2 {
        return Err("usage: rigid_rank_sweep INPUT_JSON".into());
    }
    let bytes = fs::read(&args[1]).map_err(|e| e.to_string())?;
    if bytes.len() > 2_000_000 {
        return Err("INPUT_LIMIT".into());
    }
    let cases: Vec<Value> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if cases.len() > 1000 {
        return Err("CASE_LIMIT".into());
    }
    let report: Result<Vec<_>, String> = cases.into_iter().map(|v| {
        let outcome = |result: Result<(), String>| match result { Ok(()) => json!("solved"), Err(e) => json!(e) };
        match v["kind"].as_str() {
            Some("hex") => {
                let case: ElasticCase = serde_json::from_value(v["case"].clone()).map_err(|e| e.to_string())?;
                Ok(json!({"scalar":outcome(fem::solve(&case).map(|_|())),"block":outcome(fem::solve_block(&case).map(|_|()))}))
            }
            Some("tetra") => {
                let case: TetraCase = serde_json::from_value(v["case"].clone()).map_err(|e| e.to_string())?;
                Ok(json!({"tetra":outcome(tetra::solve(&case).map(|_|()))}))
            }
            _ => Err("CASE_KIND_INVALID".into()),
        }
    }).collect();
    println!(
        "{}",
        serde_json::to_string(&report?).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
