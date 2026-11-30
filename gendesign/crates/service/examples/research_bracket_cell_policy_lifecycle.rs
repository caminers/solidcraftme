//! Captured bracket exploratory lifecycle with required per-cell screen; never an admission.
use gendesign_contracts::{Request, ResearchPreparation, Revision, canonical, digest};
use gendesign_service::Service;
use serde_json::{Value, json};
use std::{env, fs, path::Path};

fn read_json(path: &Path) -> Result<Value, String> {
    serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().collect();
    if args.len() != 5 {
        return Err(
            "usage: research_bracket_cell_policy_lifecycle CAPTURE_JSON TRIAL_DIR WORKER OUTPUT_DIR"
                .into(),
        );
    }
    let capture_path = Path::new(&args[1]);
    let trial = Path::new(&args[2]);
    let worker = Path::new(&args[3]);
    let output = Path::new(&args[4]);
    if !capture_path.is_absolute()
        || !trial.is_absolute()
        || !worker.is_absolute()
        || !output.is_absolute()
    {
        return Err("ABSOLUTE_PATHS_REQUIRED".into());
    }
    fs::create_dir(output).map_err(|e| e.to_string())?;
    let capture: Request =
        serde_json::from_slice(&fs::read(capture_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let Request::Capture { capture } = capture else {
        return Err("CAPTURE_REQUIRED".into());
    };
    let project = capture.study.project_id.clone();
    let service = Service::open(&output.join("service"))?;
    let revision: Revision = serde_json::from_value(service.handle(Request::Capture { capture })?)
        .map_err(|e| e.to_string())?;
    let load = read_json(&trial.join("load-input.json"))?;
    let support = read_json(&trial.join("support-input.json"))?;
    if load["mesh"] != support["mesh"] {
        return Err("TRIAL_MESH_MISMATCH".into());
    }
    let l = &load["load"];
    let s = &support["load"];
    let preparation:ResearchPreparation=serde_json::from_value(json!({
        "schema_version":1,"mesh":load["mesh"],
        "material":{"young_moduli_pa":[2e9,2e9,2e9],"shear_moduli_pa":[8e8,8e8,8e8],"poisson_ratios":[0.25,0.25,0.25],"material_to_part":[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]},
        "mesh_screen_policy":{"schema_version":1,"near_node_tolerance_m":1e-9,"require_cell_injectivity":true},
        "cases":[{"name":"service", "load":{"schema_version":1,"mesh_faces":l["faces"],"load_case_name":"service","surface_weld_tolerance_m":1e-9,"plane_origin_m":l["plane_origin_m"],"plane_u":l["plane_u"],"plane_v":l["plane_v"],"plane_tolerance_m":1e-9,"moment_origin_m":l["moment_origin_m"],"transfer_policy":{"max_force_mismatch_n":1e-5,"max_moment_mismatch_nm":1.9781412042157262e-7,"max_uncovered_source_fraction":0.01,"max_excess_mesh_fraction":0.01}},
        "support":{"schema_version":1,"mesh_faces":s["faces"],"support_case_name":"mount","surface_weld_tolerance_m":1e-9,"plane_origin_m":s["plane_origin_m"],"plane_u":s["plane_u"],"plane_v":s["plane_v"],"plane_tolerance_m":1e-9,"coverage_policy":{"max_uncovered_source_fraction":0.01,"max_excess_mesh_fraction":0.01,"max_uncovered_face_fraction":1e-6,"max_node_distance_m":1e-9}}}]
    })).map_err(|e|e.to_string())?;
    let prepared = service.research_prepare_multi(&project, &revision.revision_id, preparation)?;
    if prepared["analysis_admitted"] != false
        || prepared["input"]["mesh_screen_policy"]["require_cell_injectivity"] != true
        || canonical(&prepared["input"]["study"]["mesh"])? != canonical(&load["mesh"])?
    {
        return Err("PREPARATION_IDENTITY_INVALID".into());
    }
    let bytes = canonical(&prepared["input"])?;
    if digest(&bytes) != prepared["input_sha256"] {
        return Err("PREPARATION_DIGEST_INVALID".into());
    }
    fs::write(output.join("input.json"), &bytes).map_err(|e| e.to_string())?;
    let job = service.research_submit_multi(&project, &revision.revision_id, &bytes)?;
    let result = service.research_run_multi(&project, &job, worker)?;
    let status = service.handle(Request::ResearchStatus {
        project_id: project.clone(),
        job_id: job.clone(),
    })?;
    if status["state"] != "completed"
        || status["revision_id"] != revision.revision_id
        || status["analysis_admitted"] != false
    {
        return Err(format!("JOB_NOT_COMPLETED: {status}"));
    }
    let bundle = output.join("bundle");
    service.research_export_multi(&project, &job, &bundle)?;
    let verified = gendesign_artifacts::research_multicase_bundle::verify_bundle(&bundle)?;
    let replay = gendesign_service::replay_research_boundaries(&bundle)?;
    if replay["replay_status"] != "all_cases_replayed" || verified["result"]["job_id"] != job {
        return Err("BUNDLE_REPLAY_INVALID".into());
    }
    let report = json!({"status":"completed_research_only","project_id":project,"revision_id":revision.revision_id,"job_id":job,"source_surface_sha256":revision.surface.digest,"input_sha256":digest(&bytes),"material_comparison":prepared["material_comparison"],"job_status":status,"worker_result":result,"bundle_manifest_sha256":digest(&fs::read(bundle.join("manifest.json")).map_err(|e|e.to_string())?),"boundary_replay":replay,"qualification":"research_only_unqualified","analysis_admitted":false,"limitations":["synthetic material, not printer calibration","chord-modified approximate mesh, not CAD qualified","same-implementation boundary replay","no global injectivity or physical structural validation","no socket or interactive desktop"]});
    fs::write(output.join("result.json"), canonical(&report)?).map_err(|e| e.to_string())?;
    println!("{}", report);
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
