//! Unverified, per-constant provenance claims for one orthotropic material.
//! This records links; it does not authenticate observations or validate fits.
use crate::{calibration::CalibrationDataset, valid_digest, valid_id};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ElasticConstant {
    E1,
    E2,
    E3,
    G12,
    G23,
    G31,
    Nu12,
    Nu23,
    Nu31,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FitReference {
    pub specimen_id: String,
    pub measurement_sha256: String,
    /// Claimed fit artifact digest; verification requires the fit package itself.
    pub fit_sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConstantBasis {
    Measured { fits: Vec<FitReference> },
    Inferred { rationale: String },
    Unknown,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConstantClaim {
    pub constant: ElasticConstant,
    /// Pa for E and G; dimensionless for Poisson ratios.
    pub value: Option<f64>,
    pub basis: ConstantBasis,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MaterialEvidenceDraft {
    pub schema_version: u32,
    pub dataset_id: String,
    pub dataset_sha256: String,
    pub process_sha256: String,
    pub constants: Vec<ConstantClaim>,
}

impl MaterialEvidenceDraft {
    /// Check completeness and links against the exact supplied dataset bytes.
    /// Fit bytes, axes, test quality and material applicability remain unverified.
    pub fn validate(
        &self,
        dataset: &CalibrationDataset,
        dataset_sha256: &str,
    ) -> Result<(), String> {
        dataset.validate()?;
        if self.schema_version != 1
            || !valid_id(&self.dataset_id)
            || self.dataset_id != dataset.dataset_id
            || !valid_digest(&self.dataset_sha256)
            || self.dataset_sha256 != dataset_sha256
            || !valid_digest(&self.process_sha256)
            || self.process_sha256 != dataset.process.digest
        {
            return Err("MATERIAL_EVIDENCE_IDENTITY_INVALID".into());
        }
        if self.constants.len() != 9 {
            return Err("MATERIAL_EVIDENCE_CONSTANT_SET_INVALID".into());
        }
        let mut seen = BTreeSet::new();
        for claim in &self.constants {
            if !seen.insert(claim.constant) {
                return Err("MATERIAL_EVIDENCE_CONSTANT_SET_INVALID".into());
            }
            match &claim.basis {
                ConstantBasis::Unknown => {
                    if claim.value.is_some() {
                        return Err("MATERIAL_EVIDENCE_UNKNOWN_HAS_VALUE".into());
                    }
                }
                ConstantBasis::Inferred { rationale } => {
                    if rationale.trim().is_empty()
                        || rationale.len() > 2048
                        || rationale.chars().any(char::is_control)
                    {
                        return Err("MATERIAL_EVIDENCE_RATIONALE_INVALID".into());
                    }
                    validate_value(claim)?;
                }
                ConstantBasis::Measured { fits } => {
                    validate_value(claim)?;
                    if fits.is_empty() || fits.len() > 128 {
                        return Err("MATERIAL_EVIDENCE_FIT_SET_INVALID".into());
                    }
                    let mut specimens = BTreeSet::new();
                    for fit in fits {
                        if !valid_id(&fit.specimen_id)
                            || !valid_digest(&fit.measurement_sha256)
                            || !valid_digest(&fit.fit_sha256)
                            || !specimens.insert(&fit.specimen_id)
                            || !dataset.specimens.iter().any(|s| {
                                s.specimen_id == fit.specimen_id
                                    && s.measurement.digest == fit.measurement_sha256
                            })
                        {
                            return Err("MATERIAL_EVIDENCE_FIT_LINK_INVALID".into());
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
fn validate_value(claim: &ConstantClaim) -> Result<(), String> {
    let v = claim
        .value
        .filter(|v| v.is_finite())
        .ok_or("MATERIAL_EVIDENCE_VALUE_INVALID")?;
    if matches!(
        claim.constant,
        ElasticConstant::E1
            | ElasticConstant::E2
            | ElasticConstant::E3
            | ElasticConstant::G12
            | ElasticConstant::G23
            | ElasticConstant::G31
    ) && v <= 0.0
    {
        return Err("MATERIAL_EVIDENCE_VALUE_INVALID".into());
    }
    Ok(())
}
