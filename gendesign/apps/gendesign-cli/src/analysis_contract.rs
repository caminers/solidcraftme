use gendesign_analysis::worker_input::read_file_no_symlink;
use gendesign_contracts::{
    MAX_ARTIFACT, analysis_contract::parse_request, analysis_contract::parse_revision,
};
use std::path::Path;

pub fn validate(request_path: &Path, revision_path: &Path) -> Result<(), String> {
    let request = parse_request(&read_file_no_symlink(
        request_path,
        262_144,
        "ANALYSIS_REQUEST_READ_FAILED",
    )?)?;
    let revision = parse_revision(&read_file_no_symlink(
        revision_path,
        MAX_ARTIFACT as u64,
        "ANALYSIS_REVISION_READ_FAILED",
    )?)?;
    request.bind_revision(&revision)?;
    let result = serde_json::json!({
        "schema_version":1,
        "contract_valid":true,
        "request_sha256":request.content_sha256()?,
        "revision_sha256":request.revision_sha256,
        "solver":request.solver,
        "purpose":request.purpose,
        "analysis_admitted":false,
        "validation_scope":"structure_and_revision_binding_only",
        "qualification":"not_evaluated"
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&result).map_err(|e| e.to_string())?
    );
    Ok(())
}

pub fn check_inputs(paths: [&Path; 4]) -> Result<(), String> {
    let request = parse_request(&read_file_no_symlink(
        paths[0],
        262_144,
        "ANALYSIS_REQUEST_READ_FAILED",
    )?)?;
    let revision = parse_revision(&read_file_no_symlink(
        paths[1],
        MAX_ARTIFACT as u64,
        "ANALYSIS_REVISION_READ_FAILED",
    )?)?;
    let input = read_file_no_symlink(paths[2], request.input.bytes, "ANALYSIS_INPUT_READ_FAILED")?;
    let profile = read_file_no_symlink(
        paths[3],
        request.material_profile.bytes,
        "ANALYSIS_PROFILE_READ_FAILED",
    )?;
    let report =
        gendesign_analysis::request_binding::inspect(&request, &revision, &input, &profile)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
    );
    Ok(())
}
