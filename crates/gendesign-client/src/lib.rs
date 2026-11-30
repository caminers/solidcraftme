//! Native generative-design transport shared by the desktop, CLI and examples.
#![cfg(unix)]
use serde_json::Value;
use solidcraft_engine::study::{Host, Task};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    sync::{Arc, Mutex},
};

type Replies = Arc<Mutex<BTreeMap<String, Result<Value, String>>>>;
#[derive(Clone)]
struct Client {
    socket: std::path::PathBuf,
    replies: Replies,
}
impl Client {
    fn analysis_task(&self, name: &str, task: Box<dyn FnOnce() -> Result<Value, String> + Send>) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let replies = self.replies.clone();
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(task)).unwrap_or_else(|_| Err("ANALYSIS_BACKGROUND_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
}
impl Host for Client {
    fn register_analysis_files(
        &self,
        request: String,
        input: String,
        profile: String,
        revision: gendesign_contracts::Revision,
    ) -> Result<String, String> {
        let socket = self.socket.clone();
        self.analysis_task(
            "numerical-register",
            Box::new(move || {
                let command = gendesign_artifacts::analysis_client::registration(
                    std::path::Path::new(&request),
                    std::path::Path::new(&input),
                    std::path::Path::new(&profile),
                    &revision,
                )?;
                let gendesign_contracts::Request::AnalysisRegister { request, .. } = &command else {
                    return Err("ANALYSIS_REGISTRATION_INVALID".into());
                };
                let expected = request.content_sha256()?;
                let capabilities = exchange(&socket, &gendesign_contracts::Request::Capabilities {})?;
                if capabilities["protocol_version"] != gendesign_contracts::VERSION
                    || !matches!(
                        capabilities["analysis_runs"].as_str(),
                        Some("versioned_numerical_verification" | "versioned_registration_no_execution")
                    )
                {
                    return Err("SERVICE_CAPABILITIES_INCOMPATIBLE".into());
                }
                let value = exchange(&socket, &command)?;
                let (selected, _) = gendesign_contracts::analysis_selection::AnalysisSelection::from_status(
                    &value,
                    &revision.study.project_id,
                    &revision.study.study_id,
                )?;
                if selected.request_sha256 != expected {
                    return Err("ANALYSIS_REGISTRATION_REQUEST_MISMATCH".into());
                }
                Ok(value)
            }),
        )
    }
    fn export_analysis(&self, selected: gendesign_contracts::analysis_selection::AnalysisSelection, destination: String) -> Result<String, String> {
        let socket = self.socket.clone();
        self.analysis_task(
            "numerical-export",
            Box::new(move || {
                selected.validate()?;
                let mut result = gendesign_artifacts::analysis_bundle::export(
                    &selected.project_id,
                    &selected.run_id,
                    std::path::Path::new(&destination),
                    |request| {
                        let descriptor = matches!(request, gendesign_contracts::Request::AnalysisExportDescriptor { .. });
                        let value = exchange(&socket, &request)?;
                        if descriptor
                            && (value["revision"]["study"]["study_id"] != selected.study_id || value["request"]["digest"] != selected.request_sha256)
                        {
                            return Err("ANALYSIS_EXPORT_SELECTION_MISMATCH".into());
                        }
                        Ok(value)
                    },
                )?;
                selected.bind_summary(&result)?;
                result["path"] = serde_json::json!(destination);
                Ok(result)
            }),
        )
    }
    fn inspect_analysis(
        &self,
        selected: gendesign_contracts::analysis_selection::AnalysisSelection,
        path: String,
        field: Option<(String, String, u64)>,
    ) -> Result<String, String> {
        self.analysis_task(
            "numerical-inspect",
            Box::new(move || {
                selected.validate()?;
                let mut result = if let Some((case, quantity, index)) = field {
                    gendesign_artifacts::analysis_bundle::inspect_field(std::path::Path::new(&path), &case, &quantity, index)?
                } else {
                    gendesign_artifacts::analysis_bundle::inspect(std::path::Path::new(&path))?
                };
                selected.bind_summary(&result)?;
                result["path"] = serde_json::json!(path);
                Ok(result)
            }),
        )
    }

    fn export_research(&self, project: String, study: String, job: String, destination: String) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let replies = self.replies.clone();
        let socket = self.socket.clone();
        std::thread::Builder::new()
            .name("research-export".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let capabilities = exchange(&socket, &gendesign_contracts::Request::Capabilities {})?;
                    if capabilities["protocol_version"] != gendesign_contracts::VERSION
                        || capabilities["research_multi"] != "unqualified_queue_requires_opt_in_scheduler"
                    {
                        return Err("SERVICE_CAPABILITIES_INCOMPATIBLE".into());
                    }
                    let mut value = gendesign_artifacts::research_remote_export::export(
                        &project,
                        &job,
                        Some(&study),
                        std::path::Path::new(&destination),
                        |request| exchange(&socket, &request),
                    )?;
                    value["path"] = serde_json::json!(destination);
                    Ok(value)
                }))
                .unwrap_or_else(|_| Err("RESEARCH_EXPORT_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn export_research_with_surface(
        &self,
        project: String,
        study: String,
        job: String,
        destination: String,
        record: String,
    ) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let replies = self.replies.clone();
        let socket = self.socket.clone();
        std::thread::Builder::new()
            .name("research-export-surface".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let capabilities = exchange(&socket, &gendesign_contracts::Request::Capabilities {})?;
                    if capabilities["protocol_version"] != gendesign_contracts::VERSION
                        || capabilities["research_multi"] != "unqualified_queue_requires_opt_in_scheduler"
                    {
                        return Err("SERVICE_CAPABILITIES_INCOMPATIBLE".into());
                    }
                    let mut value = gendesign_artifacts::research_remote_export::export_with_surface_records(
                        &project,
                        &job,
                        Some(&study),
                        std::path::Path::new(&destination),
                        &[record],
                        |request| exchange(&socket, &request),
                    )?;
                    value["path"] = serde_json::json!(destination);
                    Ok(value)
                }))
                .unwrap_or_else(|_| Err("RESEARCH_EXPORT_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn submit_research_file(&self, path: String, project: String, revision: String, key: String) -> Result<String, String> {
        self.submit(Box::new(move || {
            let mut input = Vec::new();
            std::fs::File::open(path)
                .map_err(|e| e.to_string())?
                .take(gendesign_contracts::MAX_ARTIFACT as u64 + 1)
                .read_to_end(&mut input)
                .map_err(|e| e.to_string())?;
            if input.is_empty() || input.len() > gendesign_contracts::MAX_ARTIFACT {
                return Err("RESEARCH_INPUT_LIMIT".into());
            }
            Ok(gendesign_contracts::Request::ResearchSubmitMulti { project_id: project, revision_id: revision, idempotency_key: key, input })
        }))
    }
    fn derive_rectilinear_file(&self, path: String, project: String, revision: String, case: String) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let replies = self.replies.clone();
        let socket = self.socket.clone();
        std::thread::Builder::new()
            .name("research-rectilinear".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let capabilities = exchange(&socket, &gendesign_contracts::Request::Capabilities {})?;
                    if capabilities["protocol_version"] != gendesign_contracts::VERSION
                        || capabilities["research_rectilinear_faces"] != "cuboid_only_unqualified"
                    {
                        return Err("SERVICE_CAPABILITIES_INCOMPATIBLE".into());
                    }
                    gendesign_artifacts::research_rectilinear_client::derive(&project, &revision, &case, std::path::Path::new(&path), |request| {
                        exchange(&socket, request)
                    })
                }))
                .unwrap_or_else(|_| Err("RECTILINEAR_DERIVATION_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn prepare_cuboid_research_file(
        &self,
        mesh: String,
        source: String,
        destination: String,
        project: String,
        revision: String,
        mesh_tolerance_m: Option<f64>,
        require_rectilinear: bool,
        require_cell_injectivity: bool,
        include_cuboid_guard: bool,
    ) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let replies = self.replies.clone();
        let socket = self.socket.clone();
        std::thread::Builder::new()
            .name("research-cuboid-prepare".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let capabilities = exchange(&socket, &gendesign_contracts::Request::Capabilities {})?;
                    if capabilities["protocol_version"] != gendesign_contracts::VERSION
                        || capabilities["research_prepare_multi"] != "explicit_boundary_research_only"
                        || capabilities["research_rectilinear_faces"] != "cuboid_only_unqualified"
                    {
                        return Err("SERVICE_CAPABILITIES_INCOMPATIBLE".into());
                    }
                    let mut spec = gendesign_artifacts::research_cuboid_prepare::read_spec(std::path::Path::new(&source))?;
                    gendesign_artifacts::research_prepare_client::select_mesh_policy(&mut spec.mesh_screen_policy, mesh_tolerance_m)?;
                    gendesign_artifacts::research_prepare_client::require_rectilinear_policy(&mut spec.mesh_screen_policy, require_rectilinear)?;
                    gendesign_artifacts::research_prepare_client::require_cell_injectivity_policy(
                        &mut spec.mesh_screen_policy,
                        require_cell_injectivity,
                    )?;
                    if include_cuboid_guard {
                        spec.include_captured_cuboid_guard = true;
                    }
                    gendesign_artifacts::research_cuboid_prepare::prepare_to_file(
                        &project,
                        &revision,
                        std::path::Path::new(&mesh),
                        spec,
                        std::path::Path::new(&destination),
                        |req| exchange(&socket, req),
                    )
                }))
                .unwrap_or_else(|_| Err("CUBOID_PREPARATION_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn prepare_research_file(
        &self,
        source: String,
        destination: String,
        project: String,
        revision: String,
        mesh_tolerance_m: Option<f64>,
        require_rectilinear: bool,
        require_cell_injectivity: bool,
    ) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let replies = self.replies.clone();
        let socket = self.socket.clone();
        std::thread::Builder::new()
            .name("research-prepare".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let capabilities = exchange(&socket, &gendesign_contracts::Request::Capabilities {})?;
                    if capabilities["protocol_version"] != gendesign_contracts::VERSION
                        || capabilities["research_prepare_multi"] != "explicit_boundary_research_only"
                    {
                        return Err("SERVICE_CAPABILITIES_INCOMPATIBLE".into());
                    }
                    let mut preparation = gendesign_artifacts::research_prepare_client::read_preparation(std::path::Path::new(&source))?;
                    gendesign_artifacts::research_prepare_client::select_mesh_policy(&mut preparation.mesh_screen_policy, mesh_tolerance_m)?;
                    gendesign_artifacts::research_prepare_client::require_rectilinear_policy(
                        &mut preparation.mesh_screen_policy,
                        require_rectilinear,
                    )?;
                    gendesign_artifacts::research_prepare_client::require_cell_injectivity_policy(
                        &mut preparation.mesh_screen_policy,
                        require_cell_injectivity,
                    )?;
                    gendesign_artifacts::research_prepare_client::prepare_to_file(
                        &project,
                        &revision,
                        preparation,
                        std::path::Path::new(&destination),
                        |request| exchange(&socket, request),
                    )
                }))
                .unwrap_or_else(|_| Err("RESEARCH_PREPARATION_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn generate_indexed_voxel_file(
        &self,
        path: String,
        project: String,
        revision: String,
        object: u64,
        spacing: f64,
        dimensions: [usize; 3],
    ) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let replies = self.replies.clone();
        let socket = self.socket.clone();
        std::thread::Builder::new()
            .name("research-indexed-voxel".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let capabilities = exchange(&socket, &gendesign_contracts::Request::Capabilities {})?;
                    if capabilities["protocol_version"] != gendesign_contracts::VERSION
                        || capabilities["research_voxel_mesh_indexed"] != "heuristic_unqualified_explicit_ack"
                    {
                        return Err("SERVICE_CAPABILITIES_INCOMPATIBLE".into());
                    }
                    gendesign_artifacts::research_voxel_client::generate_to_file(
                        &project,
                        &revision,
                        object,
                        spacing,
                        Some(dimensions),
                        std::path::Path::new(&path),
                        |request| exchange(&socket, request),
                    )
                }))
                .unwrap_or_else(|_| Err("VOXEL_GENERATION_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn generate_cuboid_file(&self, path: String, project: String, revision: String, object: u64, divisions: [usize; 3]) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let replies = self.replies.clone();
        let socket = self.socket.clone();
        std::thread::Builder::new()
            .name("research-cuboid-mesh".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let capabilities = exchange(&socket, &gendesign_contracts::Request::Capabilities {})?;
                    if capabilities["protocol_version"] != gendesign_contracts::VERSION
                        || capabilities["research_cuboid_mesh"] != "unqualified_captured_tessellation_only"
                    {
                        return Err("SERVICE_CAPABILITIES_INCOMPATIBLE".into());
                    }
                    gendesign_artifacts::research_cuboid_client::generate_to_file(
                        &project,
                        &revision,
                        object,
                        divisions,
                        std::path::Path::new(&path),
                        |request| exchange(&socket, request),
                    )
                }))
                .unwrap_or_else(|_| Err("CUBOID_GENERATION_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn generate_cuboid_fractions_file(
        &self,
        path: String,
        project: String,
        revision: String,
        object: u64,
        fractions: [Vec<f64>; 3],
    ) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let replies = self.replies.clone();
        let socket = self.socket.clone();
        std::thread::Builder::new()
            .name("research-cuboid-planes".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let capabilities = exchange(&socket, &gendesign_contracts::Request::Capabilities {})?;
                    if capabilities["protocol_version"] != gendesign_contracts::VERSION
                        || capabilities["research_cuboid_mesh_fractions"] != "unqualified_captured_tessellation_only"
                    {
                        return Err("SERVICE_CAPABILITIES_INCOMPATIBLE".into());
                    }
                    gendesign_artifacts::research_cuboid_client::generate_with_fractions_to_file(
                        &project,
                        &revision,
                        object,
                        fractions,
                        std::path::Path::new(&path),
                        |request| exchange(&socket, request),
                    )
                }))
                .unwrap_or_else(|_| Err("CUBOID_GENERATION_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn inspect_support_footprint_file(&self, path: String, project: String, revision: String, case: String) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let replies = self.replies.clone();
        let socket = self.socket.clone();
        std::thread::Builder::new()
            .name("support-footprint".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let capabilities = exchange(&socket, &gendesign_contracts::Request::Capabilities {})?;
                    if capabilities["protocol_version"] != gendesign_contracts::VERSION
                        || capabilities["research_support_node_footprint"] != "planar_diagnostic_unqualified"
                    {
                        return Err("SERVICE_CAPABILITIES_INCOMPATIBLE".into());
                    }
                    gendesign_artifacts::research_support_footprint_client::inspect_preparation_file(
                        &project,
                        &revision,
                        std::path::Path::new(&path),
                        &case,
                        |request| exchange(&socket, request),
                    )
                }))
                .unwrap_or_else(|_| Err("SUPPORT_FOOTPRINT_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn screen_research_mesh(&self, path: String, tolerance: f64) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let replies = self.replies.clone();
        std::thread::Builder::new()
            .name("research-mesh-screen".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut report = gendesign_artifacts::research_mesh_screen::inspect_file(std::path::Path::new(&path), tolerance)?;
                    report["path"] = serde_json::json!(path);
                    Ok(report)
                }))
                .unwrap_or_else(|_| Err("RESEARCH_MESH_SCREEN_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn inspect_research_cuboid(&self, path: String, object: u64) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let replies = self.replies.clone();
        let key = ticket.clone();
        std::thread::Builder::new()
            .name("research-cuboid-inspection".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    gendesign_artifacts::research_inspection::cuboid_partition(std::path::Path::new(&path), object).map(|mut value| {
                        value["bundle_path"] = serde_json::json!(path);
                        value
                    })
                }))
                .unwrap_or_else(|_| Err("RESEARCH_INSPECTION_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn inspect_research_field(&self, path: String, case: String, quantity: String, record: u64) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let replies = self.replies.clone();
        let key = ticket.clone();
        std::thread::Builder::new()
            .name("research-field".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    gendesign_artifacts::research_inspection::inspect(std::path::Path::new(&path), &case, &quantity, record).map(|mut value| {
                        value["bundle_path"] = serde_json::json!(path);
                        value
                    })
                }))
                .unwrap_or_else(|_| Err("RESEARCH_INSPECTION_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn inspect_research_displacement_extrema(&self, path: String, case: String) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let replies = self.replies.clone();
        let key = ticket.clone();
        std::thread::Builder::new()
            .name("research-displacement-extrema".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    gendesign_artifacts::research_inspection::displacement_extrema(std::path::Path::new(&path), &case).map(|mut value| {
                        value["bundle_path"] = serde_json::json!(path);
                        value
                    })
                }))
                .unwrap_or_else(|_| Err("RESEARCH_INSPECTION_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn inspect_research_stress_extrema(&self, path: String, case: String) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let replies = self.replies.clone();
        let key = ticket.clone();
        std::thread::Builder::new()
            .name("research-stress-extrema".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    gendesign_artifacts::research_inspection::stress_extrema(std::path::Path::new(&path), &case).map(|mut value| {
                        value["bundle_path"] = serde_json::json!(path);
                        value
                    })
                }))
                .unwrap_or_else(|_| Err("RESEARCH_INSPECTION_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn inspect_research_summary(&self, path: String, case: String) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let replies = self.replies.clone();
        let key = ticket.clone();
        std::thread::Builder::new()
            .name("research-inspection".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    gendesign_artifacts::research_inspection::summary(std::path::Path::new(&path), &case).map(|mut value| {
                        value["bundle_path"] = serde_json::json!(path);
                        value
                    })
                }))
                .unwrap_or_else(|_| Err("RESEARCH_INSPECTION_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn submit(&self, task: Task) -> Result<String, String> {
        let ticket = gendesign_contracts::id();
        let socket = self.socket.clone();
        let replies = self.replies.clone();
        let key = ticket.clone();
        std::thread::Builder::new()
            .name("generative-study".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let capabilities = exchange(&socket, &gendesign_contracts::Request::Capabilities {})?;
                    if capabilities["protocol_version"] != gendesign_contracts::VERSION
                        || capabilities["backend"] != "stage1-mock-v1"
                        || !capabilities["generation_available"].is_boolean()
                    {
                        return Err("SERVICE_CAPABILITIES_INCOMPATIBLE".into());
                    }
                    let req = task()?;
                    exchange(&socket, &req)
                }))
                .unwrap_or_else(|_| Err("CAPTURE_TASK_FAILED".into()));
                if let Ok(mut map) = replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn export(&self, request: gendesign_contracts::Request, destination: String) -> Result<String, String> {
        let reply = self.submit(Box::new(move || Ok(request)))?;
        let ticket = gendesign_contracts::id();
        let key = ticket.clone();
        let client = self.clone();
        std::thread::Builder::new()
            .name("generative-export".into())
            .spawn(move || {
                let started = std::time::Instant::now();
                let result = loop {
                    if let Some(result) = client.poll(&reply) {
                        break result.and_then(|bundle| {
                            let candidate = bundle["candidate"]["candidate_id"].clone();
                            gendesign_artifacts::write_bundle(std::path::Path::new(&destination), bundle)?;
                            Ok(serde_json::json!({"path":destination,"candidate_id":candidate}))
                        });
                    }
                    if started.elapsed() > std::time::Duration::from_secs(35) {
                        break Err("EXPORT_TIMEOUT".into());
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                };
                if let Ok(mut map) = client.replies.lock() {
                    map.insert(key, result);
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(ticket)
    }
    fn poll(&self, ticket: &str) -> Option<Result<Value, String>> {
        self.replies.lock().ok()?.remove(ticket)
    }
}
pub fn install() {
    if let Some(socket) = std::env::var_os("GENDESIGN_SOCKET") {
        solidcraft_engine::study::install(Arc::new(Client { socket: socket.into(), replies: Default::default() }));
    }
}

fn exchange(socket: &std::path::Path, request: &gendesign_contracts::Request) -> Result<Value, String> {
    let mut stream = std::os::unix::net::UnixStream::connect(socket).map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(gendesign_artifacts::research_prepare_client::response_timeout(request))).map_err(|e| e.to_string())?;
    stream.set_write_timeout(Some(std::time::Duration::from_secs(30))).map_err(|e| e.to_string())?;
    let mut bytes = gendesign_contracts::canonical(request)?;
    if bytes.len() > gendesign_contracts::MAX_REQUEST {
        return Err("REQUEST_LIMIT".into());
    }
    bytes.push(b'\n');
    stream.write_all(&bytes).map_err(|e| e.to_string())?;
    let mut answer = Vec::new();
    BufReader::new(stream).take(gendesign_contracts::MAX_REQUEST as u64 + 1).read_until(b'\n', &mut answer).map_err(|e| e.to_string())?;
    if answer.len() > gendesign_contracts::MAX_REQUEST {
        return Err("REPLY_LIMIT".into());
    }
    serde_json::from_slice::<gendesign_contracts::Reply>(&answer).map_err(|e| e.to_string())?.into_result()
}
