//! Research-only bounded exact Jacobian check of an explicit elastic case.
use gendesign_analysis::{exact_jacobian, fem::ElasticCase};
use std::{env, fs};
fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let path = args.next().ok_or("case path required")?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let case: ElasticCase = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    println!(
        "{}",
        serde_json::to_string(&exact_jacobian::inspect(&case.mesh)?).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
