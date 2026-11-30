//! Material/process admission for the experimental linear-elastic backend.
//! Raw data and review are evidence inputs; this module does not authenticate reviewers.
use crate::{Matrix3, OrthotropicElastic};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisProfile {
    pub schema_version: u32,
    /// Exact SolidCraft physical-card object, retained with all source metadata.
    pub material_card: Value,
    pub material_to_part: Matrix3,
    /// SHA-256 of the exact frozen effective process-profile bytes.
    pub process_sha256: String,
    pub calibration: Option<CalibrationProvenance>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalibrationProvenance {
    pub process_sha256: String,
    pub raw_sha256: String,
    pub temperature_min_k: f64,
    pub temperature_max_k: f64,
    pub max_load_duration_s: f64,
    /// Constants not independently measured must remain visible.
    pub inferred_constants: Vec<String>,
    pub review_id: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileAssessment {
    pub material: OrthotropicElastic,
    pub calibration_applicability: String,
    pub reasons: Vec<String>,
    pub inferred_constants: Vec<String>,
}
fn digest_ok(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn triple(model: &Value, key: &str) -> Result<[f64; 3], String> {
    let values = model
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("MATERIAL_FIELD_MISSING: {key}"))?;
    if values.len() != 3 {
        return Err(format!("MATERIAL_FIELD_INVALID: {key}"));
    }
    let mut result = [0.0; 3];
    for (out, item) in result.iter_mut().zip(values) {
        *out = item
            .as_f64()
            .filter(|n| n.is_finite())
            .ok_or_else(|| format!("MATERIAL_FIELD_INVALID: {key}"))?;
    }
    Ok(result)
}
impl AnalysisProfile {
    /// Validate input and compare calibration evidence. No material values are
    /// inferred from a brand name. `raw` must be the original recorded bytes,
    /// supplied by the caller after authorization and artifact-integrity checks.
    pub fn assess(
        &self,
        process_bytes: &[u8],
        raw: Option<&[u8]>,
        temperature_k: f64,
        duration_s: f64,
    ) -> Result<ProfileAssessment, String> {
        if self.schema_version != 1 {
            return Err("PROFILE_SCHEMA_UNSUPPORTED".into());
        }
        if process_bytes.len() > 65_536
            || raw.is_some_and(|bytes| bytes.len() > 32 * 1024 * 1024)
            || serde_json::to_vec(&self.material_card)
                .map_err(|_| "MATERIAL_CARD_INVALID")?
                .len()
                > 262_144
        {
            return Err("PROFILE_INPUT_LIMIT".into());
        }
        if !temperature_k.is_finite()
            || temperature_k <= 0.0
            || !duration_s.is_finite()
            || duration_s < 0.0
        {
            return Err("SERVICE_CONDITIONS_INVALID".into());
        }
        if !digest_ok(&self.process_sha256)
            || format!("{:x}", Sha256::digest(process_bytes)) != self.process_sha256
        {
            return Err("PROCESS_DIGEST_MISMATCH".into());
        }
        if self
            .material_card
            .get("schema_version")
            .and_then(Value::as_u64)
            != Some(1)
        {
            return Err("MATERIAL_SCHEMA_UNSUPPORTED".into());
        }
        let properties = self
            .material_card
            .get("properties")
            .and_then(Value::as_array)
            .ok_or("MATERIAL_PROPERTIES_MISSING")?;
        if properties.len() > 32 {
            return Err("MATERIAL_PROPERTY_LIMIT".into());
        }
        let elastic: Vec<&Value> = properties
            .iter()
            .filter(|p| p.pointer("/data/kind").and_then(Value::as_str) == Some("elasticity"))
            .collect();
        if elastic.len() != 1 {
            return Err("MATERIAL_ELASTICITY_AMBIGUOUS_OR_MISSING".into());
        }
        let property = elastic[0];
        let source = property
            .get("source_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or("MATERIAL_SOURCE_MISSING")?;
        let sources = self
            .material_card
            .get("sources")
            .and_then(Value::as_array)
            .ok_or("MATERIAL_SOURCES_MISSING")?;
        if sources.len() > 32 {
            return Err("MATERIAL_SOURCE_LIMIT".into());
        }
        if sources
            .iter()
            .filter(|s| s.get("id").and_then(Value::as_str) == Some(source))
            .count()
            != 1
        {
            return Err("MATERIAL_SOURCE_AMBIGUOUS_OR_MISSING".into());
        }
        let model = property
            .pointer("/data/model")
            .ok_or("MATERIAL_MODEL_MISSING")?;
        let (young, shear, poisson) = match model.get("symmetry").and_then(Value::as_str) {
            Some("orthotropic") => {
                if model.get("axes").and_then(Value::as_str) != Some("material123") {
                    return Err("MATERIAL_AXES_UNSUPPORTED".into());
                }
                (
                    triple(model, "young_moduli_pa")?,
                    triple(model, "shear_moduli_pa")?,
                    triple(model, "poisson_ratios")?,
                )
            }
            Some("isotropic") => {
                let e = model
                    .get("young_modulus_pa")
                    .and_then(Value::as_f64)
                    .ok_or("MATERIAL_YOUNG_MISSING")?;
                let nu = model
                    .get("poisson_ratio")
                    .and_then(Value::as_f64)
                    .ok_or("MATERIAL_POISSON_MISSING")?;
                if !e.is_finite() || e <= 0.0 || !nu.is_finite() || nu <= -1.0 || nu >= 0.5 {
                    return Err("MATERIAL_ISOTROPIC_INVALID".into());
                }
                ([e; 3], [e / (2.0 * (1.0 + nu)); 3], [nu; 3])
            }
            _ => return Err("MATERIAL_SYMMETRY_UNSUPPORTED".into()),
        };
        let material = OrthotropicElastic {
            young_moduli_pa: young,
            shear_moduli_pa: shear,
            poisson_ratios: poisson,
            material_to_part: self.material_to_part,
        };
        material.part_stiffness()?;
        let mut reasons = Vec::new();
        let mut inferred = Vec::new();
        let mut applicability = "provisional";
        if model.get("symmetry").and_then(Value::as_str) == Some("isotropic") {
            reasons.push("isotropic_symmetry_assumed".into());
            reasons.push("shear_modulus_derived_from_young_and_poisson".into());
        }
        let conditions = property.get("conditions");
        if conditions
            .and_then(|v| v.get("temperature_k"))
            .and_then(Value::as_f64)
            .is_none_or(|v| !v.is_finite() || v <= 0.0)
        {
            reasons.push("material_test_temperature_unknown".into());
        }
        if conditions
            .and_then(|v| v.get("state"))
            .and_then(Value::as_str)
            .is_none_or(|v| v.trim().is_empty())
        {
            reasons.push("material_test_state_unknown".into());
        }
        if self.material_card.get("family").and_then(Value::as_str) == Some("polymer") {
            // The current contract does not yet carry a service strain-rate
            // envelope, so even a recorded rate cannot be compared safely.
            reasons.push("strain_rate_applicability_not_checked".into());
        }
        if self
            .material_card
            .get("family")
            .and_then(Value::as_str)
            .is_none_or(|v| v.trim().is_empty())
        {
            reasons.push("material_family_unknown".into());
        }
        if let Some(c) = &self.calibration {
            if !digest_ok(&c.process_sha256)
                || !digest_ok(&c.raw_sha256)
                || !c.temperature_min_k.is_finite()
                || !c.temperature_max_k.is_finite()
                || c.temperature_min_k <= 0.0
                || c.temperature_max_k < c.temperature_min_k
                || !c.max_load_duration_s.is_finite()
                || c.max_load_duration_s <= 0.0
                || c.inferred_constants.len() > 9
                || c.inferred_constants.iter().any(|s| {
                    s.trim().is_empty()
                        || s.trim() != s
                        || s.len() > 32
                        || s.chars().any(char::is_control)
                })
            {
                return Err("CALIBRATION_RECORD_INVALID".into());
            }
            let unique: std::collections::BTreeSet<_> = c.inferred_constants.iter().collect();
            if unique.len() != c.inferred_constants.len() {
                return Err("CALIBRATION_RECORD_INVALID".into());
            }
            inferred = c.inferred_constants.clone();
            if c.process_sha256 != self.process_sha256 {
                reasons.push("process_mismatch".into());
            }
            if temperature_k < c.temperature_min_k
                || temperature_k > c.temperature_max_k
                || duration_s > c.max_load_duration_s
            {
                reasons.push("conditions_outside_recorded_envelope".into());
            }
            match raw {
                Some([]) => return Err("CALIBRATION_RAW_EMPTY".into()),
                Some(bytes) if format!("{:x}", Sha256::digest(bytes)) == c.raw_sha256 => {
                    // A hash establishes byte identity, not measurement origin,
                    // specimen identity or a link between data and this card.
                    reasons.push("raw_measurement_provenance_not_verified".into());
                }
                Some(_) => return Err("CALIBRATION_RAW_DIGEST_MISMATCH".into()),
                None => reasons.push("raw_data_not_available".into()),
            }
            if c.review_id
                .as_ref()
                .is_none_or(|s| s.trim().is_empty() || s.len() > 128)
            {
                reasons.push("review_not_recorded".into());
            }
            if !inferred.is_empty() {
                reasons.push("constants_inferred".into());
            }
            if reasons
                .iter()
                .any(|r| r == "process_mismatch" || r == "conditions_outside_recorded_envelope")
            {
                applicability = "outside_envelope";
            }
        } else {
            reasons.push("calibration_not_supplied".into());
        }
        Ok(ProfileAssessment {
            material,
            calibration_applicability: applicability.into(),
            reasons,
            inferred_constants: inferred,
        })
    }
}
