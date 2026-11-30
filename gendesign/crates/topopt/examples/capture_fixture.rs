//! Build a host-style capture from a mesh-body spec (M4 acceptance fixture).
//!
//! `cargo run --release -p gendesign-topopt --example capture_fixture -- SPEC_JSON OUT_DIR`
//!
//! Writes into OUT_DIR:
//! - `capture.3mf`: every mesh body of the spec as one face-tagged object
//!   (ids 2, 3, ... in spec order), as the host capture writes them;
//! - `spec.json`: the spec with its mesh bodies pointing at those objects (a
//!   CLI `generate` on it is the reference run);
//! - `generation-request.json`: the M4 request for the same run;
//! - `capture-request.json`: a service `capture` request (study, a minimal
//!   SolidCraft source, the 3MF and a face map binding one face per body).
//!
//! The source document is a stand-in: it carries the study but no SolidCraft
//! features, so this checks the service and worker, not the host capture.
use gendesign_contracts::{
    Capture, HOST_COMMIT, Objective, Region, RegionRole, Request, Study, Upload, VERSION,
    canonical, digest, generation::CAPTURED_SURFACE_FILE,
};
use gendesign_topopt::spec::Spec;
use serde_json::json;
use std::path::Path;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [spec_path, out] = args.as_slice() else {
        return Err("usage: capture_fixture SPEC_JSON OUT_DIR".into());
    };
    let spec_path = Path::new(spec_path);
    let base = spec_path.parent().unwrap_or(Path::new("."));
    let out = Path::new(out);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut spec =
        Spec::from_json(&std::fs::read_to_string(spec_path).map_err(|e| e.to_string())?)?;
    let mut meshes = Vec::new();
    let mut bindings = Vec::new();
    let mut regions = Vec::new();
    let mut id = 2u64;
    for (role, list) in [
        (None, &mut spec.mesh_design_space),
        (Some(RegionRole::Preserve), &mut spec.mesh_preserve),
        (Some(RegionRole::Obstacle), &mut spec.mesh_obstacles),
    ] {
        for body in list.iter_mut() {
            let mut mesh = gendesign_meshops::stl::read_any_file(&base.join(&body.file))?;
            mesh.weld_exact();
            mesh.tags.iter_mut().for_each(|t| *t = 0);
            let area: f64 = mesh.area_by_tag().iter().map(|(_, a)| a).sum();
            bindings.push(
                json!({"body":body.name,"face":"F0","face_index":0,"object_id":id,
                "exact":true,"area_mm2":area}),
            );
            if let Some(role) = role.clone() {
                regions.push(Region {
                    name: format!("{}-body", body.name),
                    body: body.name.clone(),
                    face: "F0".into(),
                    role,
                });
            }
            meshes.push((id, body.name.clone(), mesh));
            body.file = CAPTURED_SURFACE_FILE.into();
            body.object_id = Some(id);
            id += 1;
        }
    }
    let objects: Vec<(u64, &str, &gendesign_meshops::TriMesh)> =
        meshes.iter().map(|(i, n, m)| (*i, n.as_str(), m)).collect();
    let surface = gendesign_meshops::threemf::write_objects(&objects)?;
    std::fs::write(out.join(CAPTURED_SURFACE_FILE), &surface).map_err(|e| e.to_string())?;
    let pretty = |v: &serde_json::Value| -> Result<Vec<u8>, String> {
        let mut b = serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?;
        b.push(b'\n');
        Ok(b)
    };
    let spec_value = serde_json::to_value(&spec).map_err(|e| e.to_string())?;
    std::fs::write(out.join("spec.json"), pretty(&spec_value)?).map_err(|e| e.to_string())?;
    let request = gendesign_topopt::generation::request_from_spec(&spec)?;
    let request_value = serde_json::to_value(&request).map_err(|e| e.to_string())?;
    std::fs::write(out.join("generation-request.json"), pretty(&request_value)?)
        .map_err(|e| e.to_string())?;

    let study = Study {
        schema_version: VERSION,
        project_id: gendesign_contracts::id(),
        study_id: gendesign_contracts::id(),
        title: format!("M4 acceptance: {}", spec.name),
        regions,
        load_cases: Vec::new(),
        process_profile: json!({"schema_version":1,"provisional":true,
            "printer":"Creality Ender-3 S1","note":"M4 acceptance fixture"}),
        material_card: None,
        objective: Objective {
            kind: "minimum_compliance".into(),
            material_fraction: spec.volume_fraction,
        },
        service_temperature_k: 293.15,
        load_duration_s: 1.0,
        build_rotation: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        generation: None,
    };
    let geometry = json!({"format":"solidcraft/51","note":"M4 acceptance stand-in; no features"});
    let mut native = geometry.clone();
    native["gendesign_study"] = serde_json::to_value(&study).map_err(|e| e.to_string())?;
    let capture = Capture {
        study,
        host_commit: HOST_COMMIT.into(),
        source: Upload {
            media_type: "application/vnd.solidcraft+json".into(),
            bytes: canonical(&native)?,
        },
        surface: Upload {
            media_type: "model/3mf".into(),
            bytes: surface,
        },
        face_map: json!({"schema_version":VERSION,"bindings":bindings,
            "tessellation":{"mode":"fixture_from_stl","certified_cad_error_bound":false}}),
        geometry_fingerprint: digest(&canonical(&geometry)?),
        source_units: "millimeter".into(),
        source_to_analysis_scale: 0.001,
    };
    let req = Request::Capture {
        capture: Box::new(capture),
    };
    std::fs::write(out.join("capture-request.json"), canonical(&req)?)
        .map_err(|e| e.to_string())?;
    println!("{} bodies in {}", meshes.len(), out.display());
    Ok(())
}
