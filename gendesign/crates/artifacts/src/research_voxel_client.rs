//! Verify and save explicitly unqualified indexed voxel research results.
use gendesign_analysis::{fem::HexMesh, mesh_topology};
use gendesign_contracts::{MAX_ARTIFACT, Request, canonical, digest, id, valid_digest, valid_id};
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

/// Surface identities are service claims; this does not qualify geometry or analysis.
pub fn generate_to_file<F>(
    project: &str,
    revision: &str,
    object_id: u64,
    max_spacing_m: f64,
    dimensions: Option<[usize; 3]>,
    destination: &Path,
    send: F,
) -> Result<Value, String>
where
    F: FnOnce(&Request) -> Result<Value, String>,
{
    if !valid_id(project)
        || !valid_id(revision)
        || !max_spacing_m.is_finite()
        || !(1e-6..=1.0).contains(&max_spacing_m)
        || dimensions.is_some_and(|d| {
            d.contains(&0)
                || d.iter().any(|v| *v > 200)
                || d.into_iter().product::<usize>() > 200_000
        })
    {
        return Err("VOXEL_CLIENT_INPUT_INVALID".into());
    }
    let request = Request::ResearchVoxelMeshIndexed {
        project_id: project.into(),
        revision_id: revision.into(),
        object_id,
        max_spacing_m,
        experimental_unqualified: true,
        heuristic_index_acknowledged: true,
        grid_dimensions: dimensions,
    };
    let response = send(&request)?;
    let voxel = &response["voxel"];
    let diag = &response["index_diagnostics"];
    if response["project_id"] != project
        || response["revision_id"] != revision
        || response["object_id"].as_u64() != Some(object_id)
        || response["max_spacing_m"].as_f64() != Some(max_spacing_m)
        || response["requested_grid_dimensions"] != json!(dimensions)
        || response["analysis_admitted"] != false
        || response["qualification"] != "research_only_unqualified"
        || voxel["analysis_ready"] != false
        || diag["analysis_ready"] != false
        || diag["conservative_bound_proven"] != false
        || response["source_surface_sha256"]
            .as_str()
            .is_none_or(|v| !valid_digest(v))
        || response["face_map_sha256"]
            .as_str()
            .is_none_or(|v| !valid_digest(v))
    {
        return Err("VOXEL_CLIENT_RESPONSE_INVALID".into());
    }
    let grid: [usize; 3] = serde_json::from_value(voxel["grid_dimensions"].clone())
        .map_err(|_| "VOXEL_CLIENT_RESPONSE_INVALID")?;
    let spacing: [f64; 3] = serde_json::from_value(voxel["spacing_m"].clone())
        .map_err(|_| "VOXEL_CLIENT_RESPONSE_INVALID")?;
    if grid.contains(&0)
        || grid.iter().any(|x| *x > 200)
        || grid.into_iter().product::<usize>() > 200_000
        || dimensions.is_some_and(|d| d != grid)
        || spacing
            .iter()
            .any(|v| !v.is_finite() || *v <= 0. || *v > max_spacing_m * (1. + 1e-12))
    {
        return Err("VOXEL_CLIENT_RESPONSE_INVALID".into());
    }
    let m = &voxel["mesh"];
    if m["nodes_m"]
        .as_array()
        .is_none_or(|v| v.is_empty() || v.len() > 20_000)
        || m["cells"]
            .as_array()
            .is_none_or(|v| v.is_empty() || v.len() > 12_000)
    {
        return Err("VOXEL_CLIENT_RESPONSE_INVALID".into());
    }
    let mesh: HexMesh =
        serde_json::from_value(m.clone()).map_err(|_| "VOXEL_CLIENT_RESPONSE_INVALID")?;
    let bytes = canonical(&mesh)?;
    if bytes.len() > MAX_ARTIFACT || response["mesh_sha256"] != digest(&bytes) {
        return Err("VOXEL_CLIENT_RESPONSE_INVALID".into());
    }
    // Inspection is validation of the bounded structure, not geometry admission.
    let topology = mesh_topology::inspect(&mesh)?;
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if destination.file_name().is_none() {
        return Err("VOXEL_CLIENT_DESTINATION_INVALID".into());
    }
    let staging = parent.join(format!(".gendesign-voxel-{}.tmp", id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staging)
        .map_err(|e| e.to_string())?;
    let result: Result<(), String> = (|| {
        file.write_all(&bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        fs::hard_link(&staging, destination).map_err(|e| e.to_string())?;
        Ok(())
    })();
    let _ = fs::remove_file(&staging);
    result?;
    Ok(
        json!({"project_id":project,"revision_id":revision,"object_id":object_id,"grid_dimensions":grid,"spacing_m":spacing,"mesh_sha256":digest(&bytes),"source_surface_sha256":response["source_surface_sha256"],"face_map_sha256":response["face_map_sha256"],"topology":topology,"path":destination.to_string_lossy(),"analysis_admitted":false,"qualification":"research_only_unqualified","status":"mesh_file_created"}),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn checks_response_and_refuses_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let project = id();
        let revision = id();
        let mesh = json!({"nodes_m":[[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[0.,0.,1.],[1.,0.,1.],[1.,1.,1.],[0.,1.,1.]],"cells":[[0,1,2,3,4,5,6,7]]});
        let m: HexMesh = serde_json::from_value(mesh.clone()).unwrap();
        let reply = json!({"project_id":project,"revision_id":revision,"object_id":2,"max_spacing_m":1.,"requested_grid_dimensions":[1,1,1],"analysis_admitted":false,"qualification":"research_only_unqualified","source_surface_sha256":"a".repeat(64),"face_map_sha256":"b".repeat(64),"mesh_sha256":digest(&canonical(&m).unwrap()),"voxel":{"grid_dimensions":[1,1,1],"spacing_m":[1.,1.,1.],"analysis_ready":false,"mesh":mesh},"index_diagnostics":{"analysis_ready":false,"conservative_bound_proven":false}});
        let output = dir.path().join("mesh.json");
        let run = |destination: &Path, r: Value| {
            generate_to_file(
                &project,
                &revision,
                2,
                1.,
                Some([1, 1, 1]),
                destination,
                |req| {
                    assert!(matches!(
                        req,
                        Request::ResearchVoxelMeshIndexed {
                            experimental_unqualified: true,
                            heuristic_index_acknowledged: true,
                            ..
                        }
                    ));
                    Ok(r)
                },
            )
        };
        let result = run(&output, reply.clone()).unwrap();
        assert_eq!(result["mesh_sha256"], digest(&fs::read(&output).unwrap()));
        assert!(run(&output, reply.clone()).is_err());
        for (key, value) in [
            ("analysis_admitted", json!(true)),
            ("project_id", json!(id())),
            ("mesh_sha256", json!("0".repeat(64))),
        ] {
            let mut bad = reply.clone();
            bad[key] = value;
            let path = dir.path().join(format!("bad-{key}"));
            assert!(run(&path, bad).is_err());
            assert!(!path.exists());
        }
        let mut bad = reply.clone();
        bad["index_diagnostics"]["conservative_bound_proven"] = json!(true);
        assert!(run(&dir.path().join("bad-index"), bad).is_err());
    }
}
