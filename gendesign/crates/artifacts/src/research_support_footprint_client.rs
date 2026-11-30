//! Verify a project-scoped support-footprint reply for a preparation file.
use gendesign_contracts::{
    MAX_REQUEST, Request, ResearchSupportFootprintRequest, canonical, digest, valid_digest,
    valid_id,
};
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};

/// Uses a specific case from a standard research-preparation file. Reported
/// distances remain service claims about a captured tessellation, not CAD proof.
pub fn inspect_preparation_file<F>(
    project: &str,
    revision: &str,
    path: &Path,
    case_name: &str,
    send: F,
) -> Result<Value, String>
where
    F: FnOnce(&Request) -> Result<Value, String>,
{
    if !valid_id(project) || !valid_id(revision) || case_name.is_empty() || case_name.len() > 256 {
        return Err("FOOTPRINT_CLIENT_INPUT_INVALID".into());
    }
    let preparation = crate::research_prepare_client::read_preparation(path)?;
    if preparation.schema_version != 1 || preparation.cases.len() > 64 {
        return Err("FOOTPRINT_CLIENT_INPUT_INVALID".into());
    }
    let cases: Vec<_> = preparation
        .cases
        .iter()
        .filter(|c| c.name == case_name)
        .collect();
    if cases.len() != 1 {
        return Err("FOOTPRINT_CLIENT_CASE_AMBIGUOUS".into());
    }
    let mut support = cases[0].support.clone();
    let obj = support
        .as_object_mut()
        .ok_or("FOOTPRINT_CLIENT_INPUT_INVALID")?;
    if obj.contains_key("mesh") {
        return Err("FOOTPRINT_CLIENT_MESH_AMBIGUOUS".into());
    }
    obj.insert(
        "mesh".into(),
        serde_json::to_value(&preparation.mesh).map_err(|e| e.to_string())?,
    );
    let request: ResearchSupportFootprintRequest =
        serde_json::from_value(support).map_err(|_| "FOOTPRINT_CLIENT_INPUT_INVALID")?;
    if request.schema_version != 1
        || request.mesh.nodes_m.len() > 135_000
        || request.mesh.cells.len() > 120_000
        || request.mesh_faces.is_empty()
        || request.mesh_faces.len() > 100_000
    {
        return Err("FOOTPRINT_CLIENT_INPUT_INVALID".into());
    }
    let mut expected_nodes = BTreeSet::new();
    for face in &request.mesh_faces {
        for &node in face {
            if node >= request.mesh.nodes_m.len() {
                return Err("FOOTPRINT_CLIENT_INPUT_INVALID".into());
            }
            expected_nodes.insert(node);
        }
    }
    let expected_request = digest(&canonical(&request)?);
    let expected_mesh = digest(&canonical(&request.mesh)?);
    let expected_faces = digest(&canonical(&request.mesh_faces)?);
    let wire = Request::ResearchSupportNodeFootprint {
        project_id: project.into(),
        revision_id: revision.into(),
        support_request: Box::new(request.clone()),
    };
    if canonical(&wire)?.len() > MAX_REQUEST {
        return Err("FOOTPRINT_CLIENT_INPUT_LIMIT".into());
    }
    let mut reply = send(&wire)?;
    if reply["project_id"] != project
        || reply["revision_id"] != revision
        || reply["support_case_name"] != request.support_case_name
        || reply["mesh_sha256"] != expected_mesh
        || reply["mesh_faces_sha256"] != expected_faces
        || reply["support_request_sha256"] != expected_request
        || reply["analysis_admitted"] != false
        || reply["qualification"] != "research_only_unqualified"
        || reply["status"] != "planar_support_node_distances_only"
        || ["source_surface_sha256", "face_map_sha256"]
            .iter()
            .any(|k| reply[*k].as_str().is_none_or(|v| !valid_digest(v)))
        || reply["coverage"]["source_surface_sha256"] != reply["source_surface_sha256"]
    {
        return Err("FOOTPRINT_CLIENT_RESPONSE_INVALID".into());
    }
    let list = reply["footprint"]["nodes"]
        .as_array()
        .ok_or("FOOTPRINT_CLIENT_RESPONSE_INVALID")?;
    if list.len() != expected_nodes.len()
        || reply["footprint"]["summary"]["nodes_checked"].as_u64() != Some(list.len() as u64)
    {
        return Err("FOOTPRINT_CLIENT_RESPONSE_INVALID".into());
    }
    let mut max = 0.0_f64;
    let mut worst = *expected_nodes
        .first()
        .ok_or("FOOTPRINT_CLIENT_INPUT_INVALID")?;
    for (entry, node) in list.iter().zip(expected_nodes) {
        let distance = entry["distance_m"]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.)
            .ok_or("FOOTPRINT_CLIENT_RESPONSE_INVALID")?;
        if entry["node"].as_u64() != Some(node as u64) {
            return Err("FOOTPRINT_CLIENT_RESPONSE_INVALID".into());
        }
        if distance > max {
            max = distance;
            worst = node;
        }
    }
    if reply["footprint"]["summary"]["max_distance_m"].as_f64() != Some(max)
        || reply["footprint"]["summary"]["worst_node"].as_u64() != Some(worst as u64)
    {
        return Err("FOOTPRINT_CLIENT_RESPONSE_INVALID".into());
    }
    reply["preparation_path"] = json!(path.to_string_lossy());
    reply["preparation_case_name"] = json!(case_name);
    Ok(reply)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn refuses_wrong_identity_nodes_and_summary() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preparation.json");
        let project = gendesign_contracts::id();
        let revision = gendesign_contracts::id();
        let prep = json!({"schema_version":1,"mesh":{"nodes_m":[[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[0.,0.,1.],[1.,0.,1.],[1.,1.,1.],[0.,1.,1.]],"cells":[[0,1,2,3,4,5,6,7]]},"material":{},"cases":[{"name":"service","load":{},"support":{"schema_version":1,"mesh_faces":[[0,3,2,1]],"support_case_name":"mount","surface_weld_tolerance_m":1e-9,"plane_origin_m":[0.,0.,0.],"plane_u":[1.,0.,0.],"plane_v":[0.,1.,0.],"plane_tolerance_m":1e-9}}]});
        std::fs::write(&path, serde_json::to_vec(&prep).unwrap()).unwrap();
        let reply = |req: &Request| -> Result<Value, String> {
            let Request::ResearchSupportNodeFootprint {
                project_id,
                revision_id,
                support_request,
            } = req
            else {
                return Err("wrong".into());
            };
            let nodes = vec![
                json!({"node":0,"distance_m":0.}),
                json!({"node":1,"distance_m":0.1}),
                json!({"node":2,"distance_m":0.}),
                json!({"node":3,"distance_m":0.}),
            ];
            Ok(
                json!({"project_id":project_id,"revision_id":revision_id,"support_case_name":"mount","mesh_sha256":digest(&canonical(&support_request.mesh)?),"mesh_faces_sha256":digest(&canonical(&support_request.mesh_faces)?),"support_request_sha256":digest(&canonical(support_request)?),"source_surface_sha256":"a".repeat(64),"face_map_sha256":"b".repeat(64),"coverage":{"source_surface_sha256":"a".repeat(64)},"analysis_admitted":false,"qualification":"research_only_unqualified","status":"planar_support_node_distances_only","footprint":{"nodes":nodes,"summary":{"nodes_checked":4,"max_distance_m":0.1,"worst_node":1}}}),
            )
        };
        assert!(inspect_preparation_file(&project, &revision, &path, "service", reply).is_ok());
        for key in ["project", "node", "summary", "digest"] {
            assert!(
                inspect_preparation_file(&project, &revision, &path, "service", |q| {
                    let mut v = reply(q)?;
                    match key {
                        "project" => v["project_id"] = json!(gendesign_contracts::id()),
                        "node" => v["footprint"]["nodes"][1]["node"] = json!(0),
                        "summary" => v["footprint"]["summary"]["max_distance_m"] = json!(0.),
                        _ => v["mesh_sha256"] = json!("0".repeat(64)),
                    };
                    Ok(v)
                })
                .is_err()
            );
        }
        assert!(inspect_preparation_file(&project, &revision, &path, "missing", reply).is_err());
    }
}
