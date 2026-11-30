//! Synthetic rotated orthotropic comparison on an explicit, unqualified mesh.
use gendesign_analysis::tetra::{TetraCase, solve};
use std::{env, fs};
fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    if args.len() != 3 {
        return Err("input result JSON and output path required".into());
    }
    let v: serde_json::Value =
        serde_json::from_slice(&fs::read(&args[1]).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let mut c: TetraCase = serde_json::from_value(v["case"].clone()).map_err(|e| e.to_string())?;
    let (s, t) = (0.37_f64.sin(), 0.37_f64.cos());
    c.material.young_moduli_pa = [3e9, 2.7e9, 1.8e9];
    c.material.shear_moduli_pa = [1e9, 0.7e9, 0.7e9];
    c.material.poisson_ratios = [0.2, 0.15, 0.1];
    c.material.material_to_part = [[t, -s, 0.], [s, t, 0.], [0., 0., 1.]];
    let result = solve(&c)?;
    let output = serde_json::json!({"schema_version":1,"fixture":"rotated_orthotropic_synthetic_unqualified","material":c.material,"solution":result});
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
