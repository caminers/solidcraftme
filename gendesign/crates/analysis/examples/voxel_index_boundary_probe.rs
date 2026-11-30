//! Explicit-grid captured-bracket boundary research diagnostic.
use gendesign_analysis::{
    geometry::{inspect_3mf, inspect_planar_region},
    voxel::{ExperimentalVoxelMesh, map_planar_region_experimental},
};
use gendesign_contracts::{Request, canonical, digest};
use serde_json::{Value, json};
use std::{collections::BTreeSet, env, fs};
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn norm(a: [f64; 3]) -> f64 {
    a[0].hypot(a[1]).hypot(a[2])
}
fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.len() != 3 {
        return Err("usage: CAPTURE_JSON SERVICE_OUTPUT_JSON NEW_OUTPUT_JSON".into());
    }
    let cap_bytes = fs::read(&args[0]).map_err(|e| e.to_string())?;
    let req: Request = serde_json::from_slice(&cap_bytes).map_err(|e| e.to_string())?;
    let Request::Capture { capture } = req else {
        return Err("CAPTURE_REQUIRED".into());
    };
    let output_bytes = fs::read(&args[1]).map_err(|e| e.to_string())?;
    let output: Value = serde_json::from_slice(&output_bytes).map_err(|e| e.to_string())?;
    let r = &output["result"];
    if r["project_id"] != capture.study.project_id
        || r["source_surface_sha256"] != digest(&capture.surface.bytes)
        || r["face_map_sha256"] != digest(&canonical(&capture.face_map)?)
        || r["analysis_admitted"] != false
        || r["index_diagnostics"]["conservative_bound_proven"] != false
    {
        return Err("INPUT_IDENTITY_INVALID".into());
    }
    let object = r["object_id"].as_u64().ok_or("OBJECT_INVALID")?;
    let surface = inspect_3mf(&capture.surface.bytes, object, 1e-9)?;
    let voxels: ExperimentalVoxelMesh =
        serde_json::from_value(r["voxel"].clone()).map_err(|e| e.to_string())?;
    if r["mesh_sha256"] != digest(&canonical(&voxels.mesh)?) {
        return Err("MESH_IDENTITY_INVALID".into());
    }
    let bindings = capture.face_map["bindings"]
        .as_array()
        .ok_or("FACE_MAP_INVALID")?;
    let mut regions = Vec::new();
    for region in &capture.study.regions {
        let matches: Vec<_> = bindings
            .iter()
            .filter(|b| b["body"] == region.body && b["face"] == region.face)
            .collect();
        if matches.len() != 1
            || matches[0]["exact"] != true
            || matches[0]["object_id"].as_u64() != Some(object)
        {
            return Err("BOUNDARY_IDENTITY_INVALID".into());
        }
        let tag = matches[0]["face_index"]
            .as_u64()
            .ok_or("FACE_INDEX_INVALID")?;
        let host_area = matches[0]["area_mm2"].as_f64().ok_or("AREA_INVALID")? * 1e-6;
        let region_result = (|| -> Result<Value, String> {
            let source = inspect_planar_region(&surface, tag, host_area, 0.01, 1e-6)?;
            let transfer = map_planar_region_experimental(&surface, &source, &voxels, 1.0)?;
            let mut area = 0.;
            let mut centroid = [0.; 3];
            let mut support_nodes = BTreeSet::new();
            for face in &transfer.voxel_faces {
                let p = face.map(|i| voxels.mesh.nodes_m[i]);
                let a = norm(cross(sub(p[1], p[0]), sub(p[3], p[0])));
                if !a.is_finite() || a <= 0. {
                    return Err("VOXEL_FACE_INVALID".into());
                }
                area += a;
                for i in 0..3 {
                    centroid[i] += a * (p[0][i] + p[1][i] + p[2][i] + p[3][i]) / 4.;
                }
                support_nodes.extend(face.iter().copied());
            }
            if area <= 0. || !area.is_finite() {
                return Err("VOXEL_FACE_INVALID".into());
            }
            for v in &mut centroid {
                *v /= area;
            }
            if (area - transfer.transferred_area_m2).abs() > 1e-12 * area {
                return Err("AREA_RECALCULATION_MISMATCH".into());
            }
            let mut cases = Vec::new();
            for case in capture
                .study
                .load_cases
                .iter()
                .filter(|c| c.region == region.name && c.force_n != [0.; 3])
            {
                let src = cross(source.centroid_m, case.force_n);
                let dst = cross(centroid, case.force_n);
                let reference = norm(src);
                if reference <= 1e-20 {
                    return Err("MOMENT_REFERENCE_TOO_SMALL".into());
                }
                let rel = norm(sub(src, dst)) / reference;
                cases.push(json!({"name":case.name,"force_n":case.force_n,"source_moment_nm":src,"mapped_moment_nm":dst,"moment_relative_difference":rel,"moment_screen_passed":rel<=1e-6}));
            }
            Ok(
                json!({"name":region.name,"face_index":tag,"source_area_m2":source.area_m2,"host_area_m2":host_area,"source_centroid_m":source.centroid_m,"mapped_area_m2":area,"mapped_centroid_m":centroid,"relative_area_difference":transfer.relative_area_difference,"area_screen_passed":transfer.relative_area_difference<=0.01,"face_count":transfer.voxel_faces.len(),"faces":transfer.voxel_faces,"unique_nodes":support_nodes.len(),"load_cases":cases,"analysis_ready":false}),
            )
        })();
        regions.push(match region_result {Ok(v)=>v,Err(e)=>json!({"name":region.name,"face_index":tag,"error":e,"area_screen_passed":false,"analysis_ready":false})});
    }
    let passed = regions.iter().all(|v| {
        v["area_screen_passed"] == true
            && v["load_cases"]
                .as_array()
                .is_some_and(|cases| cases.iter().all(|c| c["moment_screen_passed"] == true))
    });
    let report = json!({"status":if passed {"screens_passed"} else {"screens_failed_or_refused"},"source_sha256":digest(&capture.surface.bytes),"capture_sha256":digest(&cap_bytes),"mesh_sha256":r["mesh_sha256"],"service_output_sha256":digest(&output_bytes),"regions":regions,"qualification":"research_only_unqualified","analysis_ready":false,"limitations":["captured tessellation and face-map identity are not independent CAD proof","mapped faces are voxel subset and coverage is not independently qualified","moment from normalized uniform face force; no nodal transfer check","synthetic force and uncalibrated material","not production analysis admission"]});
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&args[2])
        .map_err(|e| e.to_string())?;
    serde_json::to_writer_pretty(file, &report).map_err(|e| e.to_string())?;
    println!(
        "{}",
        String::from_utf8(canonical(&report)?).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
