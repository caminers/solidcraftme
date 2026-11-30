//! Exercise CLI on a verified single-case research Hex8 bundle.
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
    let mode = a.next().unwrap_or_else(|| "positive".into());
    let destination = a.next().map(PathBuf::from);
    if a.next().is_some()
        || !["positive", "positive_near", "inconclusive", "cuboid"].contains(&mode.as_str())
    {
        return Err("unexpected argument".into());
    }
    let input = canonical(
        &json!({"schema_version":1,"revision_id":revision.revision_id,"source_surface_sha256":revision.surface.digest,
        "process_sha256":digest(&canonical(&revision.study.process_profile)?),"experimental_unqualified":true,"case":fixture}),
    )?;
    let job = service.research_submit(&project, &revision.revision_id, &input)?;
    service.research_run(&project, &job, &worker)?;
    let bundle = destination.unwrap_or_else(|| temp.path().join("hex-bundle"));
    service.research_export(&project, &job, &bundle)?;
    gendesign_artifacts::research_bundle::verify_bundle(&bundle)?;
    let mut command = std::process::Command::new(cli);
    command.arg("inspect-research-jacobian").arg(&bundle);
    if mode == "positive_near" {
        command.arg("1e-9");
    }
    let output = command.output().map_err(|e| e.to_string())?;
    let error = String::from_utf8_lossy(&output.stderr);
    let report: Value = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
    if report["analysis_admitted"] != false
        || report["bundle_kind"] != "experimental_research_analysis"
    {
        return Err("HEX_CHECK_INVALID".into());
    }
    if (mode == "positive" || mode == "positive_near" || mode == "cuboid")
        && (!output.status.success() || report["result"]["inconclusive_cells"] != 0)
    {
        return Err(format!("HEX_CHECK_FAILED: {error}"));
    }
    if mode == "cuboid"
        && (report["rectilinear_partition"]["status"] != "verified_mesh_partition_only"
            || report["rectilinear_surface_match"]["status"] != "matched_parsed_tessellation_only")
    {
        return Err(format!(
            "CUBOID_MATCH_NOT_ESTABLISHED: {}",
            report["rectilinear_surface_match"]
        ));
    }
    if mode == "positive_near"
        && (report["near_nodes"]["tolerance_m"] != 1e-9
            || report["near_nodes"]["nonzero_pairs_within_tolerance"] != 0)
    {
        return Err("NEAR_NODES_SCOPE_INVALID".into());
    }
    if mode == "inconclusive"
        && (output.status.success()
            || !error.contains("EXACT_JACOBIAN_INCONCLUSIVE")
            || report["result"]["inconclusive_cells"] == 0)
    {
        return Err("INCONCLUSIVE_NOT_REFUSED".into());
    }
    println!(
        "{}",
        json!({"verified_hex_bundle":true,"cli_hex_checked":true,"mode":mode,"rectilinear_partition":report["rectilinear_partition"],"rectilinear_surface_match":report["rectilinear_surface_match"],"qualification":"research_only_unqualified"})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
