//! Inspect recorded measurement provenance without authenticating the source.
use gendesign_contracts::{calibration::CalibrationSpecimen, canonical, digest};
use std::{env, fs};
fn run() -> Result<(), String> {
    let mut a = env::args().skip(1);
    let record: CalibrationSpecimen = serde_json::from_slice(
        &fs::read(a.next().ok_or("record path missing")?).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let raw = fs::read(a.next().ok_or("measurement path missing")?).map_err(|e| e.to_string())?;
    let process: serde_json::Value = serde_json::from_slice(
        &fs::read(a.next().ok_or("process path missing")?).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    record.check_measurement(&raw)?;
    if digest(&canonical(&process)?) != record.process_sha256 {
        return Err("PROCESS_DIGEST_MISMATCH".into());
    }
    println!(
        "{}",
        serde_json::json!({"specimen_id":record.specimen_id,"measurement_sha256":record.measurement.digest,"process_sha256":record.process_sha256,"origin":record.origin,"missing_evidence":record.missing_evidence()?,"calibration_accepted":false})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
