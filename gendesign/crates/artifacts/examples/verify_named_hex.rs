//! Inspect one named experimental Hex8 worker result against caller-supplied identities.
use gendesign_artifacts::research_field_import::{NamedHexIdentity, verify_named_hex};
use std::{env, path::Path};
fn run() -> Result<(), String> {
    let a: Vec<String> = env::args().collect();
    if a.len() != 7 {
        return Err(
            "usage: verify_named_hex DIR REVISION INPUT_SHA SURFACE_SHA PROCESS_SHA CASE_ID".into(),
        );
    }
    let expected = NamedHexIdentity {
        revision: &a[2],
        input_sha: &a[3],
        surface_sha: &a[4],
        process_sha: &a[5],
        case_id: &a[6],
    };
    let receipt = verify_named_hex(Path::new(&a[1]), &expected)?;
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
