//! Verify and publish an experimental cuboid mesh received from a service.
use gendesign_analysis::{fem::HexMesh, rectilinear};
use gendesign_contracts::{MAX_ARTIFACT, Request, canonical, digest, id, valid_digest, valid_id};
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

/// Verify the response before atomically creating a new mesh file. A successful
/// file contains canonical mesh JSON whose digest is returned in the receipt.
/// The surface and face-map identities are service claims, not authenticated.
pub fn generate_to_file<F>(
    project: &str,
    revision: &str,
    object_id: u64,
    divisions: [usize; 3],
    destination: &Path,
    send: F,
) -> Result<Value, String>
where
    F: FnOnce(&Request) -> Result<Value, String>,
{
    if !valid_id(project) || !valid_id(revision) || divisions.contains(&0) {
        return Err("CUBOID_CLIENT_INPUT_INVALID".into());
    }
    let count = divisions
        .into_iter()
        .try_fold(1usize, |a, b| a.checked_mul(b))
        .ok_or("CUBOID_CLIENT_LIMIT")?;
    let nodes = divisions
        .into_iter()
        .try_fold(1usize, |a, b| {
            b.checked_add(1).and_then(|n| a.checked_mul(n))
        })
        .ok_or("CUBOID_CLIENT_LIMIT")?;
    if count > 120_000 || nodes > 135_000 {
        return Err("CUBOID_CLIENT_LIMIT".into());
    }
    let req = Request::ResearchCuboidMesh {
        project_id: project.into(),
        revision_id: revision.into(),
        object_id,
        divisions,
    };
    let response = send(&req)?;
    if response.get("tessellation_partition").is_some_and(|v| {
        v.as_str() != Some(gendesign_analysis::rectilinear::CUBOID_TESSELLATION_PARTITION)
    }) {
        return Err("CUBOID_CLIENT_RESPONSE_INVALID".into());
    }
    if response["project_id"] != project
        || response["revision_id"] != revision
        || response["object_id"].as_u64() != Some(object_id)
        || response["divisions"] != json!(divisions)
        || response["analysis_admitted"] != false
        || response["qualification"] != "research_only_unqualified"
        || response["source_surface_sha256"]
            .as_str()
            .is_none_or(|v| !valid_digest(v))
        || response["face_map_sha256"]
            .as_str()
            .is_none_or(|v| !valid_digest(v))
    {
        return Err("CUBOID_CLIENT_RESPONSE_INVALID".into());
    }
    let m = &response["mesh"];
    if m["nodes_m"].as_array().is_none_or(|a| a.len() != nodes)
        || m["cells"].as_array().is_none_or(|a| a.len() != count)
    {
        return Err("CUBOID_CLIENT_RESPONSE_INVALID".into());
    }
    let mesh: HexMesh =
        serde_json::from_value(m.clone()).map_err(|_| "CUBOID_CLIENT_RESPONSE_INVALID")?;
    let partition = rectilinear::inspect(&mesh)?;
    if partition.grid_cells != divisions {
        return Err("CUBOID_CLIENT_RESPONSE_INVALID".into());
    }
    let bytes = canonical(&mesh)?;
    if bytes.len() > MAX_ARTIFACT || response["mesh_sha256"] != digest(&bytes) {
        return Err("CUBOID_CLIENT_RESPONSE_INVALID".into());
    }
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if destination.file_name().is_none() {
        return Err("CUBOID_CLIENT_DESTINATION_INVALID".into());
    }
    let staging = parent.join(format!(".gendesign-mesh-{}.tmp", id()));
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
    // This unique staging file belongs to this call; never remove destination.
    let _ = fs::remove_file(&staging);
    result?;
    Ok(
        json!({"project_id":project,"revision_id":revision,"object_id":object_id,"divisions":divisions,"mesh_sha256":digest(&bytes),"source_surface_sha256":response["source_surface_sha256"],"face_map_sha256":response["face_map_sha256"],"tessellation_partition":response.get("tessellation_partition"),"path":destination.to_string_lossy(),"analysis_admitted":false,"qualification":"research_only_unqualified","status":"mesh_file_created"}),
    )
}

