//! Versioned analysis identities and state transitions. Validation never grants admission.
use crate::{
    Artifact, MAX_ANALYSIS_ARTIFACT, MAX_ARTIFACT, Revision, canonical, digest, valid_digest,
    valid_id,
};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeSet;

struct UniqueJson(serde_json::Value);
impl<'de> Deserialize<'de> for UniqueJson {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct UniqueVisitor;
        impl<'de> serde::de::Visitor<'de> for UniqueVisitor {
            type Value = UniqueJson;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("duplicate-free JSON")
            }
            fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(UniqueJson(v.into()))
            }
            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<Self::Value, E> {
                Ok(UniqueJson(v.into()))
            }
            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<Self::Value, E> {
                Ok(UniqueJson(v.into()))
            }
            fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<Self::Value, E> {
                serde_json::Number::from_f64(v)
                    .map(|n| UniqueJson(n.into()))
                    .ok_or_else(|| E::custom("ANALYSIS_JSON_NONFINITE"))
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(UniqueJson(v.into()))
            }
            fn visit_string<E: serde::de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(UniqueJson(v.into()))
            }
            fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
                Ok(UniqueJson(serde_json::Value::Null))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<Self::Value, A::Error> {
                let mut values = Vec::new();
                while let Some(UniqueJson(v)) = seq.next_element::<UniqueJson>()? {
                    values.push(v);
                }
                Ok(UniqueJson(values.into()))
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Self::Value, A::Error> {
                let mut values = serde_json::Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    if values.contains_key(&key) {
                        return Err(serde::de::Error::custom("ANALYSIS_JSON_DUPLICATE_KEY"));
                    }
                    values.insert(key, map.next_value::<UniqueJson>()?.0);
                }
                Ok(UniqueJson(values.into()))
            }
        }
        d.deserialize_any(UniqueVisitor)
    }
}
/// Bounded duplicate-free JSON parsing. Callers must validate semantics and identities.
/// This parser does not grant admission or authenticate the document.
pub fn parse_unique<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
    limit: usize,
) -> Result<T, String> {
    if bytes.is_empty() || bytes.len() > limit {
        return Err("ANALYSIS_JSON_SIZE_INVALID".into());
    }
    let unique: UniqueJson = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    serde_json::from_value(unique.0).map_err(|e| e.to_string())
}
pub fn parse_request(bytes: &[u8]) -> Result<AnalysisRequest, String> {
    let value: AnalysisRequest = parse_unique(bytes, 262_144)?;
    value.validate()?;
    Ok(value)
}
pub fn parse_revision(bytes: &[u8]) -> Result<Revision, String> {
    parse_unique(bytes, MAX_ARTIFACT)
}

/// Verify exact artifact bytes before duplicate-free typed JSON parsing.
/// Identity does not authenticate provenance or confer engineering admission.
pub fn parse_artifact<T: serde::de::DeserializeOwned>(
    descriptor: &Artifact,
    bytes: &[u8],
    expected_role: &str,
) -> Result<T, String> {
    artifact(descriptor, expected_role)?;
    if bytes.len() as u64 != descriptor.bytes || digest(bytes) != descriptor.digest {
        return Err("ANALYSIS_ARTIFACT_BYTES_MISMATCH".into());
    }
    parse_unique(bytes, MAX_ANALYSIS_ARTIFACT)
}

