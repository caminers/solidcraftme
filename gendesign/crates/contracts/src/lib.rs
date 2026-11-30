//! Portable Stage 1 study and service contracts. No filesystem, database, or UI dependencies.
#![forbid(unsafe_code)]

pub mod analysis_bundle;
pub mod analysis_contract;
pub mod analysis_execution;
pub mod analysis_selection;
pub mod calibration;
pub mod field;
pub mod generation;
pub mod material_evidence;
pub mod research_boundary;
pub mod research_cuboid_guard;
pub mod research_mesh_policy;
pub mod resource_observation;
pub mod three_mf_package;
pub mod worker_observation;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const VERSION: u32 = 1;
pub const HOST_COMMIT: &str = "7591b9ff4822093d2040529072602266506ccfd0";
pub const MAX_ARTIFACT: usize = 32 * 1024 * 1024;
/// Separate cap for versioned numerical-analysis artifacts (request inputs, native
/// geometry/boundary evidence, worker mesh/field outputs and analysis bundle blobs).
/// Captures, candidates, research jobs and service downloads keep `MAX_ARTIFACT`.
pub const MAX_ANALYSIS_ARTIFACT: usize = 256 * 1024 * 1024;
pub const MAX_REQUEST: usize = 256 * 1024 * 1024;

pub fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn valid_id(s: &str) -> bool {
    uuid::Uuid::parse_str(s).is_ok_and(|v| v.to_string() == s)
}
pub fn valid_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Sorted JSON object keys and normalized finite numeric zero; array ordering is meaningful.
pub fn canonical<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    fn normalize(v: &mut Value) {
        match v {
            Value::Number(n) if n.as_f64() == Some(0.0) => *v = Value::from(0),
            Value::Array(a) => a.iter_mut().for_each(normalize),
            Value::Object(m) => {
                m.values_mut().for_each(normalize);
                m.sort_keys();
            }
            _ => {}
        }
    }
    let mut value = serde_json::to_value(value).map_err(|e| e.to_string())?;
    normalize(&mut value);
    serde_json::to_vec(&value).map_err(|e| e.to_string())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub name: String,
    pub body: String,
    pub face: String,
    pub role: RegionRole,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RegionRole {
    Preserve,
    Load,
    Support,
    Obstacle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LoadCase {
    pub name: String,
    pub region: String,
    pub force_n: [f64; 3],
    pub fixed_dofs: [bool; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Study {
    pub schema_version: u32,
    pub project_id: String,
    pub study_id: String,
    pub title: String,
    pub regions: Vec<Region>,
    pub load_cases: Vec<LoadCase>,
    /// Namespaced, versioned printer/material/slicer data. Stage 1 claims no calibration.
    pub process_profile: Value,
    pub material_card: Option<Value>,
    pub objective: Objective,
    pub service_temperature_k: f64,
    pub load_duration_s: f64,
    /// Build frame columns in the part frame; right-handed orthonormal rotation.
    pub build_rotation: [[f64; 3]; 3],
    /// Stage 3 generation setup (M4 panel); absent on earlier studies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation: Option<generation::GenerationSetup>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Objective {
    pub kind: String,
    pub material_fraction: f64,
}

impl Study {
    /// Stronger admission for newly captured or analyzed studies. Historical
    /// bundle readers retain `validate` for compatibility, but ambiguous names
    /// must never be used to create new analysis evidence.
    pub fn validate_for_capture(&self) -> Result<(), String> {
        self.validate()?;
        let mut names = std::collections::BTreeSet::new();
        if self.load_cases.iter().any(|case| !names.insert(&case.name)) {
            return Err("LOAD_CASE_NAME_AMBIGUOUS".into());
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != VERSION {
            return Err("SCHEMA_UNSUPPORTED".into());
        }
        if !valid_id(&self.project_id) || !valid_id(&self.study_id) {
            return Err("INVALID_ID".into());
        }
        if self.title.trim().is_empty()
            || self.title.len() > 256
            || self.title.chars().any(char::is_control)
        {
            return Err("INVALID_TITLE".into());
        }
        if self.regions.len() > 128 || self.load_cases.len() > 64 {
            return Err("INPUT_LIMIT".into());
        }
        let mut names = std::collections::BTreeSet::new();
        for r in &self.regions {
            if r.name.is_empty()
                || r.name.len() > 128
                || r.body.is_empty()
                || r.body.len() > 256
                || r.face.is_empty()
                || r.face.len() > 2048
                || !names.insert(&r.name)
            {
                return Err("REGION_INVALID".into());
            }
        }
        for l in &self.load_cases {
            if l.name.is_empty()
                || l.name.len() > 128
                || !names.contains(&l.region)
                || !l.force_n.iter().all(|v| v.is_finite() && v.abs() <= 1e12)
            {
                return Err("LOAD_INVALID".into());
            }
        }
        if !self.process_profile.is_object() || canonical(&self.process_profile)?.len() > 65536 {
            return Err("PROFILE_INVALID".into());
        }
        if self.material_card.as_ref().is_some_and(|v| !v.is_object()) {
            return Err("MATERIAL_INVALID".into());
        }
        if self.objective.kind != "minimum_compliance"
            || !(0.0..=1.0).contains(&self.objective.material_fraction)
            || self.objective.material_fraction == 0.0
        {
            return Err("OBJECTIVE_UNSUPPORTED".into());
        }
        if !self.service_temperature_k.is_finite()
            || !(1.0..=2000.0).contains(&self.service_temperature_k)
            || !self.load_duration_s.is_finite()
            || self.load_duration_s < 0.0
        {
            return Err("SERVICE_ENVELOPE_INVALID".into());
        }
        let r = self.build_rotation;
        for i in 0..3 {
            for j in 0..3 {
                let dot: f64 = (0..3).map(|k| r[k][i] * r[k][j]).sum();
                if !dot.is_finite() || (dot - if i == j { 1.0 } else { 0.0 }).abs() > 1e-8 {
                    return Err("FRAME_INVALID".into());
                }
            }
        }
        let det = r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1])
            - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
            + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0]);
        if (det - 1.0).abs() > 1e-8 {
            return Err("FRAME_LEFT_HANDED".into());
        }
        if let Some(g) = &self.generation {
            g.validate()?;
        }
        if canonical(self)?.len() > 256 * 1024 {
            return Err("INPUT_LIMIT".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Upload {
    pub media_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Capture {
    pub study: Study,
    pub host_commit: String,
    pub source: Upload,
    pub surface: Upload,
    pub face_map: Value,
    pub geometry_fingerprint: String,
    pub source_units: String,
    pub source_to_analysis_scale: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub digest: String,
    pub role: String,
    pub media_type: String,
    pub bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Revision {
    pub schema_version: u32,
    pub revision_id: String,
    pub study: Study,
    pub host_commit: String,
    pub source: Artifact,
    pub surface: Artifact,
    pub face_map: Artifact,
    pub geometry_fingerprint: String,
    pub source_units: String,
    pub source_to_analysis_scale: f64,
    pub analysis_units: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub numerical: String,
    pub manufacturing: String,
    pub calibration: String,
    pub physical: String,
    pub description: String,
}
impl Default for Evidence {
    fn default() -> Self {
        Self {
            numerical: "not_run".into(),
            manufacturing: "not_run".into(),
            calibration: "provisional".into(),
            physical: "not_run".into(),
            description:
                "Stage 1 mock: unchanged captured geometry; no generation or performance prediction"
                    .into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Candidate {
    pub schema_version: u32,
    pub candidate_id: String,
    pub job_id: String,
    pub revision_id: String,
    pub attempt_generation: u64,
    pub geometry: Artifact,
    pub profile_digest: String,
    pub build_rotation: [[f64; 3]; 3],
    pub evidence: Evidence,
    /// Present on Stage 3 generation candidates (M4); absent on Stage 1 mocks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation: Option<generation::GenerationOutcome>,
}

/// Explicit part-frame Hex8 mesh for experimental boundary derivation.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResearchHexMesh {
    pub nodes_m: Vec<[f64; 3]>,
    pub cells: Vec<[usize; 8]>,
}

/// Strict, non-admitting support-footprint diagnostic input.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResearchSupportFootprintRequest {
    pub schema_version: u32,
    pub mesh: ResearchHexMesh,
    pub mesh_faces: Vec<[usize; 4]>,
    pub support_case_name: String,
    pub surface_weld_tolerance_m: f64,
    pub plane_origin_m: [f64; 3],
    pub plane_u: [f64; 3],
    pub plane_v: [f64; 3],
    pub plane_tolerance_m: f64,
}

/// Shared-mesh research preparation; load and support omit their mesh fields.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResearchPreparation {
    pub schema_version: u32,
    pub mesh: ResearchHexMesh,
    pub material: Value,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::research_mesh_policy::deserialize_present"
    )]
    #[schemars(with = "crate::research_mesh_policy::ResearchMeshScreenPolicy")]
    pub mesh_screen_policy: Option<crate::research_mesh_policy::ResearchMeshScreenPolicy>,
    pub cases: Vec<ResearchPreparationCase>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResearchPreparationCase {
    pub name: String,
    pub load: Value,
    pub support: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    Capabilities {},
    Capture {
        capture: Box<Capture>,
    },
    Revisions {
        project_id: String,
        study_id: String,
    },
    Preflight {
        project_id: String,
        revision_id: String,
    },
    /// Preliminary Stage 2 inspection. Does not submit or authorize analysis.
    AnalysisPreflight {
        project_id: String,
        revision_id: String,
        /// Material axes as columns in the part frame, supplied explicitly.
        material_to_part: [[f64; 3]; 3],
    },
    /// Read-only exact input/profile binding. Does not submit or admit analysis.
    AnalysisCheckInputs {
        project_id: String,
        request: Box<analysis_contract::AnalysisRequest>,
        input: Vec<u8>,
        material_profile: Vec<u8>,
    },
    /// Persist a numerical request/run; execution requires an explicitly configured trusted runtime.
    AnalysisRegister {
        project_id: String,
        request: Box<analysis_contract::AnalysisRequest>,
        input: Vec<u8>,
        material_profile: Vec<u8>,
    },
    AnalysisStatus {
        project_id: String,
        run_id: String,
    },
    /// Pin a completed numerical run and its complete project-owned artifact closure.
    AnalysisExportDescriptor {
        project_id: String,
        run_id: String,
    },
    AnalysisCancel {
        project_id: String,
        run_id: String,
        expected_generation: u64,
    },
    AnalysisRetry {
        project_id: String,
        run_id: String,
        expected_generation: u64,
    },
    /// Explicit bounded surface-pair research diagnostic; does not admit analysis.
    ResearchSurfacePairs {
        project_id: String,
        revision_id: String,
        object_id: u64,
        work_budget: u64,
    },
    /// List bounded project/revision-scoped retained surface diagnostics.
    ResearchSurfacePairsHistory {
        project_id: String,
        revision_id: String,
    },
    /// Screen a caller-claimed envelope against a recorded dataset; never admits analysis.
    AnalysisCalibrationPreflight {
        project_id: String,
        revision_id: String,
        dataset_id: String,
        material_to_part: [[f64; 3]; 3],
        claimed_envelope: calibration::ClaimedCalibrationEnvelope,
    },
    /// Record raw calibration data without claiming physical validation.
    CalibrationRegister {
        project_id: String,
        revision_id: String,
        dataset: Box<calibration::CalibrationDataset>,
        /// Raw measurement and optional supporting-document bytes keyed by SHA-256.
        raw: std::collections::BTreeMap<String, Vec<u8>>,
    },
    /// Read a project-owned, unverified calibration record.
    CalibrationRecord {
        project_id: String,
        dataset_id: String,
    },
    /// Retrieve the unverified record and its captured revision for portable export.
    CalibrationExportDescriptor {
        project_id: String,
        dataset_id: String,
    },
    /// Derive one captured cuboid boundary; never submits or admits analysis.
    ResearchRectilinearFaces {
        project_id: String,
        revision_id: String,
        case_name: String,
        mesh: Box<ResearchHexMesh>,
    },
    /// List exact object bindings in a project-owned capture; never admits analysis.
    ResearchCapturedObjects {
        project_id: String,
        revision_id: String,
    },
    /// Generate a research mesh only for a captured cuboid; never admits analysis.
    ResearchCuboidMesh {
        project_id: String,
        revision_id: String,
        object_id: u64,
        divisions: [usize; 3],
    },
    /// Generate a research cuboid mesh from explicit normalized axis planes.
    ResearchCuboidMeshWithFractions {
        project_id: String,
        revision_id: String,
        object_id: u64,
        fractions: [Vec<f64>; 3],
    },
    /// Approximate a captured surface with bounded center-classified voxels.
    ResearchVoxelMesh {
        project_id: String,
        revision_id: String,
        object_id: u64,
        max_spacing_m: f64,
        experimental_unqualified: bool,
    },
    /// Heuristic indexed voxel research, requiring explicit acknowledgement.
    ResearchVoxelMeshIndexed {
        project_id: String,
        revision_id: String,
        object_id: u64,
        max_spacing_m: f64,
        experimental_unqualified: bool,
        heuristic_index_acknowledged: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        grid_dimensions: Option<[usize; 3]>,
    },
    /// Diagnose candidate support nodes without applying a support policy.
    ResearchSupportNodeFootprint {
        project_id: String,
        revision_id: String,
        support_request: Box<ResearchSupportFootprintRequest>,
    },
    /// Prepare replayable unqualified input; does not submit a job.
    ResearchPrepareMulti {
        project_id: String,
        revision_id: String,
        preparation: Box<ResearchPreparation>,
    },
    /// Submit a frozen, explicitly unqualified multi-case research input.
    ResearchSubmitMulti {
        project_id: String,
        revision_id: String,
        idempotency_key: String,
        input: Vec<u8>,
    },
    ResearchExportDescriptor {
        project_id: String,
        job_id: String,
    },
    ResearchStatus {
        project_id: String,
        job_id: String,
    },
    /// Screen the immutable research job mesh; diagnostic only, no admission.
    ResearchScreenJobMesh {
        project_id: String,
        job_id: String,
        tolerance_m: f64,
    },
    ResearchCancel {
        project_id: String,
        job_id: String,
    },
    ResearchRetry {
        project_id: String,
        job_id: String,
    },
    Submit {
        project_id: String,
        revision_id: String,
        idempotency_key: String,
        delay_ms: u64,
    },
    /// Queue a Stage 3 generation run of a captured revision. Status, Jobs,
    /// Events, Cancel, Results and Export apply to it like any job.
    GenerationSubmit {
        project_id: String,
        revision_id: String,
        idempotency_key: String,
        request: Box<generation::GenerationRequest>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limits: Option<generation::GenerationLimits>,
    },
    /// Latest optimizer progress of a generation job (history rows, previews).
    GenerationProgress {
        project_id: String,
        job_id: String,
    },
    /// Requeue a cancelled, interrupted or failed generation job so it
    /// continues from its last checkpoint when the identities still match.
    GenerationResume {
        project_id: String,
        job_id: String,
    },
    Status {
        project_id: String,
        job_id: String,
    },
    Jobs {
        project_id: String,
        study_id: String,
    },
    Cancel {
        project_id: String,
        job_id: String,
    },
    Retry {
        project_id: String,
        job_id: String,
    },
    Events {
        project_id: String,
        job_id: String,
        after: u64,
    },
    Results {
        project_id: String,
        job_id: String,
    },
    Export {
        project_id: String,
        candidate_id: String,
    },
    Artifact {
        project_id: String,
        digest: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub ok: bool,
    pub result: Value,
    pub error: Option<String>,
}
impl Reply {
    pub fn from_result(result: Result<Value, String>) -> Self {
        match result {
            Ok(result) => Self {
                ok: true,
                result,
                error: None,
            },
            Err(error) => Self {
                ok: false,
                result: Value::Null,
                error: Some(error),
            },
        }
    }
    pub fn into_result(self) -> Result<Value, String> {
        if self.ok {
            Ok(self.result)
        } else {
            Err(self.error.unwrap_or_else(|| "SERVICE_ERROR".into()))
        }
    }
}

pub fn schemas() -> Value {
    let mut calibration_v2 =
        serde_json::json!(schemars::schema_for!(calibration::CalibrationDataset));
    calibration_v2["title"] = serde_json::json!("CalibrationDatasetV2");
    calibration_v2["description"] = serde_json::json!(
        "Version 2 calibration dataset; runtime validation is required for limits, identity and evidence checks."
    );
    calibration_v2["properties"]["schema_version"]["const"] = serde_json::json!(2);
    let documents = &mut calibration_v2["properties"]["supporting_documents"];
    documents["description"] = serde_json::json!(
        "Optional intake mapping and unverified reference provenance. Runtime checks enforce unique roles and content identities."
    );
    documents["maxItems"] = serde_json::json!(3);
    documents["items"]["properties"] = serde_json::json!({"role":{"enum":["specimen_metadata_csv","specimen_label_mapping","reference_provenance_json"]}});
    documents["items"]["allOf"] = serde_json::json!([
        {"if":{"properties":{"role":{"const":"specimen_metadata_csv"}},"required":["role"]},"then":{"properties":{"media_type":{"const":"text/csv"}}}},
        {"if":{"properties":{"role":{"const":"specimen_label_mapping"}},"required":["role"]},"then":{"properties":{"media_type":{"const":"application/json"}}}},
        {"if":{"properties":{"role":{"const":"reference_provenance_json"}},"required":["role"]},"then":{"properties":{"media_type":{"const":"application/json"}}}}
    ]);
    let mut calibration_v3 = calibration_v2.clone();
    calibration_v3["title"] = serde_json::json!("CalibrationDatasetV3");
    calibration_v3["description"] = serde_json::json!(
        "Version 3 adds caller-declared additional specimen streams. Runtime validation and independent review remain required."
    );
    calibration_v3["properties"]["schema_version"]["const"] = serde_json::json!(3);
    calibration_v3["properties"]["additional_streams"]["maxItems"] = serde_json::json!(512);
    if let Some(properties) = calibration_v2["properties"].as_object_mut() {
        properties.remove("additional_streams");
    }
    if let Some(defs) = calibration_v2["$defs"].as_object_mut() {
        defs.remove("CalibrationStream");
    }
    let mut request_schema = serde_json::json!(schemars::schema_for!(Request));
    // Preserve the stricter nullable-condition and engineering-purpose rules
    // when the analysis contract is nested in the service protocol schema.
    let mut analysis_request_schema = analysis_contract::schemas()["analysis_request"].clone();
    if let Some(definitions) = analysis_request_schema["$defs"].as_object() {
        for (name, definition) in definitions {
            if name != "Artifact" {
                request_schema["$defs"][name] = definition.clone();
            }
        }
    }
    if let Some(object) = analysis_request_schema.as_object_mut() {
        object.remove("$defs");
        object.remove("$schema");
    }
    request_schema["$defs"]["AnalysisRequest"] = analysis_request_schema;
    request_schema["$defs"]["ResearchMeshScreenPolicy"]["properties"]["schema_version"]["const"] =
        serde_json::json!(1);
    request_schema["$defs"]["ResearchMeshScreenPolicy"]["properties"]["near_node_tolerance_m"]["exclusiveMinimum"] =
        serde_json::json!(0);
    let mut schemas = serde_json::json!({"study":schemars::schema_for!(Study),"capture":schemars::schema_for!(Capture),"revision":schemars::schema_for!(Revision),"candidate":schemars::schema_for!(Candidate),"generation_request":schemars::schema_for!(generation::GenerationRequest),"request":request_schema,"reply":schemars::schema_for!(Reply),"calibration_specimen":schemars::schema_for!(calibration::CalibrationSpecimen),"calibration_dataset":schemars::schema_for!(calibration::CalibrationDataset),"calibration_dataset_v2":calibration_v2,"calibration_dataset_v3":calibration_v3,"material_evidence_draft":schemars::schema_for!(material_evidence::MaterialEvidenceDraft),"field_manifest":schemars::schema_for!(field::FieldManifest)});
    if let (Some(base), Some(analysis)) = (
        schemas.as_object_mut(),
        analysis_contract::schemas().as_object(),
    ) {
        base.extend(analysis.clone());
    }
    schemas
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    #[test]
    fn canonical_order_and_zero() {
        assert_eq!(
            canonical(&serde_json::json!({"z": -0.0,"a":1})).unwrap(),
            br#"{"a":1,"z":0}"#
        );
    }
    #[test]
    fn canonical_numbers_round_trip_without_precision_loss() {
        for value in [1.2345678901234567, 1.0e-30, f64::MIN_POSITIVE, f64::MAX] {
            let bytes = canonical(&serde_json::json!({"value":value})).unwrap();
            let decoded: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(
                decoded["value"].as_f64().unwrap().to_bits(),
                value.to_bits()
            );
        }
    }
    #[test]
    fn rejects_unknown_and_future_protocol() {
        assert!(
            serde_json::from_value::<Request>(serde_json::json!({"op":"capabilities","extra":1}))
                .is_err()
        );
        assert!(serde_json::from_value::<Request>(serde_json::json!({"op":"future"})).is_err());
    }
}
