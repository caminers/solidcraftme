use std::{fs, io::Read, path::Path};
fn bounded_read(path: &Path, limit: usize, error: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > limit {
        return Err(error.into());
    }
    Ok(bytes)
}

/// Fit caller-normalized data against a digest-checked source; never admits a profile.
pub fn fit_tensile(
    normalized_path: &Path,
    raw_path: &Path,
) -> Result<gendesign_analysis::calibration_fit::TensileFitResult, String> {
    let normalized = bounded_read(normalized_path, 128 * 1024 * 1024, "TENSILE_FILE_LIMIT")?;
    let input: gendesign_analysis::calibration_fit::TensileFitInput =
        serde_json::from_slice(&normalized).map_err(|e| format!("TENSILE_INPUT_INVALID: {e}"))?;
    let raw = bounded_read(raw_path, 32 * 1024 * 1024, "TENSILE_FILE_LIMIT")?;
    gendesign_analysis::calibration_fit::fit_tensile(&input, &raw)
}
pub fn fit_shear(
    normalized_path: &Path,
    raw_path: &Path,
) -> Result<gendesign_analysis::shear_fit::ShearFitResult, String> {
    let normalized = bounded_read(normalized_path, 128 * 1024 * 1024, "SHEAR_FILE_LIMIT")?;
    let input: gendesign_analysis::shear_fit::ShearFitInput =
        serde_json::from_slice(&normalized).map_err(|e| format!("SHEAR_INPUT_INVALID: {e}"))?;
    let raw = bounded_read(raw_path, 32 * 1024 * 1024, "SHEAR_FILE_LIMIT")?;
    gendesign_analysis::shear_fit::fit_shear(&input, &raw)
}
