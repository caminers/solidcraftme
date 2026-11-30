//! Compare repeated per-case and shared-mesh validation on one supplied study.
use gendesign_analysis::{
    fem::{ElasticCase, validate_block_case, validate_block_study},
    multicase::HexStudy,
};
use std::{env, fs, time::Instant};
fn run() -> Result<(), String> {
    let path = env::args_os().nth(1).ok_or("STUDY_PATH_REQUIRED")?;
    let study: HexStudy = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    study.validate_identity()?;
    let start = Instant::now();
    for case in &study.cases {
        validate_block_case(&ElasticCase {
            mesh: study.mesh.clone(),
            material: study.material.clone(),
            constraints: case.constraints.clone(),
            forces: case.forces.clone(),
        })?;
    }
    let repeated = start.elapsed().as_secs_f64();
    let start = Instant::now();
    validate_block_study(&study)?;
    let shared = start.elapsed().as_secs_f64();
    println!(
        "{}",
        serde_json::json!({"repeated_seconds":repeated,"shared_seconds":shared,"nodes":study.mesh.nodes_m.len(),"cells":study.mesh.cells.len(),"cases":study.cases.len(),"qualification":"research_only_unqualified"})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
