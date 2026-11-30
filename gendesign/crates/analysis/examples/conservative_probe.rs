//! Run the research conservative Hex8 traction integrator on explicit faces.
use gendesign_analysis::{
    fem::HexMesh,
    surface::{ConservativeTraction, SurfaceLoad, integrate_conservative},
};
use serde::Deserialize;
use std::{env, fs};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    mesh: HexMesh,
    load: SurfaceLoad,
    model: ConservativeTraction,
}
fn run() -> Result<(), String> {
    let mut a = env::args().skip(1);
    let input = a.next().ok_or("input required")?;
    let output = a.next().ok_or("output required")?;
    let i: Input = serde_json::from_slice(&fs::read(input).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let result = integrate_conservative(&i.mesh, &i.load, &i.model)?;
    fs::write(
        output,
        serde_json::to_vec(&result).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
