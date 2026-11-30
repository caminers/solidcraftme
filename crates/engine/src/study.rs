//! Portable asynchronous study boundary. Native apps install the transport implementation.
use gendesign_contracts::{Candidate, Request, Revision};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

pub type Task = Box<dyn FnOnce() -> std::result::Result<Request, String> + Send>;
pub trait Host: Send + Sync {
    fn register_analysis_files(
        &self,
        _request: String,
        _input: String,
        _profile: String,
        _revision: Revision,
    ) -> std::result::Result<String, String> {
        Err("ANALYSIS_REGISTRATION_UNAVAILABLE".into())
    }
    fn export_analysis(
        &self,
        _selected: gendesign_contracts::analysis_selection::AnalysisSelection,
        _destination: String,
    ) -> std::result::Result<String, String> {
        Err("ANALYSIS_EXPORT_UNAVAILABLE".into())
    }
    fn inspect_analysis(
        &self,
        _selected: gendesign_contracts::analysis_selection::AnalysisSelection,
        _path: String,
        _field: Option<(String, String, u64)>,
    ) -> std::result::Result<String, String> {
        Err("ANALYSIS_INSPECTION_UNAVAILABLE".into())
    }

    fn submit(&self, task: Task) -> std::result::Result<String, String>;
    fn poll(&self, ticket: &str) -> Option<std::result::Result<Value, String>>;
    fn export(&self, _request: Request, _destination: String) -> std::result::Result<String, String> {
        Err("EXPORT_UNAVAILABLE".into())
    }
    fn export_research(&self, _project: String, _study: String, _job: String, _destination: String) -> std::result::Result<String, String> {
        Err("RESEARCH_EXPORT_UNAVAILABLE".into())
    }
    fn export_research_with_surface(
        &self,
        _project: String,
        _study: String,
        _job: String,
        _destination: String,
        _record: String,
    ) -> std::result::Result<String, String> {
        Err("RESEARCH_EXPORT_UNAVAILABLE".into())
    }
    fn submit_research_file(&self, _path: String, _project: String, _revision: String, _key: String) -> std::result::Result<String, String> {
        Err("RESEARCH_SUBMISSION_UNAVAILABLE".into())
    }
    fn derive_rectilinear_file(&self, _path: String, _project: String, _revision: String, _case: String) -> std::result::Result<String, String> {
        Err("RECTILINEAR_DERIVATION_UNAVAILABLE".into())
    }
    fn prepare_cuboid_research_file(
        &self,
        _mesh: String,
        _source: String,
        _destination: String,
        _project: String,
        _revision: String,
        _mesh_tolerance_m: Option<f64>,
        _require_rectilinear: bool,
        _require_cell_injectivity: bool,
        _include_cuboid_guard: bool,
    ) -> std::result::Result<String, String> {
        Err("CUBOID_PREPARATION_UNAVAILABLE".into())
    }
    fn prepare_research_file(
        &self,
        _source: String,
        _destination: String,
        _project: String,
        _revision: String,
        _mesh_tolerance_m: Option<f64>,
        _require_rectilinear: bool,
        _require_cell_injectivity: bool,
    ) -> std::result::Result<String, String> {
        Err("RESEARCH_PREPARATION_UNAVAILABLE".into())
    }
    fn generate_cuboid_fractions_file(
        &self,
        _path: String,
        _project: String,
        _revision: String,
        _object: u64,
        _fractions: [Vec<f64>; 3],
    ) -> std::result::Result<String, String> {
        Err("CUBOID_GENERATION_UNAVAILABLE".into())
    }
    fn inspect_support_footprint_file(
        &self,
        _path: String,
        _project: String,
        _revision: String,
        _case: String,
    ) -> std::result::Result<String, String> {
        Err("SUPPORT_FOOTPRINT_UNAVAILABLE".into())
    }
    fn generate_indexed_voxel_file(
        &self,
        _path: String,
        _project: String,
        _revision: String,
        _object: u64,
        _spacing: f64,
        _dimensions: [usize; 3],
    ) -> std::result::Result<String, String> {
        Err("VOXEL_GENERATION_UNAVAILABLE".into())
    }
    fn generate_cuboid_file(
        &self,
        _path: String,
        _project: String,
        _revision: String,
        _object: u64,
        _divisions: [usize; 3],
    ) -> std::result::Result<String, String> {
        Err("CUBOID_GENERATION_UNAVAILABLE".into())
    }
    fn screen_research_mesh(&self, _path: String, _tolerance: f64) -> std::result::Result<String, String> {
        Err("RESEARCH_MESH_SCREEN_UNAVAILABLE".into())
    }
    fn inspect_research_cuboid(&self, _path: String, _object: u64) -> std::result::Result<String, String> {
        Err("RESEARCH_INSPECTION_UNAVAILABLE".into())
    }
    fn inspect_research_summary(&self, _path: String, _case: String) -> std::result::Result<String, String> {
        Err("RESEARCH_INSPECTION_UNAVAILABLE".into())
    }
    fn inspect_research_displacement_extrema(&self, _path: String, _case: String) -> std::result::Result<String, String> {
        Err("RESEARCH_INSPECTION_UNAVAILABLE".into())
    }
    fn inspect_research_stress_extrema(&self, _path: String, _case: String) -> std::result::Result<String, String> {
        Err("RESEARCH_INSPECTION_UNAVAILABLE".into())
    }
    fn inspect_research_field(&self, _path: String, _case: String, _quantity: String, _record: u64) -> std::result::Result<String, String> {
        Err("RESEARCH_INSPECTION_UNAVAILABLE".into())
    }
}
static HOST: OnceLock<Arc<dyn Host>> = OnceLock::new();
pub fn install(host: Arc<dyn Host>) {
    let _ = HOST.set(host);
}
pub fn default_host() -> Option<Arc<dyn Host>> {
    HOST.get().cloned()
}

