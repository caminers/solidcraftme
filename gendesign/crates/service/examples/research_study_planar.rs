//! Exercise internal stored-study planar transfer; no socket or admission.
use gendesign_contracts::{Request, Revision};
use gendesign_service::{ResearchPlanarRequest, Service};
use std::{env, fs};

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let capture = args.next().ok_or("native capture request required")?;
    let request = args.next().ok_or("transfer request required")?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let capture: Request = serde_json::from_slice(&fs::read(capture).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let Request::Capture { capture } = capture else {
        return Err("CAPTURE_REQUIRED".into());
    };
    let project = capture.study.project_id.clone();
    let request: ResearchPlanarRequest =
        serde_json::from_slice(&fs::read(request).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let service = Service::open(root.path())?;
    let revision: Revision = serde_json::from_value(service.handle(Request::Capture { capture })?)
        .map_err(|e| e.to_string())?;
    if service
        .research_captured_planar_transfer(
            &gendesign_contracts::id(),
            &revision.revision_id,
            &request,
        )
        .is_ok()
    {
        return Err("PROJECT_ISOLATION_FAILED".into());
    }
    let mut invalid = request.clone();
    invalid.load_case_name = "mount".into();
    if service
        .research_captured_planar_transfer(&project, &revision.revision_id, &invalid)
        .is_ok()
    {
        return Err("SUPPORT_AS_LOAD_ACCEPTED".into());
    }
    let result =
        service.research_captured_planar_transfer(&project, &revision.revision_id, &request)?;
    if result.analysis_admitted
        || result.qualification != "research_only_unqualified"
        || result.captured.source_surface_sha256 != revision.surface.digest
    {
        return Err("RESEARCH_QUALIFICATION_OR_IDENTITY_INVALID".into());
    }
    fs::write(service.store.path(&revision.surface.digest)?, b"corrupt")
        .map_err(|e| e.to_string())?;
    if service
        .research_captured_planar_transfer(&project, &revision.revision_id, &request)
        .is_ok()
    {
        return Err("CORRUPT_SURFACE_ACCEPTED".into());
    }
    let mut output = serde_json::to_value(&result).map_err(|e| e.to_string())?;
    output["corrupt_surface_refused"] = serde_json::json!(true);
    println!(
        "{}",
        serde_json::to_string(&output).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
