//! Actual local source-bound native registration, supervised worker and offline export.
//!
//! Arguments: capture_directory profile prepare_executable worker launcher
//! new_output_directory [level [virtual_GiB [service_root [method
//! [cpu_seconds [wall_ms [file_bytes [virtual_bytes [observation_timeout_s]]]]]]]]]
//!
//! The five trailing worker/observation overrides are optional; `-` keeps the
//! default. Without them the behaviour is unchanged: `AnalysisLimits::default()`,
//! or 300 CPU s / 600000 wall ms / 64 MiB files / virtual_GiB when virtual_GiB is
//! given, and a 900 s observation timeout. `virtual_bytes` overrides virtual_GiB.
use gendesign_contracts::{
    Capture, Request, Revision, Upload,
    analysis_contract::{AnalysisRequest, parse_request, parse_revision},
    canonical, digest, id,
};
use gendesign_service::{AnalysisLimits, Service};
use std::{
    env, fs,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};
fn read(p: &Path) -> Result<Vec<u8>, String> {
    fs::read(p).map_err(|e| e.to_string())
}
/// Optional numeric override; absent or `-` keeps the default.
fn optional(a: &[String], index: usize) -> Result<Option<u64>, String> {
    match a.get(index).map(String::as_str) {
        None | Some("-") => Ok(None),
        Some(value) => value
            .parse::<u64>()
            .map(Some)
            .map_err(|e| format!("argument {}: {e}", index + 1)),
    }
}
fn run() -> Result<(), String> {
    let a: Vec<_> = env::args().skip(1).collect();
    if !(6..=15).contains(&a.len()) {
        return Err("capture_directory profile prepare_executable worker launcher new_output_directory required".into());
    }
    let captured = Path::new(&a[0]);
    let out = Path::new(&a[5]);
    fs::create_dir(out).map_err(|e| e.to_string())?;
    let original = parse_revision(&read(&captured.join("revision.json"))?)?;
    let source = captured.join("blobs").join(&original.source.digest);
    let map = captured.join("blobs").join(&original.face_map.digest);
    let service_root = a
        .get(8)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| out.join("service"));
    let service = Service::open(&service_root)?;
    let mut listed = service.handle(Request::Revisions {
        project_id: original.study.project_id.clone(),
        study_id: original.study.study_id.clone(),
    })?;
    if listed["revisions"]
        .as_array()
        .ok_or("revision list missing")?
        .is_empty()
    {
        service.handle(Request::Capture {
            capture: Box::new(Capture {
                study: original.study.clone(),
                host_commit: original.host_commit.clone(),
                source: Upload {
                    media_type: original.source.media_type.clone(),
                    bytes: read(&source)?,
                },
                surface: Upload {
                    media_type: original.surface.media_type.clone(),
                    bytes: read(&captured.join("blobs").join(&original.surface.digest))?,
                },
                face_map: serde_json::from_slice(&read(&map)?).map_err(|e| e.to_string())?,
                geometry_fingerprint: original.geometry_fingerprint.clone(),
                source_units: original.source_units.clone(),
                source_to_analysis_scale: original.source_to_analysis_scale,
            }),
        })?;
        listed = service.handle(Request::Revisions {
            project_id: original.study.project_id.clone(),
            study_id: original.study.study_id.clone(),
        })?;
    }
    if listed["revisions"]
        .as_array()
        .ok_or("revision list missing")?
        .len()
        != 1
    {
        return Err("native lifecycle revision ambiguous".into());
    }
    let revision: Revision =
        serde_json::from_value(listed["revisions"][0].clone()).map_err(|e| e.to_string())?;
    if revision.source.digest != original.source.digest
        || revision.face_map.digest != original.face_map.digest
        || revision.geometry_fingerprint != original.geometry_fingerprint
        || canonical(&revision.study)? != canonical(&original.study)?
    {
        return Err("native lifecycle fixed revision mismatch".into());
    }
    let revision_path = out.join("revision.json");
    fs::write(&revision_path, canonical(&revision)?).map_err(|e| e.to_string())?;
    let prepared = out.join("prepared");
    let mut preparation = Command::new(&a[2]);
    preparation
        .arg(&revision_path)
        .arg(&source)
        .arg(&map)
        .arg(&a[1])
        .arg(&prepared)
        .arg("load")
        .arg("support");
    if let Some(level) = a.get(6) {
        preparation.arg(level);
    }
    if let Some(method) = a.get(9) {
        preparation.arg(method);
    }
    let prepare = preparation.output().map_err(|e| e.to_string())?;
    if !prepare.status.success() {
        return Err(String::from_utf8_lossy(&prepare.stderr).into_owned());
    }
    let request = parse_request(&read(&prepared.join("request.json"))?)?;
    let input = read(&prepared.join("input.json"))?;
    let profile = read(&prepared.join("material-profile.json"))?;
    let project = request.project_id.clone();
    let mut tampered: serde_json::Value =
        serde_json::from_slice(&input).map_err(|e| e.to_string())?;
    let f = tampered["cases"][0]["forces"][0]["force_n"][1]
        .as_f64()
        .ok_or("force missing")?;
    tampered["cases"][0]["forces"][0]["force_n"][1] = (f - 1.0).into();
    let tampered = canonical(&tampered)?;
    let mut bad: AnalysisRequest = request.clone();
    bad.request_id = id();
    bad.input.digest = digest(&tampered);
    bad.input.bytes = tampered.len() as u64;
    let refusal = service
        .handle(Request::AnalysisRegister {
            project_id: project.clone(),
            request: Box::new(bad),
            input: tampered,
            material_profile: profile.clone(),
        })
        .err()
        .ok_or("NATIVE_TAMPER_ACCEPTED")?;
    if !refusal.contains("NATIVE_PREP_NUMERICAL_INPUT_MISMATCH") {
        return Err(format!("wrong native refusal: {refusal}"));
    }
    let registered = service.handle(Request::AnalysisRegister {
        project_id: project.clone(),
        request: Box::new(request),
        input,
        material_profile: profile,
    })?;
    let run_id = registered["run"]["run_id"]
        .as_str()
        .ok_or("run missing")?
        .to_owned();
    fs::write(out.join("registered.json"), canonical(&registered)?).map_err(|e| e.to_string())?;
    let mut limits = AnalysisLimits::default();
    if let Some(memory) = a.get(7) {
        limits.virtual_bytes = memory
            .parse::<u64>()
            .map_err(|e| e.to_string())?
            .checked_mul(1024 * 1024 * 1024)
            .ok_or("memory limit overflow")?;
        limits.cpu_seconds = 300;
        limits.wall_ms = 600000;
    }
    if let Some(v) = optional(&a, 10)? {
        limits.cpu_seconds = v;
    }
    if let Some(v) = optional(&a, 11)? {
        limits.wall_ms = v;
    }
    if let Some(v) = optional(&a, 12)? {
        limits.file_bytes = v;
    }
    if let Some(v) = optional(&a, 13)? {
        limits.virtual_bytes = v;
    }
    limits.validate()?;
    let observation_timeout = Duration::from_secs(optional(&a, 14)?.unwrap_or(900));
    let scheduler = service.start_analysis_scheduler(Path::new(&a[3]), Path::new(&a[4]), limits)?;
    let started = Instant::now();
    let completed = loop {
        let status = service.handle(Request::AnalysisStatus {
            project_id: project.clone(),
            run_id: run_id.clone(),
        })?;
        let tag = status["run"]["state"]["kind"].as_str();
        if tag == Some("completed") {
            break status;
        }
        if matches!(tag, Some("failed" | "cancelled")) {
            return Err(format!("native run terminal: {status}"));
        }
        if started.elapsed() > observation_timeout {
            return Err(format!("native run observation timeout: {status}"));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    fs::write(out.join("completed.json"), canonical(&completed)?).map_err(|e| e.to_string())?;
    scheduler.stop()?;
    // Exact store bytes, not JSON byte arrays; the bundle and its checks are unchanged.
    let exported = gendesign_artifacts::analysis_bundle::export_with(
        &project,
        &run_id,
        &out.join("bundle"),
        |r| service.handle(r),
        |hash| service.analysis_artifact_bytes(&project, hash),
    )?;
    let inspected = gendesign_artifacts::analysis_bundle::inspect(&out.join("bundle"))?;
    let receipt = serde_json::json!({"status":"passed_native_source_service_worker_export_offline_lifecycle","run_id":run_id,"revision_id":revision.revision_id,"tampered_force_refusal":refusal,"export":exported,"offline_inspection":inspected,"analysis_admitted":false});
    fs::write(out.join("receipt.json"), canonical(&receipt)?).map_err(|e| e.to_string())?;
    println!(
        "{}",
        serde_json::to_string(&receipt).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
