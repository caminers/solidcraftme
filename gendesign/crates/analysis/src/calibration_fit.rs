//! Explicit-window, unverified tensile regression for normalized measurements.
//! This is not a standards-compliant test procedure, material calibration,
//! statistical certification or an automatic material-card generator.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TensileSample {
    /// Measured axial engineering strain, dimensionless. Machine displacement is
    /// not silently substituted for strain.
    pub axial_strain: f64,
    pub force_n: f64,
    /// Signed lateral engineering strain, if actually measured.
    pub transverse_strain: Option<f64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TensileFitInput {
    pub schema_version: u32,
    pub specimen_id: String,
    /// Digest of the preserved source file, which may differ from normalized data.
    pub source_sha256: String,
    /// Human-readable description of how source measurements were normalized.
    pub normalization_description: String,
    /// Original measured cross section, m²; do not use nominal CAD area silently.
    pub cross_section_m2: f64,
    /// Zero-based inclusive start and exclusive end. No window is selected automatically.
    pub sample_start: usize,
    pub sample_end: usize,
    pub samples: Vec<TensileSample>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TensileFitResult {
    pub schema_version: u32,
    pub specimen_id: String,
    pub source_sha256: String,
    pub normalized_input_sha256: String,
    pub sample_start: usize,
    pub sample_end: usize,
    pub sample_count: usize,
    pub axial_strain_min: f64,
    pub axial_strain_max: f64,
    pub young_modulus_pa: f64,
    pub stress_intercept_pa: f64,
    pub stress_r_squared: f64,
    /// Ordinary least-squares residual standard error of the slope, Pa, under
    /// independent, constant-variance residual assumptions. It does not include
    /// instrument, cross-section, sampling or batch uncertainty.
    pub slope_standard_error_pa: f64,
    /// Negative lateral-vs-axial slope when every selected sample has lateral strain.
    pub poisson_ratio: Option<f64>,
    pub qualification: String,
    pub limitations: Vec<String>,
}
fn valid_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn valid_text(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max && !s.chars().any(char::is_control)
}

/// Fit sigma = intercept + E * axial strain on the caller-selected window.
/// Caller is responsible for verifying the normalized series corresponds to
/// the preserved raw file; hashes alone do not authenticate that conversion.
pub fn fit_tensile(input: &TensileFitInput, raw_source: &[u8]) -> Result<TensileFitResult, String> {
    if input.schema_version != 1 {
        return Err("TENSILE_SCHEMA_UNSUPPORTED".into());
    }
    if !valid_text(&input.specimen_id, 128)
        || !valid_text(&input.normalization_description, 1024)
        || !valid_digest(&input.source_sha256)
        || raw_source.is_empty()
        || raw_source.len() > 32 * 1024 * 1024
        || format!("{:x}", Sha256::digest(raw_source)) != input.source_sha256
    {
        return Err("TENSILE_SOURCE_INVALID".into());
    }
    if !input.cross_section_m2.is_finite()
        || input.cross_section_m2 <= 0.
        || input.samples.len() > 1_000_000
        || input.sample_start >= input.sample_end
        || input.sample_end > input.samples.len()
        || input.sample_end - input.sample_start < 3
    {
        return Err("TENSILE_WINDOW_OR_AREA_INVALID".into());
    }
    let sample = &input.samples[input.sample_start..input.sample_end];
    if input.samples.iter().any(|s| {
        !s.axial_strain.is_finite()
            || !s.force_n.is_finite()
            || s.transverse_strain.is_some_and(|x| !x.is_finite())
    }) {
        return Err("TENSILE_SAMPLE_INVALID".into());
    }
    let lateral_count = sample
        .iter()
        .filter(|s| s.transverse_strain.is_some())
        .count();
    if lateral_count != 0 && lateral_count != sample.len() {
        return Err("TENSILE_LATERAL_INCOMPLETE".into());
    }
    let n = sample.len() as f64;
    let mean_x = sample.iter().map(|s| s.axial_strain).sum::<f64>() / n;
    let mean_y = sample
        .iter()
        .map(|s| s.force_n / input.cross_section_m2)
        .sum::<f64>()
        / n;
    let min_x = sample
        .iter()
        .map(|s| s.axial_strain)
        .fold(f64::INFINITY, f64::min);
    let max_x = sample
        .iter()
        .map(|s| s.axial_strain)
        .fold(f64::NEG_INFINITY, f64::max);
    let sxx = sample
        .iter()
        .map(|s| (s.axial_strain - mean_x).powi(2))
        .sum::<f64>();
    if !sxx.is_finite() || sxx <= 1e-30 || !mean_y.is_finite() {
        return Err("TENSILE_STRAIN_RANGE_INVALID".into());
    }
    let sxy = sample
        .iter()
        .map(|s| (s.axial_strain - mean_x) * (s.force_n / input.cross_section_m2 - mean_y))
        .sum::<f64>();
    let slope = sxy / sxx;
    let intercept = mean_y - slope * mean_x;
    if !slope.is_finite() || slope <= 0. || !intercept.is_finite() {
        return Err("TENSILE_SLOPE_INVALID".into());
    }
    let residual = sample
        .iter()
        .map(|s| {
            (s.force_n / input.cross_section_m2 - (intercept + slope * s.axial_strain)).powi(2)
        })
        .sum::<f64>();
    let syy = sample
        .iter()
        .map(|s| (s.force_n / input.cross_section_m2 - mean_y).powi(2))
        .sum::<f64>();
    if !residual.is_finite() || !syy.is_finite() || syy <= 0. {
        return Err("TENSILE_FIT_INVALID".into());
    }
    let error = (residual / (n - 2.) / sxx).sqrt();
    let r2 = 1. - residual / syy;
    let poisson_ratio = if lateral_count == sample.len() {
        let mean = sample
            .iter()
            .map(|s| s.transverse_strain.unwrap_or(0.))
            .sum::<f64>()
            / n;
        let covariance = sample
            .iter()
            .map(|s| (s.axial_strain - mean_x) * (s.transverse_strain.unwrap_or(0.) - mean))
            .sum::<f64>();
        let value = -covariance / sxx;
        if !value.is_finite() {
            return Err("TENSILE_FIT_INVALID".into());
        }
        Some(value)
    } else {
        None
    };
    if !error.is_finite() || !r2.is_finite() {
        return Err("TENSILE_FIT_INVALID".into());
    }
    let normalized = serde_json::to_vec(input).map_err(|e| e.to_string())?;
    Ok(TensileFitResult {
        schema_version: 1,
        specimen_id: input.specimen_id.clone(),
        source_sha256: input.source_sha256.clone(),
        normalized_input_sha256: format!("{:x}", Sha256::digest(&normalized)),
        sample_start: input.sample_start,
        sample_end: input.sample_end,
        sample_count: sample.len(),
        axial_strain_min: min_x,
        axial_strain_max: max_x,
        young_modulus_pa: slope,
        stress_intercept_pa: intercept,
        stress_r_squared: r2,
        slope_standard_error_pa: error,
        poisson_ratio,
        qualification: "unverified_pilot_fit".into(),
        limitations: vec![
            "source-to-normalized conversion and specimen orientation are not authenticated".into(),
            "window and test validity require independent review".into(),
            "OLS standard error assumes independent constant-variance residuals and omits instrument, area, sampling and batch uncertainty".into(),
            "one tensile fit does not establish a 3D orthotropic material or physical validation"
                .into(),
        ],
    })
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn fixture() -> TensileFitInput {
        let samples = [(-100., 0.), (100., 0.0005), (100., 0.001), (-100., 0.0015)]
            .into_iter()
            .map(|(noise, strain)| TensileSample {
                axial_strain: strain,
                force_n: (2e9 * strain + 1000. + noise) * 1e-4,
                transverse_strain: Some(0.00001 - 0.3 * strain),
            })
            .collect();
        TensileFitInput {
            schema_version: 1,
            specimen_id: "synthetic".into(),
            source_sha256: format!("{:x}", Sha256::digest(b"synthetic source")),
            normalization_description: "synthetic fixture".into(),
            cross_section_m2: 1e-4,
            sample_start: 0,
            sample_end: 4,
            samples,
        }
    }

    #[test]
    fn synthetic_regression_matches_analytic_values() {
        let input = fixture();
        let fit = fit_tensile(&input, b"synthetic source").expect("fit");
        assert!((fit.young_modulus_pa - 2e9).abs() < 1e-3);
        assert!((fit.stress_intercept_pa - 1000.).abs() < 1e-6);
        assert!((fit.poisson_ratio.expect("lateral") - 0.3).abs() < 1e-12);
        // SSE = 40000 Pa², Sxx = 0.00000125, degrees of freedom = 2.
        assert!((fit.slope_standard_error_pa - 126491.10640673518).abs() < 1e-5);
        assert!(fit.stress_r_squared < 1. && fit.stress_r_squared > 0.999);
        assert_eq!(fit.qualification, "unverified_pilot_fit");
        assert_eq!(
            fit.normalized_input_sha256,
            format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&input).expect("serialize"))
            )
        );
    }

    #[test]
    fn rejects_bad_sources_and_unusable_data() {
        let input = fixture();
        assert!(fit_tensile(&input, b"different source").is_err());
        let mut bad = input.clone();
        bad.cross_section_m2 = 0.;
        assert!(fit_tensile(&bad, b"synthetic source").is_err());
        let mut bad = input.clone();
        bad.sample_end = 2;
        assert!(fit_tensile(&bad, b"synthetic source").is_err());
        let mut bad = input.clone();
        bad.samples[0].transverse_strain = None;
        assert!(fit_tensile(&bad, b"synthetic source").is_err());
        let mut bad = input.clone();
        for s in &mut bad.samples {
            s.axial_strain = 0.;
        }
        assert!(fit_tensile(&bad, b"synthetic source").is_err());
        let mut bad = input.clone();
        for s in &mut bad.samples {
            s.force_n = -s.force_n;
        }
        assert!(fit_tensile(&bad, b"synthetic source").is_err());
        let mut bad = input.clone();
        bad.samples[3].force_n = f64::NAN;
        bad.sample_end = 3;
        assert!(fit_tensile(&bad, b"synthetic source").is_err());
        let mut no_lateral = input;
        for s in &mut no_lateral.samples {
            s.transverse_strain = None;
        }
        assert_eq!(
            fit_tensile(&no_lateral, b"synthetic source")
                .expect("fit")
                .poisson_ratio,
            None
        );
    }
}
