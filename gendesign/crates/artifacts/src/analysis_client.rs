//! Bounded request-file intake for native clients; no engineering admission.
use gendesign_contracts::{
    MAX_ANALYSIS_ARTIFACT, Request, Revision,
    analysis_contract::{AnalysisPurpose, parse_request},
};
use std::path::Path;
/// Read/check beside the window thread, then submit the exact original payloads.
pub fn registration(
    request: &Path,
    input: &Path,
    profile: &Path,
    revision: &Revision,
) -> Result<Request, String> {
    let read = |p: &Path, limit| {
        gendesign_analysis::worker_input::read_file_no_symlink(
            p,
            limit,
            "ANALYSIS_CLIENT_INPUT_INVALID",
        )
    };
    let request = parse_request(&read(request, 262144)?)?;
    if request.purpose != AnalysisPurpose::NumericalVerification {
        return Err("ANALYSIS_ENGINEERING_ADMISSION_UNAVAILABLE".into());
    }
    request.bind_revision(revision)?;
    let input = read(input, MAX_ANALYSIS_ARTIFACT as u64)?;
    let material_profile = read(profile, MAX_ANALYSIS_ARTIFACT as u64)?;
    gendesign_analysis::request_binding::inspect(&request, revision, &input, &material_profile)?;
    Ok(Request::AnalysisRegister {
        project_id: request.project_id.clone(),
        request: Box::new(request),
        input,
        material_profile,
    })
}
