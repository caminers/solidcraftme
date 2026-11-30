//! Versioned direct-child Hex8 worker. No engineering admission is granted.
use crate::{
    fem::{ElasticCase, solve_block_with},
    field_output,
    multicase::HexStudy,
    worker_input::read_file_no_symlink,
};
use gendesign_contracts::{
    Artifact, MAX_ANALYSIS_ARTIFACT, MAX_ARTIFACT, Revision,
    analysis_contract::{
        AnalysisCaseManifest, AnalysisPurpose, AnalysisRequest, AnalysisWorkOrder,
        AnalysisWorkerCase, AnalysisWorkerOutput, NativeInputBinding, parse_artifact,
        parse_request, parse_revision,
    },
    canonical, digest,
};
use std::{fs, io::Write, path::Path};

/// Explicit supervisor handshake; standalone execution keeps its existing path.
pub fn await_supervisor(input_dir: &Path) -> Result<(), String> {
    match std::env::var("GENDESIGN_ANALYSIS_STARTUP_HANDSHAKE") {
        Err(std::env::VarError::NotPresent) => return Ok(()),
        Ok(value) if value == "1" => {}
        _ => return Err("ANALYSIS_HANDSHAKE_INVALID".into()),
    }
    let parent = input_dir
        .parent()
        .ok_or("ANALYSIS_HANDSHAKE_DIRECTORY_INVALID")?;
    write_new(
        &parent.join("worker.ready"),
        &canonical(&serde_json::json!({"schema_version":1,"pid":std::process::id()}))?,
    )?;
    let started = std::time::Instant::now();
    loop {
        if parent.join("worker.ack").exists() {
            let bytes = read_file_no_symlink(
                &parent.join("worker.ack"),
                64,
                "ANALYSIS_HANDSHAKE_ACK_INVALID",
            )?;
            if bytes != b"continue\n" {
                return Err("ANALYSIS_HANDSHAKE_ACK_INVALID".into());
            }
            return Ok(());
        }
        if started.elapsed() > std::time::Duration::from_secs(10) {
            return Err("ANALYSIS_HANDSHAKE_TIMEOUT".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

pub fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string())
}
pub fn parse_document<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
    role: &str,
) -> Result<T, String> {
    parse_artifact(
        &Artifact {
            digest: digest(bytes),
            bytes: bytes.len() as u64,
            role: role.into(),
            media_type: "application/json".into(),
        },
        bytes,
        role,
    )
}
pub struct WorkerInputs {
    pub order: AnalysisWorkOrder,
    pub order_bytes: Vec<u8>,
    pub request: AnalysisRequest,
    pub revision: Revision,
    pub input: Vec<u8>,
    pub profile: Vec<u8>,
}
pub fn read_inputs(dir: &Path) -> Result<WorkerInputs, String> {
    if !fs::symlink_metadata(dir)
        .map_err(|e| e.to_string())?
        .is_dir()
    {
        return Err("ANALYSIS_INPUT_DIRECTORY_INVALID".into());
    }
    let read = |name: &str, limit: u64| {
        read_file_no_symlink(&dir.join(name), limit, "ANALYSIS_WORKER_INPUT_READ_FAILED")
    };
    let work_bytes = read("work-order.json", 262144)?;
    let order: AnalysisWorkOrder = parse_document(&work_bytes, "analysis_work_order")?;
    let request = parse_request(&read("request.json", 262144)?)?;
    order.bind_request(&request)?;
    if request.purpose != AnalysisPurpose::NumericalVerification {
        return Err("ANALYSIS_WORKER_ENGINEERING_ADMISSION_UNAVAILABLE".into());
    }
    let revision = parse_revision(&read("revision.json", MAX_ARTIFACT as u64)?)?;
    let input = read("input.json", request.input.bytes)?;
    let profile = read("material-profile.json", request.material_profile.bytes)?;
    crate::request_binding::inspect(&request, &revision, &input, &profile)?;
    if crate::request_binding::needs_native_evidence(&request) {
        let source = read(
            "source-cad.json",
            (8 * 1024 * 1024).min(revision.source.bytes),
        )?;
        let face_map = read("face-map.json", (1024 * 1024).min(revision.face_map.bytes))?;
        let native = crate::request_binding::native_evidence(
            &request, &revision, &input, &source, &face_map,
        )?
        .ok_or("ANALYSIS_NATIVE_EVIDENCE_MISSING")?;
        if read("geometry-evidence.json", MAX_ANALYSIS_ARTIFACT as u64)? != native.geometry_bytes
            || read("boundary-evidence.json", MAX_ANALYSIS_ARTIFACT as u64)?
                != native.boundary_bytes
        {
            return Err("ANALYSIS_NATIVE_EVIDENCE_BYTES_MISMATCH".into());
        }
    }
    Ok(WorkerInputs {
        order,
        order_bytes: work_bytes,
        request,
        revision,
        input,
        profile,
    })
}
pub fn run(input_dir: &Path, output_dir: &Path) -> Result<(), String> {
    let WorkerInputs {
        order,
        order_bytes,
        request,
        revision,
        input,
        ..
    } = read_inputs(input_dir)?;
    let study: HexStudy = parse_artifact(&request.input, &input, "analysis_input")?;
    let limits = crate::request_binding::block_limits(&request);
    fs::create_dir(output_dir).map_err(|e| format!("ANALYSIS_WORKER_DESTINATION: {e}"))?;
    let mut cases = Vec::new();
    for (index, case) in study.cases.iter().enumerate() {
        let directory = format!("case-{index:04}");
        let path = output_dir.join(&directory);
        fs::create_dir(&path).map_err(|e| e.to_string())?;
        let explicit = ElasticCase {
            mesh: study.mesh.clone(),
            material: study.material.clone(),
            constraints: case.constraints.clone(),
            forces: case.forces.clone(),
        };
        if std::env::var("GENDESIGN_ANALYSIS_STARTUP_HANDSHAKE").as_deref() == Ok("1") {
            let parent = input_dir
                .parent()
                .ok_or("ANALYSIS_HANDSHAKE_DIRECTORY_INVALID")?;
            write_new(
                &parent.join(format!("worker.case-{index:04}.json")),
                &canonical(
                    &serde_json::json!({"schema_version":1,"run_id":order.run_id,"generation":order.generation,"case_name":case.name,"phase":"entering_solve_block"}),
                )?,
            )?;
        }
        let solved = solve_block_with(&explicit, limits)?;
        let fields = field_output::write_solution_limited(
            &path,
            &explicit,
            &solved,
            &case.name,
            MAX_ANALYSIS_ARTIFACT,
        )?;
        if fields.mesh_sha256 != request.mesh_sha256 {
            return Err("ANALYSIS_WORKER_MESH_MISMATCH".into());
        }
        let manifest = AnalysisCaseManifest {
            schema_version: 1,
            case_name: case.name.clone(),
            mesh_sha256: fields.mesh_sha256,
            ordering_sha256: fields.ordering_sha256,
            summary_sha256: fields.summary_sha256,
            chunked_fields: serde_json::from_value(fields.chunked_fields)
                .map_err(|e| e.to_string())?,
        };
        let bytes = canonical(&manifest)?;
        write_new(&path.join("manifest.json"), &bytes)?;
        fs::File::open(&path)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        cases.push(AnalysisWorkerCase {
            name: case.name.clone(),
            directory,
            manifest_sha256: digest(&bytes),
        });
    }
    let output = AnalysisWorkerOutput {
        schema_version: 1,
        work_order_sha256: digest(&order_bytes),
        run_id: order.run_id,
        generation: order.generation,
        request_sha256: order.request_sha256,
        cases,
        native_input_binding: NativeInputBinding::expected(&request, &revision)?,
    };
    write_new(&output_dir.join(".manifest.pending"), &canonical(&output)?)?;
    fs::hard_link(
        output_dir.join(".manifest.pending"),
        output_dir.join("manifest.json"),
    )
    .map_err(|e| e.to_string())?;
    fs::remove_file(output_dir.join(".manifest.pending")).map_err(|e| e.to_string())?;
    fs::File::open(output_dir)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())
}
