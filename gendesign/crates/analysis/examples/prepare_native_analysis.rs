//! Prepare immutable native numerical-verification input/evidence for the worker.
use gendesign_analysis::{
    analysis_worker::write_new, native_preparation, profile::AnalysisProfile, request_binding,
    worker_input::read_file_no_symlink,
};
use gendesign_contracts::{
    Artifact,
    analysis_contract::{
        AnalysisCaseBinding, AnalysisRequest, AnalysisWorkOrder, parse_revision, parse_unique,
    },
    canonical, digest, id,
};
use std::{env, fs, path::Path};
fn artifact(bytes: &[u8], role: &str) -> Artifact {
    Artifact {
        digest: digest(bytes),
        bytes: bytes.len() as u64,
        role: role.into(),
        media_type: "application/json".into(),
    }
}
fn run() -> Result<(), String> {
    let a: Vec<_> = env::args().skip(1).collect();
    if !(7..=9).contains(&a.len()) {
        return Err(
            "revision source map profile new_directory load_case support_case required".into(),
        );
    }
    let level = a
        .get(7)
        .map(|v| v.parse::<u8>())
        .transpose()
        .map_err(|e| e.to_string())?
        .unwrap_or(0);
    let read = |i: usize, limit| {
        read_file_no_symlink(Path::new(&a[i]), limit, "NATIVE_PREPARATION_FILE_LIMIT")
    };
    let revision = parse_revision(&read(0, 1024 * 1024)?)?;
    let source = read(1, 8 * 1024 * 1024)?;
    let map = read(2, 1024 * 1024)?;
    let profile_bytes = read(3, 32 * 1024 * 1024)?;
    let profile: AnalysisProfile = parse_unique(&profile_bytes, 32 * 1024 * 1024)?;
    let material = profile
        .assess(
            &canonical(&revision.study.process_profile)?,
            None,
            revision.study.service_temperature_k,
            revision.study.load_duration_s,
        )?
        .material;
    let bindings = vec![AnalysisCaseBinding {
        name: "native".into(),
        load_case_name: a[5].clone(),
        support_case_name: a[6].clone(),
    }];
    let method = a.get(8).map_or("uniform_hex_dyadic_v1", String::as_str);
    let prepared = native_preparation::prepare_meshed(
        &revision, &source, &map, material, &bindings, method, level,
    )?;
    let input = canonical(&prepared.study)?;
    let mut request:AnalysisRequest=serde_json::from_value(serde_json::json!({"schema_version":1,"request_id":id(),"project_id":revision.study.project_id,"study_id":revision.study.study_id,"revision_id":revision.revision_id,"revision_sha256":digest(&canonical(&revision)?),"process_sha256":profile.process_sha256,"solver":"rust_hex8_v1","purpose":"numerical_verification","input":artifact(&input,"analysis_input"),"material_profile":artifact(&profile_bytes,"analysis_material_profile"),"mesh_sha256":digest(&serde_json::to_vec(&prepared.study.mesh).map_err(|e|e.to_string())?),"material_to_part":profile.material_to_part,"cases":bindings,"conditions":{"schema_version":1,"temperature_k":revision.study.service_temperature_k,"load_duration_s":revision.study.load_duration_s,"strain_rate_per_s":null,"relative_humidity_fraction":null},"geometry_evidence":artifact(&prepared.geometry_bytes,"analysis_geometry_evidence"),"boundary_evidence":artifact(&prepared.boundary_bytes,"analysis_boundary_evidence"),"material_evidence":null})).map_err(|e|e.to_string())?;
    request.native_refinement = if level == 0 && method == "uniform_hex_dyadic_v1" {
        None
    } else {
        Some(gendesign_contracts::analysis_contract::NativeRefinement {
            schema_version: 1,
            method: method.into(),
            level,
        })
    };
    request_binding::inspect(&request, &revision, &input, &profile_bytes)?;
    native_preparation::bind(&request, &revision, &input, &source, &map)?;
    let work = AnalysisWorkOrder {
        schema_version: 1,
        run_id: id(),
        generation: 1,
        request_sha256: request.content_sha256()?,
    };
    let out = Path::new(&a[4]);
    fs::create_dir(out).map_err(|e| e.to_string())?;
    for (name, bytes) in [
        ("request.json", canonical(&request)?),
        ("revision.json", canonical(&revision)?),
        ("work-order.json", canonical(&work)?),
        ("input.json", input),
        ("material-profile.json", profile_bytes),
        ("source-cad.json", source),
        ("face-map.json", map),
        ("geometry-evidence.json", prepared.geometry_bytes),
        ("boundary-evidence.json", prepared.boundary_bytes),
    ] {
        write_new(&out.join(name), &bytes)?;
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
