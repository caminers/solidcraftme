//! Canonical digest helper for native-adapter semantic refusal experiments.
use gendesign_analysis::worker_input::read_file_no_symlink;
use gendesign_contracts::{analysis_contract::parse_unique, canonical, digest};
use serde_json::Value;
use std::{env, path::Path};
fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let path = args.next().ok_or("JSON path required")?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let bytes = read_file_no_symlink(
        Path::new(&path),
        8 * 1024 * 1024,
        "NATIVE_CANONICAL_FILE_LIMIT",
    )?;
    let value: Value = parse_unique(&bytes, 8 * 1024 * 1024)?;
    println!("{}", digest(&canonical(&value)?));
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
