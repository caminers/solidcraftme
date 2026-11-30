//! Explicit-window pilot regression of caller-normalized measured shear data.
//! This does not validate the test method, stress conversion, axes or material applicability.
use crate::calibration_fit::{TensileFitInput, TensileSample, fit_tensile};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShearMode {
    G12,
    G23,
    G31,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShearSample {
    /// Measured engineering shear strain, dimensionless; not an inferred machine displacement.
    pub engineering_shear_strain: f64,
    /// Shear stress in Pa, normalized by the caller using the actual test method.
    pub shear_stress_pa: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShearFitInput {
    pub schema_version: u32,
    pub specimen_id: String,
    pub source_sha256: String,
    pub normalization_description: String,
    /// Declared material shear mode; independently verify the specimen's axes.
    pub mode: ShearMode,
    pub sample_start: usize,
    pub sample_end: usize,
    pub samples: Vec<ShearSample>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShearFitResult {
    pub schema_version: u32,
    pub specimen_id: String,
    pub mode: ShearMode,
    pub source_sha256: String,
    pub normalized_input_sha256: String,
    pub sample_start: usize,
    pub sample_end: usize,
    pub sample_count: usize,
    pub engineering_shear_strain_min: f64,
    pub engineering_shear_strain_max: f64,
    pub shear_modulus_pa: f64,
    pub shear_stress_intercept_pa: f64,
    pub stress_r_squared: f64,
    pub slope_standard_error_pa: f64,
    pub qualification: String,
    pub limitations: Vec<String>,
}
/// Apply the same ordinary least-squares kernel to stress and engineering shear
/// strain. The unit-area adapter is internal; it does not infer stress from force.
pub fn fit_shear(input: &ShearFitInput, raw: &[u8]) -> Result<ShearFitResult, String> {
    if input.samples.len() > 1_000_000 {
        return Err("SHEAR_SAMPLE_LIMIT".into());
    }
    let regression = TensileFitInput {
        schema_version: input.schema_version,
        specimen_id: input.specimen_id.clone(),
        source_sha256: input.source_sha256.clone(),
        normalization_description: input.normalization_description.clone(),
        cross_section_m2: 1.,
        sample_start: input.sample_start,
        sample_end: input.sample_end,
        samples: input
            .samples
            .iter()
            .map(|s| TensileSample {
                axial_strain: s.engineering_shear_strain,
                force_n: s.shear_stress_pa,
                transverse_strain: None,
            })
            .collect(),
    };
    let fit = fit_tensile(&regression, raw).map_err(|e| format!("SHEAR_FIT_INVALID: {e}"))?;
    let normalized = serde_json::to_vec(input).map_err(|e| e.to_string())?;
    Ok(ShearFitResult {
        schema_version: 1, specimen_id: input.specimen_id.clone(), mode: input.mode.clone(), source_sha256: input.source_sha256.clone(), normalized_input_sha256: format!("{:x}", Sha256::digest(normalized)),
        sample_start: fit.sample_start, sample_end: fit.sample_end, sample_count: fit.sample_count,
        engineering_shear_strain_min: fit.axial_strain_min, engineering_shear_strain_max: fit.axial_strain_max,
        shear_modulus_pa: fit.young_modulus_pa, shear_stress_intercept_pa: fit.stress_intercept_pa,
        stress_r_squared: fit.stress_r_squared, slope_standard_error_pa: fit.slope_standard_error_pa,
        qualification: "unverified_pilot_fit".into(), limitations: vec![
            "engineering shear strain, shear stress conversion and specimen axes require independent review".into(),
            "selected window, test method and source-to-normalized conversion are not authenticated".into(),
            "OLS standard error assumes independent constant-variance residuals and omits instrument, geometry, sampling and batch uncertainty".into(),
            "one shear fit does not establish a 3D orthotropic material or physical validation".into(),
        ],
    })
}
