//! Portable, explicitly incomplete-or-complete provenance for measured specimens.
//! Validation checks format and consistency; it does not authenticate a source
//! or establish a constitutive model's experimental applicability.
use crate::{Artifact, MAX_ARTIFACT, VERSION, digest, valid_digest, valid_id};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MeasurementOrigin {
    OriginalInstrumentFile,
    ConvertedMeasurementFile,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalibrationSpecimen {
    pub schema_version: u32,
    pub specimen_id: String,
    /// Digest of the exact frozen machine/filament/slicer/recipe record.
    pub process_sha256: String,
    /// Required immutable file identity; data stay in the artifact store.
    pub measurement: Artifact,
    pub origin: MeasurementOrigin,
    /// Unknown when an independent hash of the original is unavailable.
    pub original_sha256: Option<String>,
    pub source_title: String,
    pub source_reference: Option<String>,
    pub source_license: Option<String>,
    pub test_method: String,
    pub dimensions_m: Option<[f64; 3]>,
    pub mass_kg: Option<f64>,
    /// Column axes describe measured specimen orientation in the material frame.
    pub specimen_to_material: Option<[[f64; 3]; 3]>,
    pub specimen_age_s: Option<f64>,
    pub test_temperature_k: Option<f64>,
    pub relative_humidity_fraction: Option<f64>,
    pub strain_rate_per_s: Option<f64>,
    pub force_uncertainty_n: Option<f64>,
    pub displacement_uncertainty_m: Option<f64>,
    pub instrument_description: Option<String>,
    pub conditioning_description: Option<String>,
    pub known_issues: Vec<String>,
}
/// A traceable measurement collection for exactly one frozen process profile.
/// This records identities and metadata only; it does not establish calibration.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalibrationDataset {
    pub schema_version: u32,
    pub dataset_id: String,
    pub process: Artifact,
    pub specimens: Vec<CalibrationSpecimen>,
    /// Additional raw streams and their caller-declared specimen association.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_streams: Vec<CalibrationStream>,
    /// Preserved supporting documents; version 2 also permits one provenance JSON.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supporting_documents: Vec<Artifact>,
    /// Optional explicit mapping format; absence preserves legacy records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mapping_scheme: Option<String>,
}

/// An additional preserved file; association, synchronization and origin are unverified claims.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalibrationStream {
    pub specimen_id: String,
    pub channel: String,
    pub measurement: Artifact,
    pub origin: MeasurementOrigin,
    pub original_sha256: Option<String>,
}
impl CalibrationStream {
    pub fn check_measurement(&self, bytes: &[u8]) -> Result<(), String> {
        if bytes.len() as u64 != self.measurement.bytes || digest(bytes) != self.measurement.digest
        {
            return Err("CALIBRATION_RAW_DIGEST_MISMATCH".into());
        }
        Ok(())
    }
}

