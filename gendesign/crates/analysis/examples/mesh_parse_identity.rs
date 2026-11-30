//! Research parser identity: hash exact decoded mesh coordinates and connectivity.
use gendesign_analysis::fem::ElasticCase;
use sha2::{Digest, Sha256};
use std::{env, fs};
fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let path = args.next().ok_or("case path required")?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let raw = fs::read(path).map_err(|e| e.to_string())?;
    let case: ElasticCase = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    hash.update((case.mesh.nodes_m.len() as u64).to_le_bytes());
    hash.update((case.mesh.cells.len() as u64).to_le_bytes());
    for p in &case.mesh.nodes_m {
        for v in p {
            if !v.is_finite() {
                return Err("NONFINITE_NODE".into());
            }
            hash.update(v.to_bits().to_le_bytes());
        }
    }
    for cell in &case.mesh.cells {
        for n in cell {
            hash.update((*n as u64).to_le_bytes());
        }
    }
    println!(
        "{}",
        serde_json::json!({"nodes":case.mesh.nodes_m.len(),"cells":case.mesh.cells.len(),"decoded_mesh_sha256":format!("{:x}",hash.finalize()),"encoding":"counts-u64-le, coordinates-f64-bits-le, connectivity-u64-le"})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
