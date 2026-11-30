//! Stage a verified research study without publishing any project references.
use gendesign_artifacts::{Store, research_multicase};
use std::{env, fs, path::Path};
fn run() -> Result<(), String> {
    let a: Vec<String> = env::args().collect();
    if a.len() != 5 {
        return Err("usage: import_multicase STORE DIR FROZEN_INPUT INPUT_SHA".into());
    }
    let input = fs::read(&a[3]).map_err(|e| e.to_string())?;
    let store = Store::open(Path::new(&a[1]))?;
    let receipt = research_multicase::import(&store, Path::new(&a[2]), &input, &a[4])?;
    println!(
        "{}",
        serde_json::to_string(&receipt).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
