//! Exercise internal stored-study planar support; no socket or admission.
use gendesign_contracts::{Request, Revision};
use gendesign_service::{ResearchPlanarSupportRequest, ResearchSupportCoveragePolicy, Service};
use std::{env, fs};

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let capture = args.next().ok_or("native capture request required")?;
    let request = args.next().ok_or("support request required")?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let capture: Request = serde_json::from_slice(&fs::read(capture).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let Request::Capture { capture } = capture else {
        return Err("CAPTURE_REQUIRED".into());
    };
    let project = capture.study.project_id.clone();
    let request: ResearchPlanarSupportRequest =
        serde_json::from_slice(&fs::read(request).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let service = Service::open(root.path())?;
    let revision: Revision = serde_json::from_value(service.handle(Request::Capture { capture })?)
        .map_err(|e| e.to_string())?;
    if service
        .research_captured_planar_support(
            &gendesign_contracts::id(),
            &revision.revision_id,
            &request,
        )
        .is_ok()
    {
        return Err("PROJECT_ISOLATION_FAILED".into());
    }
    let mut invalid = request.clone();
    invalid.support_case_name = "service".into();
    if service
        .research_captured_planar_support(&project, &revision.revision_id, &invalid)
        .is_ok()
    {
        return Err("LOAD_AS_SUPPORT_ACCEPTED".into());
    }
    let result =
        service.research_captured_planar_support(&project, &revision.revision_id, &request)?;
    if result.analysis_admitted
        || result.qualification != "research_only_unqualified"
        || result.coverage.source_surface_sha256 != revision.surface.digest
    {
        return Err("RESEARCH_QUALIFICATION_OR_IDENTITY_INVALID".into());
    }
    let mut checked = request.clone();
    checked.coverage_policy = Some(ResearchSupportCoveragePolicy {
        max_uncovered_source_fraction: 0.001,
        max_excess_mesh_fraction: 1e-8,
        max_uncovered_source_triangle_fraction: Some(1.0),
        max_uncovered_face_fraction: 1e-7,
        max_node_distance_m: Some(1e-6),
    });
    let screened =
        service.research_captured_planar_support(&project, &revision.revision_id, &checked)?;
    if screened.coverage.source_triangle_coverage.len() != screened.coverage.source_triangle_count
        || screened.coverage_policy_status != "caller_limits_met_unqualified"
        || screened.analysis_admitted
    {
        return Err("SUPPORT_SCREEN_STATUS_INVALID".into());
    }
    if let Some(policy) = &mut checked.coverage_policy {
        policy.max_uncovered_source_triangle_fraction = Some(0.1);
    }
    if service
        .research_captured_planar_support(&project, &revision.revision_id, &checked)
        .err()
        .as_deref()
        != Some("RESEARCH_SUPPORT_SOURCE_TRIANGLE_COVERAGE_EXCEEDED")
    {
        return Err("SUPPORT_SOURCE_TRIANGLE_SCREEN_FAILED".into());
    }
    if let Some(policy) = &mut checked.coverage_policy {
        policy.max_uncovered_source_triangle_fraction = Some(1.0);
    }
    if let Some(policy) = &mut checked.coverage_policy {
        policy.max_uncovered_source_fraction = 1e-5;
    }
    if service
        .research_captured_planar_support(&project, &revision.revision_id, &checked)
        .err()
        .as_deref()
        != Some("RESEARCH_SUPPORT_COVERAGE_EXCEEDED")
    {
        return Err("SUPPORT_SOURCE_SCREEN_FAILED".into());
    }
    if let Some(policy) = &mut checked.coverage_policy {
        policy.max_uncovered_source_fraction = 0.001;
        policy.max_uncovered_face_fraction = 1e-9;
    }
    if service
        .research_captured_planar_support(&project, &revision.revision_id, &checked)
        .err()
        .as_deref()
        != Some("RESEARCH_SUPPORT_FACE_COVERAGE_EXCEEDED")
    {
        return Err("SUPPORT_FACE_SCREEN_FAILED".into());
    }
    if let Some(policy) = &mut checked.coverage_policy {
        policy.max_uncovered_face_fraction = 1e-7;
        policy.max_node_distance_m = Some(1e-8);
    }
    if service
        .research_captured_planar_support(&project, &revision.revision_id, &checked)
        .err()
        .as_deref()
        != Some("RESEARCH_SUPPORT_NODE_OUTSIDE_LIMIT")
    {
        return Err("SUPPORT_NODE_SCREEN_FAILED".into());
    }
    let footprint = screened
        .node_footprint
        .as_ref()
        .ok_or("FOOTPRINT_MISSING")?;
    if footprint.nodes_checked != 265 || !(1.0e-7..2.0e-7).contains(&footprint.max_distance_m) {
        return Err("SUPPORT_FOOTPRINT_INVALID".into());
    }
    let footprint = serde_json::to_value(footprint).map_err(|e| e.to_string())?;
    fs::write(service.store.path(&revision.surface.digest)?, b"corrupt")
        .map_err(|e| e.to_string())?;
    if service
        .research_captured_planar_support(&project, &revision.revision_id, &request)
        .is_ok()
    {
        return Err("CORRUPT_SURFACE_ACCEPTED".into());
    }
    let mut output = serde_json::to_value(&result).map_err(|e| e.to_string())?;
    output["corrupt_surface_refused"] = serde_json::json!(true);
    output["caller_screen_passed_unqualified"] = serde_json::json!(true);
    output["screened_node_footprint"] = footprint;
    output["strict_node_screen_refused"] = serde_json::json!(true);
    output["strict_source_and_face_screen_refused"] = serde_json::json!(true);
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