/// Create a nonuniform research cuboid mesh and verify every requested plane.
pub fn generate_with_fractions_to_file<F>(
    project: &str,
    revision: &str,
    object_id: u64,
    fractions: [Vec<f64>; 3],
    destination: &Path,
    send: F,
) -> Result<Value, String>
where
    F: FnOnce(&Request) -> Result<Value, String>,
{
    for axis in &fractions {
        if axis.len() < 2
            || axis.len() > 120_001
            || axis.first() != Some(&0.)
            || axis.last() != Some(&1.)
            || axis.iter().any(|x| !x.is_finite() || *x < 0. || *x > 1.)
            || axis.windows(2).any(|v| v[0] >= v[1])
        {
            return Err("CUBOID_CLIENT_FRACTIONS_INVALID".into());
        }
    }
    let divisions = fractions.each_ref().map(|v| v.len() - 1);
    let request = Request::ResearchCuboidMeshWithFractions {
        project_id: project.into(),
        revision_id: revision.into(),
        object_id,
        fractions: fractions.clone(),
    };
    let mut receipt =
        generate_to_file(project, revision, object_id, divisions, destination, |_| {
            let response = send(&request)?;
            if response["fractions"] != json!(fractions) {
                return Err("CUBOID_CLIENT_FRACTIONS_MISMATCH".into());
            }
            let mesh: HexMesh = serde_json::from_value(response["mesh"].clone())
                .map_err(|_| "CUBOID_CLIENT_RESPONSE_INVALID")?;
            let grid = rectilinear::inspect(&mesh)?;
            for axis in 0..3 {
                let lo = grid.bounds_min_m[axis];
                let hi = grid.bounds_max_m[axis];
                let span = hi - lo;
                if !span.is_finite() || span <= 0. {
                    return Err("CUBOID_CLIENT_FRACTIONS_MISMATCH".into());
                }
                let mut actual: Vec<f64> = mesh
                    .nodes_m
                    .iter()
                    .map(|p| if p[axis] == 0. { 0. } else { p[axis] })
                    .collect();
                actual.sort_unstable_by(f64::total_cmp);
                actual.dedup();
                let expected: Vec<f64> = fractions[axis]
                    .iter()
                    .enumerate()
                    .map(|(i, f)| {
                        if i == 0 {
                            lo
                        } else if i + 1 == fractions[axis].len() {
                            hi
                        } else {
                            lo + span * f
                        }
                    })
                    .collect();
                if actual != expected {
                    return Err("CUBOID_CLIENT_FRACTIONS_MISMATCH".into());
                }
            }
            Ok(response)
        })?;
    receipt["fractions"] = json!(fractions);
    Ok(receipt)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn verifies_nonuniform_planes_and_rejects_misleading_reply() {
        let dir = tempfile::tempdir().unwrap();
        let project = id();
        let revision = id();
        let fractions = [vec![0., 0.25, 1.], vec![0., 1.], vec![0., 1.]];
        let mesh = json!({"nodes_m":[[0.,0.,0.],[0.25,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.25,1.,0.],[1.,1.,0.],[0.,0.,1.],[0.25,0.,1.],[1.,0.,1.],[0.,1.,1.],[0.25,1.,1.],[1.,1.,1.]],"cells":[[0,1,4,3,6,7,10,9],[1,2,5,4,7,8,11,10]]});
        let respond = |req: &Request| -> Result<Value, String> {
            let Request::ResearchCuboidMeshWithFractions {
                project_id,
                revision_id,
                object_id,
                fractions,
            } = req
            else {
                return Err("bad".into());
            };
            let m: HexMesh = serde_json::from_value(mesh.clone()).map_err(|e| e.to_string())?;
            Ok(
                json!({"project_id":project_id,"revision_id":revision_id,"object_id":object_id,"divisions":[2,1,1],"fractions":fractions,"mesh":mesh,"mesh_sha256":digest(&canonical(&m)?),"source_surface_sha256":"a".repeat(64),"face_map_sha256":"b".repeat(64),"analysis_admitted":false,"qualification":"research_only_unqualified"}),
            )
        };
        let good = dir.path().join("good.json");
        let receipt = generate_with_fractions_to_file(
            &project,
            &revision,
            2,
            fractions.clone(),
            &good,
            respond,
        )
        .unwrap();
        assert_eq!(receipt["fractions"], json!(fractions));
        assert!(
            generate_with_fractions_to_file(
                &project,
                &revision,
                2,
                fractions.clone(),
                &good,
                respond
            )
            .is_err()
        );
        let bad = dir.path().join("bad.json");
        let different = [vec![0., 0.5, 1.], vec![0., 1.], vec![0., 1.]];
        assert!(
            generate_with_fractions_to_file(&project, &revision, 2, different, &bad, respond)
                .is_err()
        );
        assert!(!bad.exists());
        let invalid = [vec![0., 0.25, 0.25, 1.], vec![0., 1.], vec![0., 1.]];
        assert!(
            generate_with_fractions_to_file(&project, &revision, 2, invalid, &bad, respond)
                .is_err()
        );
    }
    #[test]
    fn verifies_response_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("mesh.json");
        let p = id();
        let r = id();
        let mesh = json!({"nodes_m":[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[1.,1.,0.],[0.,0.,1.],[1.,0.,1.],[0.,1.,1.],[1.,1.,1.]],"cells":[[0,1,3,2,4,5,7,6]]});
        let respond = |req: &Request| -> Result<Value, String> {
            let Request::ResearchCuboidMesh {
                project_id,
                revision_id,
                object_id,
                divisions,
            } = req
            else {
                return Err("bad".into());
            };
            let m: HexMesh = serde_json::from_value(mesh.clone()).map_err(|e| e.to_string())?;
            Ok(
                json!({"project_id":project_id,"revision_id":revision_id,"object_id":object_id,"divisions":divisions,"mesh":mesh,"mesh_sha256":digest(&canonical(&m)?),"source_surface_sha256":"a".repeat(64),"face_map_sha256":"b".repeat(64),"analysis_admitted":false,"qualification":"research_only_unqualified"}),
            )
        };
        let result = generate_to_file(&p, &r, 2, [1, 1, 1], &output, respond).unwrap();
        assert_eq!(result["mesh_sha256"], digest(&fs::read(&output).unwrap()));
        assert!(result["tessellation_partition"].is_null());
        let classified = dir.path().join("classified.json");
        let result = generate_to_file(&p, &r, 2, [1, 1, 1], &classified, |req| {
            let mut v = respond(req)?;
            v["tessellation_partition"] =
                json!(gendesign_analysis::rectilinear::CUBOID_TESSELLATION_PARTITION);
            Ok(v)
        })
        .unwrap();
        assert_eq!(
            result["tessellation_partition"],
            gendesign_analysis::rectilinear::CUBOID_TESSELLATION_PARTITION
        );
        assert!(generate_to_file(&p, &r, 2, [1, 1, 1], &output, respond).is_err());
        let invalid = dir.path().join("invalid.json");
        assert!(
            generate_to_file(&p, &r, 2, [1, 1, 1], &invalid, |req| {
                let mut v = respond(req)?;
                v["analysis_admitted"] = json!(true);
                Ok(v)
            })
            .is_err()
        );
        assert!(!invalid.exists());
        assert!(
            generate_to_file(&p, &r, 2, [1, 1, 1], &invalid, |req| {
                let mut v = respond(req)?;
                v["tessellation_partition"] = json!("unsupported");
                Ok(v)
            })
            .is_err()
        );
        assert!(!invalid.exists());
        assert!(
            generate_to_file(&p, &r, 2, [1, 1, 1], &invalid, |req| {
                let mut v = respond(req)?;
                v["mesh"]["cells"][0][0] = json!(999);
                Ok(v)
            })
            .is_err()
        );
        assert!(!invalid.exists());
    }
}