fn required_nullable<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    Option::<f64>::deserialize(d)
}
fn text(value: &str, limit: usize) -> bool {
    !value.is_empty()
        && value.trim() == value
        && value.len() <= limit
        && !value.chars().any(char::is_control)
}
fn artifact(value: &Artifact, role: &str) -> Result<(), String> {
    if !valid_digest(&value.digest)
        || value.role != role
        || value.media_type != "application/json"
        || value.bytes == 0
        || value.bytes > MAX_ANALYSIS_ARTIFACT as u64
    {
        return Err("ANALYSIS_ARTIFACT_INVALID".into());
    }
    Ok(())
}
fn names(values: &[String]) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    if values.is_empty()
        || values.len() > 64
        || values.iter().any(|v| !text(v, 128) || !seen.insert(v))
    {
        return Err("ANALYSIS_CASE_NAMES_INVALID".into());
    }
    Ok(())
}
fn frame(r: &[[f64; 3]; 3]) -> Result<(), String> {
    if r.iter().flatten().any(|v| !v.is_finite()) {
        return Err("ANALYSIS_FRAME_INVALID".into());
    }
    for i in 0..3 {
        for j in 0..3 {
            let dot: f64 = (0..3).map(|k| r[k][i] * r[k][j]).sum();
            if (dot - if i == j { 1.0 } else { 0.0 }).abs() > 1e-10 {
                return Err("ANALYSIS_FRAME_INVALID".into());
            }
        }
    }
    let det = r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1])
        - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
        + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0]);
    if (det - 1.0).abs() > 1e-10 {
        return Err("ANALYSIS_FRAME_INVALID".into());
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OperatingConditions {
    pub schema_version: u32,
    pub temperature_k: f64,
    pub load_duration_s: f64,
    #[serde(deserialize_with = "required_nullable")]
    pub strain_rate_per_s: Option<f64>,
    #[serde(deserialize_with = "required_nullable")]
    pub relative_humidity_fraction: Option<f64>,
}
impl OperatingConditions {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err("ANALYSIS_CONDITIONS_SCHEMA_UNSUPPORTED".into());
        }
        if !self.temperature_k.is_finite()
            || self.temperature_k <= 0.0
            || !self.load_duration_s.is_finite()
            || self.load_duration_s < 0.0
            || self
                .strain_rate_per_s
                .is_some_and(|v| !v.is_finite() || v < 0.0)
            || self
                .relative_humidity_fraction
                .is_some_and(|v| !v.is_finite() || !(0.0..=1.0).contains(&v))
        {
            return Err("ANALYSIS_CONDITIONS_INVALID".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ClosedInterval {
    pub min: f64,
    pub max: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeclaredEnvelope {
    pub schema_version: u32,
    pub temperature_k: ClosedInterval,
    pub load_duration_s: ClosedInterval,
    pub strain_rate_per_s: Option<ClosedInterval>,
    pub relative_humidity_fraction: Option<ClosedInterval>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConditionAxis {
    Temperature,
    LoadDuration,
    StrainRate,
    RelativeHumidity,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DeclaredConditionStatus {
    WithinDeclaredConditions,
    Unknown,
    OutsideDeclaredConditions,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeclaredConditionScreen {
    pub status: DeclaredConditionStatus,
    pub unknown: Vec<ConditionAxis>,
    pub outside: Vec<ConditionAxis>,
}
impl DeclaredEnvelope {
    /// Compare caller-declared bounds only. This does not establish experimental support.
    pub fn screen(
        &self,
        conditions: &OperatingConditions,
    ) -> Result<DeclaredConditionScreen, String> {
        conditions.validate()?;
        if self.schema_version != 1 {
            return Err("ANALYSIS_ENVELOPE_SCHEMA_UNSUPPORTED".into());
        }
        let intervals = [
            Some(&self.temperature_k),
            Some(&self.load_duration_s),
            self.strain_rate_per_s.as_ref(),
            self.relative_humidity_fraction.as_ref(),
        ];
        for (i, bounds) in intervals.iter().enumerate() {
            if let Some(b) = bounds
                && (!b.min.is_finite()
                    || !b.max.is_finite()
                    || b.min > b.max
                    || b.min < 0.0
                    || (i == 0 && b.min == 0.0)
                    || (i == 3 && b.max > 1.0))
            {
                return Err("ANALYSIS_ENVELOPE_INVALID".into());
            }
        }
        let values = [
            Some(conditions.temperature_k),
            Some(conditions.load_duration_s),
            conditions.strain_rate_per_s,
            conditions.relative_humidity_fraction,
        ];
        let axes = [
            ConditionAxis::Temperature,
            ConditionAxis::LoadDuration,
            ConditionAxis::StrainRate,
            ConditionAxis::RelativeHumidity,
        ];
        let mut unknown = Vec::new();
        let mut outside = Vec::new();
        for ((bounds, value), axis) in intervals.iter().zip(values).zip(axes) {
            match (bounds, value) {
                (Some(b), Some(v)) if v < b.min || v > b.max => outside.push(axis),
                (Some(_), Some(_)) => {}
                _ => unknown.push(axis),
            }
        }
        let status = if !outside.is_empty() {
            DeclaredConditionStatus::OutsideDeclaredConditions
        } else if !unknown.is_empty() {
            DeclaredConditionStatus::Unknown
        } else {
            DeclaredConditionStatus::WithinDeclaredConditions
        };
        Ok(DeclaredConditionScreen {
            status,
            unknown,
            outside,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Solver {
    RustHex8V1,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisPurpose {
    NumericalVerification,
    EngineeringPrediction,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisCaseBinding {
    pub name: String,
    pub load_case_name: String,
    pub support_case_name: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NativeRefinement {
    pub schema_version: u32,
    pub method: String,
    pub level: u8,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisRequest {
    pub schema_version: u32,
    pub request_id: String,
    pub project_id: String,
    pub study_id: String,
    pub revision_id: String,
    pub revision_sha256: String,
    pub process_sha256: String,
    pub solver: Solver,
    pub purpose: AnalysisPurpose,
    pub input: Artifact,
    pub material_profile: Artifact,
    pub mesh_sha256: String,
    pub material_to_part: [[f64; 3]; 3],
    pub cases: Vec<AnalysisCaseBinding>,
    pub conditions: OperatingConditions,
    pub geometry_evidence: Option<Artifact>,
    pub material_evidence: Option<Artifact>,
    pub boundary_evidence: Option<Artifact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_refinement: Option<NativeRefinement>,
}
impl AnalysisRequest {
    /// Structural validation only: supplied evidence references are not trusted qualification.
    pub fn validate(&self) -> Result<(), String> {
        if let Some(r) = &self.native_refinement
            && (r.schema_version != 1
                || !match r.method.as_str() {
                    "uniform_hex_dyadic_v1" => (1..=3).contains(&r.level),
                    "swept_triangle_median_v1" => r.level <= 5,
                    _ => false,
                }
                || self.geometry_evidence.is_none()
                || self.boundary_evidence.is_none())
        {
            return Err("ANALYSIS_NATIVE_REFINEMENT_UNSUPPORTED".into());
        }
        if self.schema_version != 1 {
            return Err("ANALYSIS_REQUEST_SCHEMA_UNSUPPORTED".into());
        }
        if [
            &self.request_id,
            &self.project_id,
            &self.study_id,
            &self.revision_id,
        ]
        .iter()
        .any(|v| !valid_id(v))
            || [
                &self.revision_sha256,
                &self.process_sha256,
                &self.mesh_sha256,
            ]
            .iter()
            .any(|v| !valid_digest(v))
        {
            return Err("ANALYSIS_REQUEST_IDENTITY_INVALID".into());
        }
        artifact(&self.input, "analysis_input")?;
        artifact(&self.material_profile, "analysis_material_profile")?;
        for (value, role) in [
            (&self.geometry_evidence, "analysis_geometry_evidence"),
            (&self.material_evidence, "analysis_material_evidence"),
            (&self.boundary_evidence, "analysis_boundary_evidence"),
        ] {
            if let Some(value) = value {
                artifact(value, role)?;
            }
        }
        frame(&self.material_to_part)?;
        names(
            &self
                .cases
                .iter()
                .map(|c| c.name.clone())
                .collect::<Vec<_>>(),
        )?;
        if self.cases.iter().any(|c| {
            !text(&c.load_case_name, 128)
                || !text(&c.support_case_name, 128)
                || c.load_case_name == c.support_case_name
        }) {
            return Err("ANALYSIS_CASE_BINDING_INVALID".into());
        }
        self.conditions.validate()?;
        if self.purpose == AnalysisPurpose::EngineeringPrediction {
            if self.geometry_evidence.is_none()
                || self.material_evidence.is_none()
                || self.boundary_evidence.is_none()
            {
                return Err("ANALYSIS_QUALIFICATION_EVIDENCE_REQUIRED".into());
            }
            if self.conditions.strain_rate_per_s.is_none()
                || self.conditions.relative_humidity_fraction.is_none()
            {
                return Err("ANALYSIS_SERVICE_CONDITIONS_UNKNOWN".into());
            }
        }
        Ok(())
    }
    pub fn content_sha256(&self) -> Result<String, String> {
        self.validate()?;
        Ok(digest(&canonical(self)?))
    }
    pub fn bind_revision(&self, revision: &Revision) -> Result<(), String> {
        self.validate()?;
        revision.study.validate_for_capture()?;
        let scale = match revision.source_units.as_str() {
            "nanometer" => 1e-9,
            "micrometer" => 1e-6,
            "millimeter" => 0.001,
            "centimeter" => 0.01,
            "meter" => 1.0,
            "inch" => 0.0254,
            "foot" => 0.3048,
            _ => return Err("ANALYSIS_SOURCE_UNITS_UNSUPPORTED".into()),
        };
        if revision.host_commit.len() != 40
            || !revision
                .host_commit
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("ANALYSIS_HOST_IDENTITY_INVALID".into());
        }
        if revision.source_to_analysis_scale != scale
            || revision.analysis_units != "m,kg,s,N,Pa,K; right-handed Z-up"
            || !valid_digest(&revision.geometry_fingerprint)
        {
            return Err("ANALYSIS_REVISION_UNITS_INVALID".into());
        }
        for (value, role, media) in [
            (
                &revision.source,
                "source_cad",
                "application/vnd.solidcraft+json",
            ),
            (&revision.surface, "engineering_surface", "model/3mf"),
            (&revision.face_map, "region_map", "application/json"),
        ] {
            if !valid_digest(&value.digest)
                || value.role != role
                || value.media_type != media
                || value.bytes == 0
                || value.bytes > MAX_ARTIFACT as u64
            {
                return Err("ANALYSIS_REVISION_ARTIFACT_INVALID".into());
            }
        }
        if revision.schema_version != 1
            || self.project_id != revision.study.project_id
            || self.study_id != revision.study.study_id
            || self.revision_id != revision.revision_id
            || self.revision_sha256 != digest(&canonical(revision)?)
            || self.process_sha256 != digest(&canonical(&revision.study.process_profile)?)
            || self.conditions.temperature_k != revision.study.service_temperature_k
            || self.conditions.load_duration_s != revision.study.load_duration_s
        {
            return Err("ANALYSIS_REVISION_BINDING_INVALID".into());
        }
        for case in &self.cases {
            for (name, role) in [
                (&case.load_case_name, crate::RegionRole::Load),
                (&case.support_case_name, crate::RegionRole::Support),
            ] {
                let captured = revision
                    .study
                    .load_cases
                    .iter()
                    .find(|c| &c.name == name)
                    .ok_or("ANALYSIS_CAPTURED_CASE_MISSING")?;
                let region = revision
                    .study
                    .regions
                    .iter()
                    .find(|r| r.name == captured.region)
                    .ok_or("ANALYSIS_CAPTURED_REGION_MISSING")?;
                let valid = if role == crate::RegionRole::Load {
                    !captured.fixed_dofs.iter().any(|v| *v)
                        && captured.force_n.iter().any(|v| *v != 0.)
                } else {
                    captured.fixed_dofs.iter().any(|v| *v)
                        && captured.force_n.iter().all(|v| *v == 0.)
                };
                if region.role != role || !valid {
                    return Err("ANALYSIS_CAPTURED_CASE_ROLE_INVALID".into());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn legacy_worker_output_cannot_satisfy_native_input_binding() {
        let (mut q, r) = fixture();
        let mut output = AnalysisWorkerOutput {
            schema_version: 1,
            work_order_sha256: "a".repeat(64),
            run_id: crate::id(),
            generation: 1,
            request_sha256: "b".repeat(64),
            cases: vec![],
            native_input_binding: None,
        };
        output.bind_native_input(&q, &r).unwrap();
        assert!(
            serde_json::to_value(&output)
                .unwrap()
                .get("native_input_binding")
                .is_none()
        );
        q.geometry_evidence = Some(a("analysis_geometry_evidence"));
        q.boundary_evidence = Some(a("analysis_boundary_evidence"));
        assert_eq!(
            output.bind_native_input(&q, &r).unwrap_err(),
            "ANALYSIS_WORKER_NATIVE_INPUT_BINDING_MISMATCH"
        );
        output.native_input_binding = NativeInputBinding::expected(&q, &r).unwrap();
        output.bind_native_input(&q, &r).unwrap();
        output.native_input_binding.as_mut().unwrap().source_sha256 = "f".repeat(64);
        assert!(output.bind_native_input(&q, &r).is_err());
    }
    #[test]
    fn native_refinement_is_explicit_bounded_and_absent_legacy_encoding_is_stable() {
        let (mut q, _) = fixture();
        assert!(
            serde_json::to_value(&q)
                .unwrap()
                .get("native_refinement")
                .is_none()
        );
        q.native_refinement = Some(NativeRefinement {
            schema_version: 1,
            method: "uniform_hex_dyadic_v1".into(),
            level: 1,
        });
        assert!(q.validate().is_err());
        q.geometry_evidence = Some(a("analysis_geometry_evidence"));
        q.boundary_evidence = Some(a("analysis_boundary_evidence"));
        q.validate().unwrap();
        for level in [0, 4] {
            q.native_refinement.as_mut().unwrap().level = level;
            assert!(q.validate().is_err());
        }
        q.native_refinement.as_mut().unwrap().level = 1;
        q.native_refinement.as_mut().unwrap().method = "unverified".into();
        assert!(q.validate().is_err());
        q.native_refinement.as_mut().unwrap().method = "swept_triangle_median_v1".into();
        for level in [0, 5] {
            q.native_refinement.as_mut().unwrap().level = level;
            q.validate().unwrap();
        }
        q.native_refinement.as_mut().unwrap().level = 6;
        assert!(q.validate().is_err());
    }

    fn a(role: &str) -> Artifact {
        Artifact {
            digest: "a".repeat(64),
            role: role.into(),
            media_type: "application/json".into(),
            bytes: 10,
        }
    }
    fn fixture() -> (AnalysisRequest, Revision) {
        let project_id = crate::id();
        let study_id = crate::id();
        let revision_id = crate::id();
        let revision: Revision = serde_json::from_value(json!({
            "schema_version":1,"revision_id":revision_id,
            "study":{"schema_version":1,"project_id":project_id,"study_id":study_id,"title":"contract control",
                "regions":[{"name":"load","body":"body","face":"face","role":"load"},{"name":"mount","body":"body","face":"other","role":"support"}],
                "load_cases":[{"name":"first","region":"load","force_n":[0,-1,0],"fixed_dofs":[false,false,false]},
                              {"name":"second","region":"load","force_n":[1,0,0],"fixed_dofs":[false,false,false]},
                              {"name":"support","region":"mount","force_n":[0,0,0],"fixed_dofs":[true,true,true]}],
                "process_profile":{"schema_version":1},"material_card":null,
                "objective":{"kind":"minimum_compliance","material_fraction":0.5},
                "service_temperature_k":293.15,"load_duration_s":1,
                "build_rotation":[[1,0,0],[0,1,0],[0,0,1]]},
            "host_commit":"1".repeat(40),"source":{"digest":"b".repeat(64),"role":"source_cad","media_type":"application/vnd.solidcraft+json","bytes":10},
            "surface":{"digest":"c".repeat(64),"role":"engineering_surface","media_type":"model/3mf","bytes":10},
            "face_map":a("region_map"),"geometry_fingerprint":"d".repeat(64),"source_units":"millimeter",
            "source_to_analysis_scale":0.001,"analysis_units":"m,kg,s,N,Pa,K; right-handed Z-up"
        })).unwrap();
        let request = AnalysisRequest {
            schema_version: 1,
            request_id: crate::id(),
            project_id,
            study_id,
            revision_id,
            revision_sha256: digest(&canonical(&revision).unwrap()),
            process_sha256: digest(&canonical(&revision.study.process_profile).unwrap()),
            solver: Solver::RustHex8V1,
            purpose: AnalysisPurpose::NumericalVerification,
            input: a("analysis_input"),
            material_profile: a("analysis_material_profile"),
            mesh_sha256: "e".repeat(64),
            material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            cases: ["first", "second"]
                .into_iter()
                .map(|name| AnalysisCaseBinding {
                    name: name.into(),
                    load_case_name: name.into(),
                    support_case_name: "support".into(),
                })
                .collect(),
            conditions: OperatingConditions {
                schema_version: 1,
                temperature_k: 293.15,
                load_duration_s: 1.,
                strain_rate_per_s: None,
                relative_humidity_fraction: None,
            },
            geometry_evidence: None,
            material_evidence: None,
            boundary_evidence: None,
            native_refinement: None,
        };
        (request, revision)
    }
    #[test]
    fn request_binds_revision_cases_process_conditions_and_units() {
        let (request, revision) = fixture();
        request.bind_revision(&revision).unwrap();
        for change in 0..7 {
            let mut bad = request.clone();
            match change {
                0 => bad.project_id = crate::id(),
                1 => bad.revision_sha256 = "f".repeat(64),
                2 => bad.process_sha256 = "f".repeat(64),
                3 => bad.cases[0].load_case_name = "absent".into(),
                4 => bad.conditions.temperature_k += 1.,
                5 => bad.conditions.load_duration_s += 1.,
                _ => bad.study_id = crate::id(),
            }
            assert!(bad.bind_revision(&revision).is_err());
        }
        for change in 0..5 {
            let mut changed = revision.clone();
            match change {
                0 => changed.source_to_analysis_scale = 1.,
                1 => changed.analysis_units = "mm".into(),
                2 => changed.source.role = "other".into(),
                3 => changed.geometry_fingerprint = "bad".into(),
                _ => changed.host_commit = "invalid".into(),
            }
            let mut rebased = request.clone();
            rebased.revision_sha256 = digest(&canonical(&changed).unwrap());
            assert!(rebased.bind_revision(&changed).is_err());
        }
    }
    #[test]
    fn unknown_conditions_are_explicit_and_claimed_admission_is_rejected() {
        let (request, _) = fixture();
        let value = serde_json::to_value(&request).unwrap();
        assert!(serde_json::from_value::<AnalysisRequest>(value.clone()).is_ok());
        for name in ["strain_rate_per_s", "relative_humidity_fraction"] {
            let mut missing = value.clone();
            missing["conditions"].as_object_mut().unwrap().remove(name);
            assert!(serde_json::from_value::<AnalysisRequest>(missing).is_err());
        }
        for name in ["analysis_admitted", "qualified", "approved"] {
            let mut forged = value.clone();
            forged[name] = json!(true);
            assert!(serde_json::from_value::<AnalysisRequest>(forged).is_err());
        }
        let mut invalid = request.clone();
        invalid.conditions.strain_rate_per_s = Some(f64::NAN);
        assert!(invalid.validate().is_err());
        invalid.conditions = request.conditions.clone();
        invalid.conditions.relative_humidity_fraction = Some(1.1);
        assert!(invalid.validate().is_err());
        invalid.conditions = request.conditions;
        invalid.material_to_part[2][2] = -1.;
        assert!(invalid.validate().is_err());
    }
    #[test]
    fn malformed_inputs_roles_versions_and_case_names_are_refused() {
        let (request, _) = fixture();
        for change in 0..8 {
            let mut bad = request.clone();
            match change {
                0 => bad.schema_version = 2,
                1 => bad.input.bytes = 0,
                2 => bad.input.bytes = MAX_ANALYSIS_ARTIFACT as u64 + 1,
                3 => bad.input.media_type = "text/plain".into(),
                4 => bad.material_profile.role = "analysis_input".into(),
                5 => bad.cases.push(bad.cases[0].clone()),
                6 => bad.geometry_evidence = Some(a("unverified_other_role")),
                _ => bad.conditions.load_duration_s = f64::INFINITY,
            }
            assert!(bad.validate().is_err());
        }
        // Analysis inputs use the separate analysis cap, not the 32 MiB capture cap.
        let mut large = request.clone();
        for bytes in [MAX_ARTIFACT as u64 + 1, MAX_ANALYSIS_ARTIFACT as u64] {
            large.input.bytes = bytes;
            assert!(large.validate().is_ok());
        }
    }
    #[test]
    fn engineering_purpose_requires_evidence_and_known_conditions_but_never_grants_admission() {
        let (mut request, revision) = fixture();
        request.purpose = AnalysisPurpose::EngineeringPrediction;
        assert_eq!(
            request.validate().unwrap_err(),
            "ANALYSIS_QUALIFICATION_EVIDENCE_REQUIRED"
        );
        request.geometry_evidence = Some(a("analysis_geometry_evidence"));
        request.material_evidence = Some(a("analysis_material_evidence"));
        request.boundary_evidence = Some(a("analysis_boundary_evidence"));
        assert_eq!(
            request.validate().unwrap_err(),
            "ANALYSIS_SERVICE_CONDITIONS_UNKNOWN"
        );
        request.conditions.strain_rate_per_s = Some(0.001);
        request.conditions.relative_humidity_fraction = Some(0.5);
        request.bind_revision(&revision).unwrap();
        let value = serde_json::to_value(request).unwrap();
        assert!(value.get("analysis_admitted").is_none() && value.get("qualified").is_none());
    }
    #[test]
    fn duplicate_keys_in_generic_revision_metadata_and_bounded_parsing_are_refused() {
        let (request, revision) = fixture();
        parse_request(&canonical(&request).unwrap()).unwrap();
        let raw = serde_json::to_string(&revision).unwrap();
        let duplicated = raw.replace(
            "\"process_profile\":{\"schema_version\":1}",
            "\"process_profile\":{\"schema_version\":1,\"schema_version\":1}",
        );
        assert_ne!(raw, duplicated);
        assert!(
            parse_revision(duplicated.as_bytes())
                .unwrap_err()
                .contains("ANALYSIS_JSON_DUPLICATE_KEY")
        );
        let request_bytes = canonical(&request).unwrap();
        let mut trailing = request_bytes.clone();
        trailing.extend_from_slice(b" {}");
        assert!(parse_request(&trailing).is_err());
        assert!(parse_request(&vec![b' '; 262_145]).is_err());
        assert!(parse_request(b"{}").is_err());
    }
    #[test]
    fn envelope_unknowns_outside_precedence_and_endpoints_are_explicit() {
        let (request, _) = fixture();
        let mut envelope = DeclaredEnvelope {
            schema_version: 1,
            temperature_k: ClosedInterval {
                min: 290.,
                max: 300.,
            },
            load_duration_s: ClosedInterval { min: 0., max: 10. },
            strain_rate_per_s: Some(ClosedInterval { min: 0., max: 0.01 }),
            relative_humidity_fraction: Some(ClosedInterval { min: 0., max: 1. }),
        };
        let mut conditions = request.conditions;
        assert_eq!(
            envelope.screen(&conditions).unwrap().status,
            DeclaredConditionStatus::Unknown
        );
        conditions.temperature_k = 301.;
        let result = envelope.screen(&conditions).unwrap();
        assert_eq!(
            result.status,
            DeclaredConditionStatus::OutsideDeclaredConditions
        );
        assert_eq!(result.outside, vec![ConditionAxis::Temperature]);
        assert_eq!(
            result.unknown,
            vec![ConditionAxis::StrainRate, ConditionAxis::RelativeHumidity]
        );
        conditions.temperature_k = 300.;
        conditions.strain_rate_per_s = Some(0.01);
        conditions.relative_humidity_fraction = Some(1.);
        assert_eq!(
            envelope.screen(&conditions).unwrap().status,
            DeclaredConditionStatus::WithinDeclaredConditions
        );
        envelope.temperature_k.min = 0.;
        assert!(envelope.screen(&conditions).is_err());
        envelope.temperature_k.min = 301.;
        assert!(envelope.screen(&conditions).is_err());
    }
    fn run(request: &AnalysisRequest) -> AnalysisRun {
        AnalysisRun {
            schema_version: 1,
            run_id: crate::id(),
            project_id: request.project_id.clone(),
            study_id: request.study_id.clone(),
            request_sha256: request.content_sha256().unwrap(),
            generation: 1,
            recorded_at_ms: 1,
            state: RunState::Queued,
        }
    }
    #[test]
    fn state_transitions_fence_stale_generations_and_terminal_rewrites() {
        let (request, _) = fixture();
        let queued = run(&request);
        queued.validate_successor(&queued).unwrap();
        let mut running = queued.clone();
        running.recorded_at_ms = 2;
        running.state = RunState::Running {
            execution: a("analysis_execution_record"),
        };
        queued.validate_successor(&running).unwrap();
        let mut failed = running.clone();
        failed.state = RunState::Failed {
            code: "CANCEL_TIMEOUT".into(),
            detail: "observed failure".into(),
        };
        running.validate_successor(&failed).unwrap();
        let mut retry = failed.clone();
        retry.generation = 2;
        retry.state = RunState::Queued;
        failed.validate_successor(&retry).unwrap();
        assert!(running.validate_successor(&retry).is_err());
        retry.generation = 3;
        assert!(failed.validate_successor(&retry).is_err());
        retry.generation = 1;
        assert!(failed.validate_successor(&retry).is_err());
        let mut completed = running.clone();
        completed.state = RunState::Completed {
            execution: a("analysis_execution_record"),
            evidence: a("analysis_result_evidence"),
        };
        running.validate_successor(&completed).unwrap();
        assert!(queued.validate_successor(&completed).is_err());
        assert!(completed.validate_successor(&failed).is_err());
        let mut rewrite = completed.clone();
        rewrite.recorded_at_ms += 1;
        assert!(completed.validate_successor(&rewrite).is_err());
        let mut stale = failed.clone();
        stale.recorded_at_ms = 0;
        assert!(running.validate_successor(&stale).is_err());
        let mut substituted = completed.clone();
        if let RunState::Completed { execution, .. } = &mut substituted.state {
            execution.digest = "f".repeat(64);
        }
        assert!(running.validate_successor(&substituted).is_err());
    }
    #[test]
    fn completion_evidence_binds_every_case_mesh_and_generation_without_hash_cycle() {
        let (request, _) = fixture();
        let mut completed = run(&request);
        let bytes = canonical(&request).unwrap();
        let mut request_artifact = a("analysis_request");
        request_artifact.digest = digest(&bytes);
        request_artifact.bytes = bytes.len() as u64;
        let evidence = AnalysisEvidence {
            schema_version: 1,
            run_id: completed.run_id.clone(),
            generation: 1,
            request: request_artifact,
            execution: a("analysis_execution_record"),
            cases: request
                .cases
                .iter()
                .map(|case| CaseEvidence {
                    case_name: case.name.clone(),
                    mesh_sha256: request.mesh_sha256.clone(),
                    displacement: a("analysis_displacement_manifest"),
                    strain: a("analysis_strain_manifest"),
                    stress: a("analysis_stress_manifest"),
                    numerical_receipt: a("analysis_numerical_receipt"),
                })
                .collect(),
        };
        let data = canonical(&evidence).unwrap();
        let mut output = a("analysis_result_evidence");
        output.digest = digest(&data);
        output.bytes = data.len() as u64;
        completed.state = RunState::Completed {
            execution: evidence.execution.clone(),
            evidence: output,
        };
        evidence.bind_completed(&request, &completed).unwrap();
        for change in 0..6 {
            let mut bad = evidence.clone();
            match change {
                0 => bad.generation = 2,
                1 => bad.cases.reverse(),
                2 => bad.cases[0].mesh_sha256 = "f".repeat(64),
                3 => bad.cases[0].stress.role = "analysis_strain_manifest".into(),
                4 => bad.request.bytes += 1,
                _ => bad.cases[0].numerical_receipt.digest = "f".repeat(64),
            }
            assert!(bad.bind_completed(&request, &completed).is_err());
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RunState {
    Queued,
    Running {
        execution: Artifact,
    },
    Completed {
        execution: Artifact,
        evidence: Artifact,
    },
    Cancelled {
        reason: String,
    },
    Failed {
        code: String,
        detail: String,
    },
}

/// JSON Schema covers local shape/ranges; cross-artifact and runtime checks remain required.
pub fn schemas() -> serde_json::Value {
    use serde_json::{Value, json};
    fn restrict(value: &mut Value) {
        if let Some(object) = value.as_object_mut() {
            if let Some(properties) = object.get_mut("properties").and_then(Value::as_object_mut) {
                if let Some(version) = properties.get_mut("schema_version") {
                    version["const"] = json!(1);
                }
                if properties
                    .get("temperature_k")
                    .is_some_and(|v| v["type"] == "number")
                {
                    properties["temperature_k"]["exclusiveMinimum"] = json!(0);
                    properties["load_duration_s"]["minimum"] = json!(0);
                    properties["strain_rate_per_s"]["minimum"] = json!(0);
                    properties["relative_humidity_fraction"]["minimum"] = json!(0);
                    properties["relative_humidity_fraction"]["maximum"] = json!(1);
                    object["required"] = json!([
                        "schema_version",
                        "temperature_k",
                        "load_duration_s",
                        "strain_rate_per_s",
                        "relative_humidity_fraction"
                    ]);
                }
            }
            if let Some(properties) = object.get_mut("properties").and_then(Value::as_object_mut) {
                for (name, schema) in properties {
                    if name.ends_with("_sha256") || name == "digest" {
                        schema["pattern"] = json!("^[0-9a-f]{64}$");
                    }
                    if [
                        "request_id",
                        "project_id",
                        "study_id",
                        "revision_id",
                        "run_id",
                    ]
                    .contains(&name.as_str())
                    {
                        schema["pattern"] =
                            json!("^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$");
                    }
                    if name == "cases" {
                        schema["minItems"] = json!(1);
                        schema["maxItems"] = json!(64);
                        schema["uniqueItems"] = json!(true);
                    }
                }
            }
            for child in object.values_mut() {
                restrict(child);
            }
        } else if let Some(array) = value.as_array_mut() {
            for child in array {
                restrict(child);
            }
        }
    }
    let mut result = json!({
        "analysis_bundle":schemars::schema_for!(crate::analysis_bundle::AnalysisBundle),
        "analysis_selection":schemars::schema_for!(crate::analysis_selection::AnalysisSelection),
        "analysis_request":schemars::schema_for!(AnalysisRequest),
        "analysis_run":schemars::schema_for!(AnalysisRun),
        "analysis_result_evidence":schemars::schema_for!(AnalysisEvidence),
        "analysis_operating_conditions":schemars::schema_for!(OperatingConditions),
        "analysis_declared_envelope":schemars::schema_for!(DeclaredEnvelope)
        ,"analysis_work_order":schemars::schema_for!(AnalysisWorkOrder)
        ,"analysis_worker_output":schemars::schema_for!(AnalysisWorkerOutput)
        ,"analysis_limits":schemars::schema_for!(crate::analysis_execution::AnalysisLimits)
        ,"analysis_execution_record":schemars::schema_for!(crate::analysis_execution::ExecutionRecord)
        ,"analysis_supervision_receipt":schemars::schema_for!(crate::analysis_execution::SupervisionReceipt)
        ,"analysis_supervised_case":schemars::schema_for!(crate::analysis_execution::SupervisedCase)
        ,"analysis_limit_observation":schemars::schema_for!(crate::resource_observation::LimitObservation)
    });
    restrict(&mut result);
    result["analysis_request"]["$defs"]["NativeRefinement"]["properties"]["method"]["enum"] =
        json!(["uniform_hex_dyadic_v1", "swept_triangle_median_v1"]);
    result["analysis_request"]["$defs"]["NativeRefinement"]["properties"]["level"]["minimum"] =
        json!(0);
    result["analysis_request"]["$defs"]["NativeRefinement"]["properties"]["level"]["maximum"] =
        json!(5);
    result["analysis_request"]["$defs"]["NativeRefinement"]["oneOf"] = json!([
        {"properties":{"method":{"const":"uniform_hex_dyadic_v1"},"level":{"minimum":1,"maximum":3}}},
        {"properties":{"method":{"const":"swept_triangle_median_v1"},"level":{"minimum":0,"maximum":5}}}
    ]);
    result["analysis_supervised_case"]["properties"]["schema_version"]["const"] = json!(2);
    result["analysis_bundle"]["properties"]["history"]["minItems"] = json!(1);
    result["analysis_bundle"]["properties"]["history"]["maxItems"] = json!(512);
    result["analysis_bundle"]["properties"]["blobs"]["minProperties"] = json!(1);
    result["analysis_bundle"]["properties"]["blobs"]["maxProperties"] = json!(8192);
    result["analysis_bundle"]["properties"]["blobs"]["propertyNames"] =
        json!({"pattern":"^[0-9a-f]{64}$"});
    result["analysis_bundle"]["properties"]["blobs"]["additionalProperties"]["minimum"] = json!(1);
    result["analysis_bundle"]["properties"]["blobs"]["additionalProperties"]["maximum"] =
        json!(crate::MAX_ANALYSIS_ARTIFACT);

    // Apply local constraints to both top-level schemas and nested definitions.
    fn execution_ranges(value: &mut Value) {
        if let Some(object) = value.as_object_mut() {
            if let Some(properties) = object.get_mut("properties").and_then(Value::as_object_mut) {
                if properties.contains_key("wall_ms") && properties.contains_key("cpu_seconds") {
                    for (name, lo, hi) in [
                        (
                            "virtual_bytes",
                            64_u64 * 1024 * 1024,
                            64_u64 * 1024 * 1024 * 1024,
                        ),
                        ("cpu_seconds", 1, 86400),
                        ("file_bytes", 1, 4_u64 * 1024 * 1024 * 1024),
                        ("wall_ms", 1, 86400000),
                    ] {
                        properties[name]["minimum"] = json!(lo);
                        properties[name]["maximum"] = json!(hi);
                    }
                }
                if properties.contains_key("soft") && properties.contains_key("hard") {
                    object.insert("required".into(), json!(["soft", "hard"]));
                }
            }
            for child in object.values_mut() {
                execution_ranges(child);
            }
        } else if let Some(array) = value.as_array_mut() {
            for child in array {
                execution_ranges(child);
            }
        }
    }
    execution_ranges(&mut result);
    for name in [
        "analysis_execution_record",
        "analysis_supervision_receipt",
        "analysis_supervised_case",
    ] {
        result[name]["properties"]["generation"]["minimum"] = json!(1);
    }
    result["analysis_supervision_receipt"]["properties"]["pid"]["minimum"] = json!(1);
    result["analysis_supervision_receipt"]["properties"]["exit_code"]["const"] = json!(0);
    result["analysis_limit_observation"]["properties"]["status"]["const"] =
        json!("requested_limits_observed_at_sample");
    result["analysis_supervision_receipt"]["$defs"]["LimitObservation"]["properties"]["status"]["const"] =
        json!("requested_limits_observed_at_sample");
    result["analysis_request"]["allOf"] = json!([{
        "if":{"properties":{"purpose":{"const":"engineering_prediction"}},"required":["purpose"]},
        "then":{"required":["geometry_evidence","material_evidence","boundary_evidence"],"properties":{
            "geometry_evidence":{"type":"object"},"material_evidence":{"type":"object"},"boundary_evidence":{"type":"object"},
            "conditions":{"properties":{"strain_rate_per_s":{"type":"number"},"relative_humidity_fraction":{"type":"number"}}}
        }}
    }]);
    result
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisWorkOrder {
    pub schema_version: u32,
    pub run_id: String,
    pub generation: u64,
    pub request_sha256: String,
}
impl AnalysisWorkOrder {
    pub fn bind_request(&self, request: &AnalysisRequest) -> Result<(), String> {
        if self.schema_version != 1
            || !valid_id(&self.run_id)
            || self.generation == 0
            || self.request_sha256 != request.content_sha256()?
        {
            return Err("ANALYSIS_WORK_ORDER_INVALID".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WorkerOutputFile {
    pub file: String,
    pub sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisCaseManifest {
    pub schema_version: u32,
    pub case_name: String,
    pub mesh_sha256: String,
    pub ordering_sha256: String,
    pub summary_sha256: String,
    pub chunked_fields: std::collections::BTreeMap<String, WorkerOutputFile>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisWorkerCase {
    pub name: String,
    pub directory: String,
    pub manifest_sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisWorkerOutput {
    pub schema_version: u32,
    pub work_order_sha256: String,
    pub run_id: String,
    pub generation: u64,
    pub request_sha256: String,
    pub cases: Vec<AnalysisWorkerCase>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub native_input_binding: Option<NativeInputBinding>,
}
/// Receipt correlation only. Consumers must also recompute source/transfer
/// checks and validate the actual worker image; these hashes alone are not proof.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NativeInputBinding {
    pub schema_version: u32,
    pub checker: String,
    pub source_sha256: String,
    pub face_map_sha256: String,
    pub geometry_evidence_sha256: String,
    pub boundary_evidence_sha256: String,
}
impl NativeInputBinding {
    pub fn expected(
        request: &AnalysisRequest,
        revision: &Revision,
    ) -> Result<Option<Self>, String> {
        match (&request.geometry_evidence, &request.boundary_evidence) {
            (None, None) => Ok(None),
            (Some(g), Some(b)) => Ok(Some(Self {
                schema_version: 1,
                checker: "native_prism_geometry_and_constant_traction_v1".into(),
                source_sha256: revision.source.digest.clone(),
                face_map_sha256: revision.face_map.digest.clone(),
                geometry_evidence_sha256: g.digest.clone(),
                boundary_evidence_sha256: b.digest.clone(),
            })),
            _ => Err("ANALYSIS_NATIVE_EVIDENCE_PAIR_REQUIRED".into()),
        }
    }
}
impl AnalysisWorkerOutput {
    pub fn bind_native_input(
        &self,
        request: &AnalysisRequest,
        revision: &Revision,
    ) -> Result<(), String> {
        if self.native_input_binding != NativeInputBinding::expected(request, revision)? {
            return Err("ANALYSIS_WORKER_NATIVE_INPUT_BINDING_MISMATCH".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisRun {
    pub schema_version: u32,
    pub run_id: String,
    pub project_id: String,
    pub study_id: String,
    pub request_sha256: String,
    pub generation: u64,
    pub recorded_at_ms: u64,
    pub state: RunState,
}
impl AnalysisRun {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1
            || !valid_id(&self.run_id)
            || !valid_id(&self.project_id)
            || !valid_id(&self.study_id)
            || !valid_digest(&self.request_sha256)
            || self.generation == 0
        {
            return Err("ANALYSIS_RUN_IDENTITY_INVALID".into());
        }
        match &self.state {
            RunState::Running { execution } => artifact(execution, "analysis_execution_record")?,
            RunState::Completed {
                execution,
                evidence,
            } => {
                artifact(execution, "analysis_execution_record")?;
                artifact(evidence, "analysis_result_evidence")?;
            }
            RunState::Cancelled { reason } if !text(reason, 2048) => {
                return Err("ANALYSIS_RUN_REASON_INVALID".into());
            }
            RunState::Failed { code, detail } if !text(code, 128) || !text(detail, 2048) => {
                return Err("ANALYSIS_RUN_REASON_INVALID".into());
            }
            _ => {}
        }
        Ok(())
    }
    pub fn validate_successor(&self, next: &Self) -> Result<(), String> {
        self.validate()?;
        next.validate()?;
        if self.run_id != next.run_id
            || self.project_id != next.project_id
            || self.study_id != next.study_id
            || self.request_sha256 != next.request_sha256
            || next.recorded_at_ms < self.recorded_at_ms
        {
            return Err("ANALYSIS_RUN_FENCE_INVALID".into());
        }
        if canonical(self)? == canonical(next)? {
            return Ok(());
        }
        let allowed = if next.generation == self.generation {
            matches!(
                (&self.state, &next.state),
                (
                    RunState::Queued,
                    RunState::Running { .. } | RunState::Cancelled { .. } | RunState::Failed { .. }
                ) | (
                    RunState::Running { .. },
                    RunState::Completed { .. }
                        | RunState::Cancelled { .. }
                        | RunState::Failed { .. }
                )
            )
        } else {
            self.generation.checked_add(1) == Some(next.generation)
                && matches!(
                    self.state,
                    RunState::Failed { .. } | RunState::Cancelled { .. }
                )
                && matches!(next.state, RunState::Queued)
        };
        if !allowed {
            return Err("ANALYSIS_RUN_TRANSITION_INVALID".into());
        }
        if let (RunState::Running { execution: a }, RunState::Completed { execution: b, .. }) =
            (&self.state, &next.state)
            && canonical(a)? != canonical(b)?
        {
            return Err("ANALYSIS_EXECUTION_BINDING_INVALID".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaseEvidence {
    pub case_name: String,
    pub mesh_sha256: String,
    pub displacement: Artifact,
    pub strain: Artifact,
    pub stress: Artifact,
    pub numerical_receipt: Artifact,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisEvidence {
    pub schema_version: u32,
    pub run_id: String,
    pub generation: u64,
    pub request: Artifact,
    pub execution: Artifact,
    pub cases: Vec<CaseEvidence>,
}
impl AnalysisEvidence {
    /// Check identity and canonical completion binding, not field bytes or qualification.
    pub fn bind_completed(
        &self,
        request: &AnalysisRequest,
        run: &AnalysisRun,
    ) -> Result<(), String> {
        request.validate()?;
        run.validate()?;
        artifact(&self.request, "analysis_request")?;
        artifact(&self.execution, "analysis_execution_record")?;
        let request_bytes = canonical(request)?;
        if self.schema_version != 1
            || self.run_id != run.run_id
            || self.generation != run.generation
            || run.project_id != request.project_id
            || run.study_id != request.study_id
            || run.request_sha256 != digest(&request_bytes)
            || self.request.digest != run.request_sha256
            || self.request.bytes != request_bytes.len() as u64
            || self.cases.len() != request.cases.len()
        {
            return Err("ANALYSIS_EVIDENCE_BINDING_INVALID".into());
        }
        for (case, name) in self.cases.iter().zip(&request.cases) {
            if case.case_name != name.name || case.mesh_sha256 != request.mesh_sha256 {
                return Err("ANALYSIS_CASE_EVIDENCE_BINDING_INVALID".into());
            }
            artifact(&case.displacement, "analysis_displacement_manifest")?;
            artifact(&case.strain, "analysis_strain_manifest")?;
            artifact(&case.stress, "analysis_stress_manifest")?;
            artifact(&case.numerical_receipt, "analysis_numerical_receipt")?;
        }
        let RunState::Completed {
            execution,
            evidence,
        } = &run.state
        else {
            return Err("ANALYSIS_RUN_NOT_COMPLETED".into());
        };
        let bytes = canonical(self)?;
        if canonical(execution)? != canonical(&self.execution)?
            || evidence.digest != digest(&bytes)
            || evidence.bytes != bytes.len() as u64
        {
            return Err("ANALYSIS_COMPLETION_EVIDENCE_INVALID".into());
        }
        Ok(())
    }
}
