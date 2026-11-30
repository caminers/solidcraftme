//! Offline research diagnostics; no engineering or admission claim.
use gendesign_analysis::{exact_jacobian, fem::HexMesh, mesh_topology, near_nodes, rectilinear};
use gendesign_contracts::{MAX_ARTIFACT, canonical, digest};
use serde_json::{Value, json};
use std::{fs, path::Path};

/// Inspect an explicit mesh before a solve; no CAD or material admission is implied.
pub fn inspect_mesh(raw: &[u8], tolerance: f64) -> Result<Value, String> {
    gendesign_artifacts::research_mesh_screen::inspect(raw, tolerance)
}

pub fn inspect(root: &Path, tolerance: Option<f64>) -> Result<Value, String> {
    let path = root.join("manifest.json");
    let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_ARTIFACT as u64 {
        return Err("RESEARCH_EXPORT_INVALID".into());
    }
    let raw = fs::read(&path).map_err(|e| e.to_string())?;
    let header: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let manifest = match header["kind"].as_str() {
        Some("experimental_research_analysis") => {
            gendesign_artifacts::research_bundle::verify_bundle(root)?
        }
        Some("experimental_research_multicase") => {
            gendesign_artifacts::research_multicase_bundle::verify_bundle(root)?
        }
        _ => return Err("RESEARCH_EXPORT_UNSUPPORTED".into()),
    };
    let hash = manifest["base_input_sha256"]
        .as_str()
        .ok_or("RESEARCH_EXPORT_INVALID")?;
    let store = gendesign_artifacts::Store::open(&root.join("blobs"))?;
    let input: Value = serde_json::from_slice(&store.read(hash)?).map_err(|e| e.to_string())?;
    let value = if manifest["kind"] == "experimental_research_multicase" {
        &input["study"]["mesh"]
    } else {
        &input["case"]["mesh"]
    };
    let mesh: HexMesh =
        serde_json::from_value(value.clone()).map_err(|_| "EXACT_JACOBIAN_HEX_REQUIRED")?;
    let topology = mesh_topology::inspect(&mesh)?;
    let near = tolerance
        .map(|value| near_nodes::inspect(&mesh, value))
        .transpose()?;
    let result = exact_jacobian::inspect(&mesh)?;
    let rectilinear_partition = match rectilinear::inspect(&mesh) {
        Ok(report) => json!({"status":"verified_mesh_partition_only","report":report}),
        Err(reason) => json!({"status":"not_established","reason":reason}),
    };
    let rectilinear_surface_match = if rectilinear_partition["status"]
        == "verified_mesh_partition_only"
    {
        let face_hash = manifest["revision"]["face_map"]["digest"]
            .as_str()
            .ok_or("RESEARCH_EXPORT_INVALID")?;
        let face_map: Value =
            serde_json::from_slice(&store.read(face_hash)?).map_err(|_| "FACE_MAP_INVALID")?;
        let bindings = face_map["bindings"].as_array().ok_or("FACE_MAP_INVALID")?;
        let objects: Option<std::collections::BTreeSet<_>> =
            bindings.iter().map(|b| b["object_id"].as_u64()).collect();
        if let Some(objects) = objects.filter(|o| o.len() == 1) {
            let surface_hash = manifest["revision"]["surface"]["digest"]
                .as_str()
                .ok_or("RESEARCH_EXPORT_INVALID")?;
            let surface = store.read(surface_hash)?;
            let object_id = *objects.first().ok_or("FACE_MAP_INVALID")?;
            match rectilinear::match_cuboid_surface(&mesh, &surface, object_id) {
                Ok(report) => json!({"status":"matched_parsed_tessellation_only","report":report}),
                Err(reason) => json!({"status":"not_established","reason":reason}),
            }
        } else {
            json!({"status":"not_established","reason":"FACE_MAP_OBJECT_AMBIGUOUS"})
        }
    } else {
        json!({"status":"not_established","reason":"RECTILINEAR_PARTITION_NOT_ESTABLISHED"})
    };
    Ok(
        json!({"bundle_kind":manifest["kind"],"bundle_manifest_sha256":digest(&raw),
        "revision_id":manifest["revision"]["revision_id"],"job_id":manifest["result"]["job_id"],
        "input_sha256":hash,"mesh_sha256":digest(&canonical(&mesh)?),"topology":topology,"near_nodes":near,"result":result,"rectilinear_partition":rectilinear_partition,"rectilinear_surface_match":rectilinear_surface_match,
        "analysis_admitted":false,"qualification":"research_only_unqualified",
        "evidence_scope":gendesign_artifacts::research_input_scope(),
        "limitations":["bundle not authenticated","assumes no concurrent modification","no mesh nonintersection or CAD correspondence","no physical calibration"]}),
    )
}

