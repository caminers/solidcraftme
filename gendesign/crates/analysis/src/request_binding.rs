//! Exact input/profile binding before scheduling; this is not an admission token.
use crate::{
    fem::{BlockLimits, validate_block_study_with},
    multicase::HexStudy,
    profile::AnalysisProfile,
};
use gendesign_contracts::{
    Revision,
    analysis_contract::{AnalysisRequest, parse_artifact},
    canonical, digest,
};
use serde::Serialize;

pub struct NativeEvidence {
    pub geometry_bytes: Vec<u8>,
    pub boundary_bytes: Vec<u8>,
}
pub fn needs_native_evidence(request: &AnalysisRequest) -> bool {
    request.geometry_evidence.is_some() || request.boundary_evidence.is_some()
}
/// Block-solver caps for a request. Raised caps follow only a declared native mesh
/// method; the contract requires the native evidence pair with such a declaration, and
/// every consumer that solves or imports also recomputes that mesh from the source.
pub fn block_limits(request: &AnalysisRequest) -> BlockLimits {
    request
        .native_refinement
        .as_ref()
        .map_or(BlockLimits::DEFAULT, |r| {
            BlockLimits::for_native_method(&r.method)
        })
}
/// Optional native path. Existing explicit numerical inputs remain unqualified.
/// The caller must also perform the profile/numerical checks in `inspect`.
pub fn native_evidence(
    request: &AnalysisRequest,
    revision: &Revision,
    input: &[u8],
    source: &[u8],
    face_map: &[u8],
) -> Result<Option<NativeEvidence>, String> {
    if !needs_native_evidence(request) {
        return Ok(None);
    }
    if request.geometry_evidence.is_none() || request.boundary_evidence.is_none() {
        return Err("ANALYSIS_NATIVE_EVIDENCE_PAIR_REQUIRED".into());
    }
    #[cfg(feature = "exact-jacobian")]
    {
        crate::native_preparation::bind(request, revision, input, source, face_map).map(Some)
    }
    #[cfg(not(feature = "exact-jacobian"))]
    {
        let _ = (revision, input, source, face_map);
        Err("ANALYSIS_NATIVE_GEOMETRY_FEATURE_UNAVAILABLE".into())
    }
}

#[derive(Debug, Serialize)]
pub struct InputBindingReport {
    pub schema_version: u32,
    pub request_sha256: String,
    pub revision_sha256: String,
    pub input_sha256: String,
    pub material_profile_sha256: String,
    pub mesh_sha256: String,
    pub case_names: Vec<String>,
    pub nodes: usize,
    pub cells: usize,
    pub calibration_applicability: String,
    pub material_limitations: Vec<String>,
    pub inferred_constants: Vec<String>,
    pub analysis_admitted: bool,
    pub qualification: &'static str,
    pub validation_scope: &'static str,
    pub unverified_requirements: Vec<&'static str>,
}

/// Bind exact inputs and run bounded numerical prechecks, without solving,
/// certifying geometry/transfer or trusting caller-provided qualification refs.
pub fn inspect(
    request: &AnalysisRequest,
    revision: &Revision,
    input_bytes: &[u8],
    profile_bytes: &[u8],
) -> Result<InputBindingReport, String> {
    request.bind_revision(revision)?;
    let study: HexStudy = parse_artifact(&request.input, input_bytes, "analysis_input")?;
    let profile: AnalysisProfile = parse_artifact(
        &request.material_profile,
        profile_bytes,
        "analysis_material_profile",
    )?;
    study.validate_identity()?;
    if digest(&serde_json::to_vec(&study.mesh).map_err(|e| e.to_string())?) != request.mesh_sha256 {
        return Err("ANALYSIS_INPUT_MESH_MISMATCH".into());
    }
    if study
        .cases
        .iter()
        .map(|c| &c.name)
        .ne(request.cases.iter().map(|c| &c.name))
    {
        return Err("ANALYSIS_INPUT_CASE_ORDER_MISMATCH".into());
    }
    let captured_card = revision
        .study
        .material_card
        .as_ref()
        .ok_or("ANALYSIS_CAPTURED_MATERIAL_MISSING")?;
    if canonical(&profile.material_card)? != canonical(captured_card)?
        || profile.process_sha256 != request.process_sha256
        || profile.material_to_part != request.material_to_part
    {
        return Err("ANALYSIS_PROFILE_BINDING_MISMATCH".into());
    }
    let assessment = profile.assess(
        &canonical(&revision.study.process_profile)?,
        None,
        request.conditions.temperature_k,
        request.conditions.load_duration_s,
    )?;
    if canonical(&study.material)? != canonical(&assessment.material)? {
        return Err("ANALYSIS_INPUT_MATERIAL_MISMATCH".into());
    }
    if assessment.calibration_applicability == "outside_envelope" {
        return Err("ANALYSIS_PROFILE_OUTSIDE_RECORDED_ENVELOPE".into());
    }
    validate_block_study_with(&study, block_limits(request))?;
    Ok(InputBindingReport {
        schema_version: 1,
        request_sha256: request.content_sha256()?,
        revision_sha256: request.revision_sha256.clone(),
        input_sha256: request.input.digest.clone(),
        material_profile_sha256: request.material_profile.digest.clone(),
        mesh_sha256: request.mesh_sha256.clone(),
        case_names: study.cases.iter().map(|c| c.name.clone()).collect(),
        nodes: study.mesh.nodes_m.len(),
        cells: study.mesh.cells.len(),
        calibration_applicability: assessment.calibration_applicability,
        material_limitations: assessment.reasons,
        inferred_constants: assessment.inferred_constants,
        analysis_admitted: false,
        qualification: "not_evaluated",
        validation_scope: "artifact_revision_material_binding_and_numerical_input_screen",
        unverified_requirements: vec![
            "global_mesh_and_native_geometry_qualification",
            "captured_boundary_to_numerical_load_and_support_transfer",
            "physical_material_calibration_and_full_condition_applicability",
            "execution_and_result_evidence",
        ],
    })
}

#[cfg(test)]
#[path = "request_binding_tests.rs"]
mod tests;