#[derive(Clone)]
pub struct Pending {
    pub serial: u64,
    pub operation: String,
    pub study_id: String,
    pub candidate: Option<Candidate>,
    pub expected_revision: Option<String>,
    pub readiness_generation: Option<u64>,
    pub expected_calibration: Option<Value>,
    pub expected_boundary: Option<Value>,
    pub boundary_generation: Option<u64>,
}
#[derive(Default)]
pub struct Runtime {
    pub analysis: crate::analysis_study::Runtime,
    pub serial: u64,
    pub host: Option<Arc<dyn Host>>,
    pub pending: BTreeMap<String, Pending>,
    pub revision: Option<Revision>,
    pub job: Option<String>,
    pub job_status: Option<Value>,
    pub research_job: Option<String>,
    pub research_status: Option<Value>,
    pub candidate: Option<Candidate>,
    pub candidate_revision: Option<Revision>,
    pub readiness: Option<Value>,
    pub readiness_study_id: Option<String>,
    pub readiness_generation: u64,
    pub support_footprint: Option<Value>,
    pub support_footprint_study_id: Option<String>,
    pub derived_boundary: Option<Value>,
    pub derived_boundary_study_id: Option<String>,
    pub boundary_generation: u64,
    pub surface_pair_history: Option<Value>,
    pub surface_pair_history_study_id: Option<String>,
    pub surface_pairs: Option<Value>,
    pub surface_pairs_study_id: Option<String>,
    pub captured_objects: Option<Value>,
    pub captured_objects_study_id: Option<String>,
    pub prepared_input: Option<Value>,
    pub prepared_input_study_id: Option<String>,
    pub generated_mesh: Option<Value>,
    pub generated_mesh_study_id: Option<String>,
    pub last: Value,
    /// Stage 3 generation (M4): the job being followed, its latest progress, the study's
    /// generation jobs and their outcomes (candidate and revision by job).
    pub generation_job: Option<String>,
    pub generation_progress: Option<Value>,
    pub generation_jobs: Vec<Value>,
    pub outcomes: BTreeMap<String, (Candidate, Revision)>,
    /// The panel's Generate captures first and submits when the capture arrives.
    pub generate_after_capture: bool,
}
impl Runtime {
    pub fn new() -> Self {
        Self { host: default_host(), ..Default::default() }
    }
    pub fn scratch(&self) -> Self {
        Self { host: self.host.clone(), ..Default::default() }
    }
}
pub fn fingerprint(s: &crate::Session) -> std::result::Result<String, String> {
    let mut doc = serde_json::to_value(&*s.doc).map_err(|e| e.to_string())?;
    if let Some(m) = doc.as_object_mut() {
        m.remove("gendesign_study");
        m.remove("gendesign_analysis");
    }
    Ok(gendesign_contracts::digest(&gendesign_contracts::canonical(&doc)?))
}
pub fn historical(s: &crate::Session) -> bool {
    s.study
        .candidate_revision
        .as_ref()
        .or(s.study.revision.as_ref())
        .is_some_and(|r| s.doc.gendesign_study.as_ref() != Some(&r.study) || fingerprint(s).ok().as_deref() != Some(&r.geometry_fingerprint))
}
pub fn describe(s: &crate::Session) -> Value {
    json!({"study":s.doc.gendesign_study,"revision":s.study.revision,"job_id":s.study.job,"research_job_id":s.study.research_job,"research_status":s.study.research_status,"analysis_selection":s.doc.gendesign_analysis,"analysis_status":s.study.analysis.status,"analysis_pending":s.study.analysis.pending.keys().collect::<Vec<_>>(),"analysis_outcomes":s.study.analysis.outcomes,"analysis_inspection":s.study.analysis.inspection,"candidate":s.study.candidate,"pending":s.study.pending.keys().collect::<Vec<_>>(),"historical":historical(s),"last":s.study.last,"mock_only":true,
        "generation":s.doc.gendesign_study.as_ref().and_then(|st| st.generation.as_ref()),"generation_job":s.study.generation_job,
        "generation_progress":s.study.generation_progress.as_ref().map(|p| json!({"job":p["job"],"progress":p["progress"],"previews":p["previews"].as_array().map(Vec::len)})),
        "generation_jobs":s.study.generation_jobs,"outcomes":s.study.outcomes.values().map(|(c,_)| json!({"job_id":c.job_id,"candidate_id":c.candidate_id,"generation":c.generation})).collect::<Vec<_>>()})
}
