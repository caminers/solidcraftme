//! Bounded research solver run; captured geometry and material remain unqualified.
use gendesign_analysis::fem::{ElasticCase, solve_block};
use std::{env, fs, time::Instant};
fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 3 {
        return Err("input and output required".into());
    }
    let c: ElasticCase = serde_json::from_slice(&fs::read(&args[1]).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let now = Instant::now();
    let s = solve_block(&c)?;
    let output = serde_json::json!({"qualification":"research_only_unqualified","nodes":c.mesh.nodes_m.len(),"cells":c.mesh.cells.len(),"iterations":s.iterations,"free_relative_residual":s.free_relative_residual,"force_imbalance_n":s.force_imbalance_n,"moment_imbalance_nm":s.moment_imbalance_nm,"strain_energy_j":s.strain_energy_j,"applied_work_j":s.applied_work_j,"constraint_work_j":s.constraint_work_j,"energy_balance_error_j":s.energy_balance_error_j,"displacement_m":s.displacement_m,"reactions_n":s.reactions_n,"elapsed_seconds":now.elapsed().as_secs_f64()});
    fs::write(
        &args[2],
        serde_json::to_vec(&output).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