/// Caller-supplied screening claim, not a verified material applicability envelope.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClaimedCalibrationEnvelope {
    pub raw_sha256: String,
    pub temperature_min_k: f64,
    pub temperature_max_k: f64,
    pub max_load_duration_s: f64,
    pub inferred_constants: Vec<String>,
}
impl CalibrationDataset {
    /// Validate identity, limits and specimen-to-process consistency.
    pub fn validate(&self) -> Result<(), String> {
        if !matches!(self.schema_version, 1..=3) {
            return Err("CALIBRATION_DATASET_SCHEMA_UNSUPPORTED".into());
        }
        if !valid_id(&self.dataset_id)
            || !valid_digest(&self.process.digest)
            || self.process.role != "process_profile"
            || self.process.media_type != "application/json"
            || self.process.bytes == 0
            || self.process.bytes > 65_536
        {
            return Err("CALIBRATION_DATASET_IDENTITY_INVALID".into());
        }
        if self.specimens.is_empty() || self.specimens.len() > 128 {
            return Err("CALIBRATION_DATASET_COUNT_INVALID".into());
        }
        let mut ids = std::collections::BTreeSet::new();
        // Several specimen records can refer to distinct blocks of one source
        // workbook. The byte limit applies to unique supplied files, not to
        // repeated references, which remain explicitly reported by staging.
        let mut unique_raw = std::collections::BTreeMap::new();
        let mut total = 0_u64;
        for specimen in &self.specimens {
            specimen.validate()?;
            if specimen.process_sha256 != self.process.digest || !ids.insert(&specimen.specimen_id)
            {
                return Err("CALIBRATION_DATASET_SPECIMEN_MISMATCH".into());
            }
            match unique_raw.insert(&specimen.measurement.digest, specimen.measurement.bytes) {
                Some(size) if size != specimen.measurement.bytes => {
                    return Err("CALIBRATION_RAW_SIZE_CONFLICT".into());
                }
                Some(_) => {}
                None => {
                    total = total
                        .checked_add(specimen.measurement.bytes)
                        .ok_or("CALIBRATION_DATASET_LIMIT")?
                }
            }
            if total > 256 * 1024 * 1024 {
                return Err("CALIBRATION_DATASET_LIMIT".into());
            }
        }
        if (self.schema_version < 3 && !self.additional_streams.is_empty())
            || self.additional_streams.len() > 512
        {
            return Err("CALIBRATION_STREAM_COUNT_INVALID".into());
        }
        let mut stream_names = std::collections::BTreeSet::new();
        for stream in &self.additional_streams {
            let a = &stream.measurement;
            if !ids.contains(&stream.specimen_id)
                || !text_ok(&stream.channel, 128)
                || !stream_names.insert((&stream.specimen_id, &stream.channel))
                || !valid_digest(&a.digest)
                || a.digest == self.process.digest
                || a.role != "raw_measurements"
                || !text_ok(&a.media_type, 128)
                || a.bytes == 0
                || a.bytes > MAX_ARTIFACT as u64
                || stream
                    .original_sha256
                    .as_ref()
                    .is_some_and(|x| !valid_digest(x))
                || (stream.origin == MeasurementOrigin::OriginalInstrumentFile
                    && stream
                        .original_sha256
                        .as_ref()
                        .is_some_and(|x| x != &a.digest))
            {
                return Err("CALIBRATION_STREAM_INVALID".into());
            }
            match unique_raw.insert(&a.digest, a.bytes) {
                Some(size) if size != a.bytes => return Err("CALIBRATION_RAW_SIZE_CONFLICT".into()),
                Some(_) => {}
                None => {
                    total = total
                        .checked_add(a.bytes)
                        .ok_or("CALIBRATION_DATASET_LIMIT")?
                }
            }
            if total > 256 * 1024 * 1024 {
                return Err("CALIBRATION_DATASET_LIMIT".into());
            }
        }
        if self.supporting_documents.len() > if self.schema_version == 1 { 2 } else { 3 } {
            return Err("CALIBRATION_DOCUMENT_LIMIT".into());
        }
        let mut roles = std::collections::BTreeSet::new();
        let mut document_digests = std::collections::BTreeSet::new();
        for doc in &self.supporting_documents {
            let media = match doc.role.as_str() {
                "specimen_metadata_csv" => "text/csv",
                "specimen_label_mapping" => "application/json",
                "reference_provenance_json" if self.schema_version >= 2 => "application/json",
                _ => return Err("CALIBRATION_DOCUMENT_INVALID".into()),
            };
            if doc.media_type != media
                || !valid_digest(&doc.digest)
                || doc.bytes == 0
                || doc.bytes > 2 * 1024 * 1024
                || !roles.insert(doc.role.as_str())
                || !document_digests.insert(&doc.digest)
                || unique_raw.contains_key(&doc.digest)
                || doc.digest == self.process.digest
            {
                return Err("CALIBRATION_DOCUMENT_INVALID".into());
            }
            total = total
                .checked_add(doc.bytes)
                .ok_or("CALIBRATION_DATASET_LIMIT")?;
            if total > 256 * 1024 * 1024 {
                return Err("CALIBRATION_DATASET_LIMIT".into());
            }
        }
        if let Some(scheme) = &self.mapping_scheme
            && ((!matches!(
                scheme.as_str(),
                "gendesign_specimen_mapping_v1" | "gendesign_specimen_mapping_v2"
            )) || (scheme == "gendesign_specimen_mapping_v2" && self.schema_version < 2)
                || !roles.contains("specimen_metadata_csv")
                || !roles.contains("specimen_label_mapping"))
        {
            return Err("CALIBRATION_MAPPING_SCHEME_INVALID".into());
        }
        Ok(())
    }
}
fn text_ok(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.len() <= max && !s.chars().any(char::is_control)
}
fn optional_nonnegative(v: Option<f64>) -> bool {
    v.is_none_or(|x| x.is_finite() && x >= 0.0)
}
fn optional_text(v: &Option<String>) -> bool {
    v.as_ref().is_none_or(|s| text_ok(s, 2048))
}
fn valid_rotation(r: [[f64; 3]; 3]) -> bool {
    for i in 0..3 {
        for j in 0..3 {
            let dot: f64 = (0..3).map(|k| r[k][i] * r[k][j]).sum();
            if !dot.is_finite() || (dot - if i == j { 1.0 } else { 0.0 }).abs() > 1e-8 {
                return false;
            }
        }
    }
    let determinant = r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1])
        - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
        + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0]);
    (determinant - 1.0).abs() <= 1e-8
}
impl CalibrationSpecimen {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != VERSION {
            return Err("CALIBRATION_SCHEMA_UNSUPPORTED".into());
        }
        if !valid_id(&self.specimen_id)
            || !valid_digest(&self.process_sha256)
            || !valid_digest(&self.measurement.digest)
            || self
                .original_sha256
                .as_ref()
                .is_some_and(|x| !valid_digest(x))
        {
            return Err("CALIBRATION_IDENTITY_INVALID".into());
        }
        if self.origin == MeasurementOrigin::OriginalInstrumentFile
            && self
                .original_sha256
                .as_ref()
                .is_some_and(|hash| hash != &self.measurement.digest)
        {
            return Err("CALIBRATION_ORIGINAL_DIGEST_CONFLICT".into());
        }
        if self.measurement.role != "raw_measurements"
            || self.measurement.bytes == 0
            || self.measurement.bytes > MAX_ARTIFACT as u64
            || !text_ok(&self.measurement.media_type, 128)
        {
            return Err("CALIBRATION_ARTIFACT_INVALID".into());
        }
        if !text_ok(&self.source_title, 512)
            || !text_ok(&self.test_method, 512)
            || !optional_text(&self.source_reference)
            || !optional_text(&self.source_license)
            || !optional_text(&self.instrument_description)
            || !optional_text(&self.conditioning_description)
            || self.known_issues.len() > 64
            || self.known_issues.iter().any(|s| !text_ok(s, 2048))
        {
            return Err("CALIBRATION_METADATA_INVALID".into());
        }
        if self
            .dimensions_m
            .is_some_and(|v| v.iter().any(|x| !x.is_finite() || *x <= 0.0))
            || self.mass_kg.is_some_and(|v| !v.is_finite() || v <= 0.0)
            || self
                .test_temperature_k
                .is_some_and(|v| !v.is_finite() || v <= 0.0)
            || self
                .strain_rate_per_s
                .is_some_and(|v| !v.is_finite() || v <= 0.0)
            || self
                .relative_humidity_fraction
                .is_some_and(|v| !v.is_finite() || !(0.0..=1.0).contains(&v))
            || !optional_nonnegative(self.specimen_age_s)
            || !optional_nonnegative(self.force_uncertainty_n)
            || !optional_nonnegative(self.displacement_uncertainty_m)
        {
            return Err("CALIBRATION_MEASUREMENT_INVALID".into());
        }
        if self
            .specimen_to_material
            .is_some_and(|r| !valid_rotation(r))
        {
            return Err("CALIBRATION_FRAME_INVALID".into());
        }
        Ok(())
    }
    /// Validate exact bytes; this does not independently authenticate a source.
    pub fn check_measurement(&self, bytes: &[u8]) -> Result<(), String> {
        self.validate()?;
        if bytes.len() as u64 != self.measurement.bytes || digest(bytes) != self.measurement.digest
        {
            return Err("CALIBRATION_RAW_DIGEST_MISMATCH".into());
        }
        Ok(())
    }
    /// Missing metadata remains missing, and converted/unreconciled sources are
    /// never silently promoted to original instrument measurements.
    pub fn missing_evidence(&self) -> Result<Vec<&'static str>, String> {
        self.validate()?;
        let mut out = Vec::new();
        if self.origin != MeasurementOrigin::OriginalInstrumentFile {
            out.push("original_measurement_not_present");
        }
        if self.original_sha256.is_none() {
            out.push("original_hash_unknown");
        }
        if self.dimensions_m.is_none() {
            out.push("specimen_dimensions_unknown");
        }
        if self.mass_kg.is_none() {
            out.push("specimen_mass_unknown");
        }
        if self.specimen_to_material.is_none() {
            out.push("specimen_axes_unknown");
        }
        if self.specimen_age_s.is_none() {
            out.push("specimen_age_unknown");
        }
        if self.test_temperature_k.is_none() {
            out.push("test_temperature_unknown");
        }
        if self.relative_humidity_fraction.is_none() {
            out.push("humidity_unknown");
        }
        if self.strain_rate_per_s.is_none() {
            out.push("strain_rate_unknown");
        }
        if self.force_uncertainty_n.is_none() || self.displacement_uncertainty_m.is_none() {
            out.push("measurement_uncertainty_unknown");
        }
        if self.instrument_description.is_none() {
            out.push("instrument_unknown");
        }
        if self.conditioning_description.is_none() {
            out.push("conditioning_unknown");
        }
        if !self.known_issues.is_empty() {
            out.push("source_quality_issues_unresolved");
        }
        out.push("source_and_review_not_authenticated");
        Ok(out)
    }
}
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn converted_measurements_remain_unverified_and_hash_checked() {
        let raw = b"time,force\n0,1\n";
        let mut s = CalibrationSpecimen {
            schema_version: 1,
            specimen_id: crate::id(),
            process_sha256: digest(b"process"),
            measurement: Artifact {
                digest: digest(raw),
                role: "raw_measurements".into(),
                media_type: "text/csv".into(),
                bytes: raw.len() as u64,
            },
            origin: MeasurementOrigin::ConvertedMeasurementFile,
            original_sha256: None,
            source_title: "Recorded test data".into(),
            source_reference: None,
            source_license: None,
            test_method: "tensile".into(),
            dimensions_m: None,
            mass_kg: None,
            specimen_to_material: None,
            specimen_age_s: None,
            test_temperature_k: None,
            relative_humidity_fraction: None,
            strain_rate_per_s: None,
            force_uncertainty_n: None,
            displacement_uncertainty_m: None,
            instrument_description: None,
            conditioning_description: None,
            known_issues: vec!["source labels require review".into()],
        };
        s.check_measurement(raw).unwrap();
        assert!(s.check_measurement(b"wrong").is_err());
        let missing = s.missing_evidence().unwrap();
        assert!(missing.contains(&"original_measurement_not_present"));
        assert!(missing.contains(&"specimen_axes_unknown"));
        assert!(missing.contains(&"source_quality_issues_unresolved"));
        assert!(missing.contains(&"source_and_review_not_authenticated"));
        s.specimen_to_material = Some([[-1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);
        assert!(s.validate().unwrap_err().contains("FRAME"));
        s.specimen_to_material = None;
        s.origin = MeasurementOrigin::OriginalInstrumentFile;
        s.original_sha256 = Some(digest(b"different"));
        assert!(
            s.validate()
                .unwrap_err()
                .contains("ORIGINAL_DIGEST_CONFLICT")
        );
    }
}
