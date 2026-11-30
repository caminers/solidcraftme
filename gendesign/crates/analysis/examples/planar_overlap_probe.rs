//! Run experimental explicit planar-overlap transfer from a JSON request.
use gendesign_analysis::{
    fem::HexMesh,
    planar_overlap::{PlanarOverlapInput, integrate_planar_overlap},
};
use serde::Deserialize;
use std::{env, fs};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    mesh: HexMesh,
    load: PlanarOverlapInput,
}
fn run() -> Result<(), String> {
    let path = env::args().nth(1).ok_or("input file required")?;
    let input: Input = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let result = integrate_planar_overlap(&input.mesh, &input.load)?;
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
