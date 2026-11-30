//! Explicit research-only sufficient cell-injectivity diagnostic; not admission.
use gendesign_analysis::{exact_cell_injectivity, exact_cell_p_matrix, fem::HexMesh, worker_input};
use std::{env, path::Path};
fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let path = args.next().ok_or("mesh path required")?;
    let mode = args.next();
    if args.next().is_some() || mode.as_deref().is_some_and(|v| v != "--p-matrix") {
        return Err("unexpected argument".into());
    }
    let raw = worker_input::read_file(
        Path::new(&path),
        gendesign_contracts::MAX_ARTIFACT as u64,
        "CELL_INJECTIVITY_INPUT_LIMIT",
    )?;
    let mesh: HexMesh = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let output = if mode.is_some() {
        serde_json::to_string(&exact_cell_p_matrix::inspect(&mesh)?)
    } else {
        serde_json::to_string(&exact_cell_injectivity::inspect(&mesh)?)
    }
    .map_err(|e| e.to_string())?;
    println!("{output}");
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
