//! Inspect tagged source bytes and perform unqualified planar transfer.
use gendesign_analysis::{
    fem::HexMesh,
    planar_overlap::{CapturedPlanarRequest, integrate_captured_planar_overlap},
};
use serde::Deserialize;
use std::{env, fs};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    mesh: HexMesh,
    request: CapturedPlanarRequest,
}
fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let input = args.next().ok_or("input path required")?;
    let surface = args.next().ok_or("surface path required")?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let request: Input = serde_json::from_slice(&fs::read(input).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let source = fs::read(surface).map_err(|e| e.to_string())?;
    let result = integrate_captured_planar_overlap(&request.mesh, &source, &request.request)?;
    println!(
        "{}",
        serde_json::to_string(&result).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
