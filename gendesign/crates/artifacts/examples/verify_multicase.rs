//! Verify a staged research study using caller-provided immutable input identity.
use gendesign_artifacts::research_multicase;
use std::{env, fs, path::Path};
fn run() -> Result<(), String> {
    let a: Vec<String> = env::args().collect();
    if a.len() != 4 {
        return Err("usage: verify_multicase DIR FROZEN_INPUT INPUT_SHA".into());
    }
    let input = fs::read(&a[2]).map_err(|e| e.to_string())?;
    let result = research_multicase::verify(Path::new(&a[1]), &input, &a[3])?;
    println!(
        "{}",
        serde_json::to_string(&result).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
