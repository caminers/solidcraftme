//! Research-only explicit tolerance node proximity check.
use gendesign_analysis::{fem::ElasticCase, near_nodes};
use std::{env, fs};
fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let path = args.next().ok_or("case required")?;
    let tolerance: f64 = args
        .next()
        .ok_or("tolerance in metres required")?
        .parse()
        .map_err(|_| "tolerance invalid")?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let case: ElasticCase = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    println!(
        "{}",
        serde_json::to_string(&near_nodes::inspect(&case.mesh, tolerance)?)
            .map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
