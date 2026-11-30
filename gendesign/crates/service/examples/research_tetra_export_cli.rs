//! Exercise CLI refusal on a verified, unsupported research tetra bundle.
use gendesign_contracts::{Request, Revision, canonical, digest};
use gendesign_service::Service;
use serde_json::{Value, json};
use std::{env, fs, path::PathBuf};
fn run() -> Result<(), String> {
    let mut a = env::args().skip(1);
    let capture: Request =
        serde_json::from_slice(&fs::read(a.next().ok_or("capture")?).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let Request::Capture { capture } = capture else {
        return Err("CAPTURE_REQUIRED".into());
    };
    let project = capture.study.project_id.clone();
    let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let service = Service::open(temp.path())?;
    let revision: Revision = serde_json::from_value(service.handle(Request::Capture { capture })?)
        .map_err(|e| e.to_string())?;
    let fixture: Value =
        serde_json::from_slice(&fs::read(a.next().ok_or("fixture")?).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let worker = PathBuf::from(a.next().ok_or("worker")?);
    let cli = PathBuf::from(a.next().ok_or("cli")?);
    if a.next().is_some() {
        return Err("unexpected argument".into());
    }
    let input = canonical(
        &json!({"schema_version":1,"revision_id":revision.revision_id,"source_surface_sha256":revision.surface.digest,
        "process_sha256":digest(&canonical(&revision.study.process_profile)?),"experimental_unqualified":true,"case":fixture["case"]}),
    )?;
    let job = service.research_submit(&project, &revision.revision_id, &input)?;
    service.research_run(&project, &job, &worker)?;
    let bundle = temp.path().join("tetra-bundle");
    service.research_export(&project, &job, &bundle)?;
    gendesign_artifacts::research_bundle::verify_bundle(&bundle)?;
    let output = std::process::Command::new(cli)
        .arg("inspect-research-jacobian")
        .arg(&bundle)
        .output()
        .map_err(|e| e.to_string())?;
    let error = String::from_utf8_lossy(&output.stderr);
    if output.status.success() || !error.contains("EXACT_JACOBIAN_HEX_REQUIRED") {
        return Err(format!("TETRA_REFUSAL_FAILED: {error}"));
    }
    println!(
        "{}",
        json!({"verified_tetra_bundle":true,"cli_tetra_refused":true,"qualification":"research_only_unqualified"})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