/// Convert explicit report fields to a conservative process status.
pub fn validate_status(report: &Value) -> Result<(), String> {
    if report["result"]["inconclusive_cells"] != 0 {
        return Err("EXACT_JACOBIAN_INCONCLUSIVE".into());
    }
    if report["topology"]["combinatorial_checks_passed"] != true {
        return Err("RESEARCH_MESH_TOPOLOGY_FAILED".into());
    }
    if report["topology"]["exact_coincident_extra_nodes"] != 0 {
        return Err("RESEARCH_MESH_EXACT_COINCIDENT_NODES".into());
    }
    if !report["near_nodes"].is_null()
        && (report["near_nodes"]["exact_pairs"] != 0
            || report["near_nodes"]["nonzero_pairs_within_tolerance"] != 0)
    {
        return Err("RESEARCH_NEAR_NODES_FOUND".into());
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn pre_solve_screen_checks_real_mesh_and_user_tolerance() {
        let mut mesh = HexMesh {
            nodes_m: vec![
                [0., 0., 0.],
                [1., 0., 0.],
                [1., 1., 0.],
                [0., 1., 0.],
                [0., 0., 1.],
                [1., 0., 1.],
                [1., 1., 1.],
                [0., 1., 1.],
            ],
            cells: vec![[0, 1, 2, 3, 4, 5, 6, 7]],
        };
        let report = inspect_mesh(&serde_json::to_vec(&mesh).unwrap(), 0.01).unwrap();
        assert_eq!(report["analysis_admitted"], false);
        assert!(validate_status(&report).is_ok());
        let near = inspect_mesh(&serde_json::to_vec(&mesh).unwrap(), 1.01).unwrap();
        assert_eq!(
            validate_status(&near).unwrap_err(),
            "RESEARCH_NEAR_NODES_FOUND"
        );
        mesh.nodes_m[1] = mesh.nodes_m[0];
        let duplicate = inspect_mesh(&serde_json::to_vec(&mesh).unwrap(), 0.01).unwrap();
        assert!(validate_status(&duplicate).is_err());
        assert!(inspect_mesh(&serde_json::to_vec(&mesh).unwrap(), 0.0).is_err());
        assert!(inspect_mesh(b"{}", 0.01).is_err());
    }
    #[test]
    fn reports_exact_coincidence_as_failure() {
        let mut value = json!({"result":{"inconclusive_cells":0},"topology":{"combinatorial_checks_passed":true,"exact_coincident_extra_nodes":0}});
        assert!(validate_status(&value).is_ok());
        value["topology"]["combinatorial_checks_passed"] = json!(false);
        assert_eq!(
            validate_status(&value).unwrap_err(),
            "RESEARCH_MESH_TOPOLOGY_FAILED"
        );
        value["topology"]["combinatorial_checks_passed"] = json!(true);
        value["topology"]["exact_coincident_extra_nodes"] = json!(1);
        assert_eq!(
            validate_status(&value).unwrap_err(),
            "RESEARCH_MESH_EXACT_COINCIDENT_NODES"
        );
        value["topology"]["exact_coincident_extra_nodes"] = Value::Null;
        assert!(validate_status(&value).is_err());
        value["topology"]["exact_coincident_extra_nodes"] = json!(0);
        value["near_nodes"] = json!({"exact_pairs": 0, "nonzero_pairs_within_tolerance": 1});
        assert_eq!(
            validate_status(&value).unwrap_err(),
            "RESEARCH_NEAR_NODES_FOUND"
        );
        value["near_nodes"]["nonzero_pairs_within_tolerance"] = json!(0);
        assert!(validate_status(&value).is_ok());
    }
}
