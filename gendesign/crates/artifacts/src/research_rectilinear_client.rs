//! Bounded client for experimental captured-cuboid face derivation.
use gendesign_contracts::{
    MAX_ARTIFACT, Request, ResearchHexMesh, canonical, digest, valid_digest, valid_id,
};
use serde_json::Value;
use std::{collections::BTreeSet, fs::File, io::Read, path::Path};

pub fn derive<F>(
    project: &str,
    revision: &str,
    case: &str,
    mesh_path: &Path,
    send: F,
) -> Result<Value, String>
where
    F: FnOnce(&Request) -> Result<Value, String>,
{
    if !valid_id(project)
        || !valid_id(revision)
        || case.is_empty()
        || case.len() > 128
        || case.chars().any(char::is_control)
    {
        return Err("RECTILINEAR_CLIENT_ID_INVALID".into());
    }
    let mut bytes = Vec::new();
    File::open(mesh_path)
        .map_err(|e| e.to_string())?
        .take(MAX_ARTIFACT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.is_empty() || bytes.len() > MAX_ARTIFACT {
        return Err("RECTILINEAR_CLIENT_MESH_LIMIT".into());
    }
    let mesh: ResearchHexMesh =
        serde_json::from_slice(&bytes).map_err(|_| "RECTILINEAR_CLIENT_MESH_INVALID")?;
    if mesh.nodes_m.len() < 8
        || mesh.nodes_m.len() > 135_000
        || mesh.cells.is_empty()
        || mesh.cells.len() > 120_000
    {
        return Err("RECTILINEAR_CLIENT_MESH_LIMIT".into());
    }
    let expected = digest(&canonical(&mesh)?);
    let node_count = mesh.nodes_m.len();
    let request = Request::ResearchRectilinearFaces {
        project_id: project.into(),
        revision_id: revision.into(),
        case_name: case.into(),
        mesh: Box::new(mesh),
    };
    let response = send(&request)?;
    let boundary = &response["boundary"];
    if response["project_id"] != project
        || response["revision_id"] != revision
        || response["case_name"] != case
        || response["mesh_sha256"] != expected
        || response["analysis_admitted"] != false
        || response["qualification"] != "research_only_unqualified"
        || boundary["analysis_ready"] != false
        || response["face_map_sha256"]
            .as_str()
            .is_none_or(|s| !valid_digest(s))
        || boundary["source_surface_sha256"]
            .as_str()
            .is_none_or(|s| !valid_digest(s))
        || boundary["axis"].as_u64().is_none_or(|n| n > 2)
        || !boundary["positive_side"].is_boolean()
        || boundary["object_id"].as_u64().is_none()
        || boundary["face_index"].as_u64().is_none()
    {
        return Err("RECTILINEAR_CLIENT_RESPONSE_INVALID".into());
    }
    let faces: Vec<[usize; 4]> = serde_json::from_value(boundary["mesh_faces"].clone())
        .map_err(|_| "RECTILINEAR_CLIENT_RESPONSE_INVALID")?;
    if faces.is_empty() || faces.len() > 100_000 {
        return Err("RECTILINEAR_CLIENT_RESPONSE_INVALID".into());
    }
    let mut seen = BTreeSet::new();
    for face in faces {
        let mut key = face;
        key.sort_unstable();
        if key[3] >= node_count || key.windows(2).any(|w| w[0] == w[1]) || !seen.insert(key) {
            return Err("RECTILINEAR_CLIENT_RESPONSE_INVALID".into());
        }
    }
    Ok(response)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn validates_mesh_and_response_identity() {
        let root = std::env::temp_dir().join(format!(
            "gendesign-rectilinear-{}",
            gendesign_contracts::id()
        ));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("mesh.json");
        let mesh = json!({"nodes_m":[[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]],"cells":[[0,1,2,3,4,5,6,7]]});
        std::fs::write(&path, serde_json::to_vec(&mesh).unwrap()).unwrap();
        let project = gendesign_contracts::id();
        let revision = gendesign_contracts::id();
        let respond = |r: &Request| -> Result<Value, String> {
            let Request::ResearchRectilinearFaces {
                project_id,
                revision_id,
                case_name,
                mesh,
            } = r
            else {
                return Err("REQUEST_INVALID".into());
            };
            Ok(
                json!({"project_id":project_id,"revision_id":revision_id,"case_name":case_name,"mesh_sha256":digest(&canonical(mesh)?),"face_map_sha256":"a".repeat(64),"analysis_admitted":false,"qualification":"research_only_unqualified","boundary":{"analysis_ready":false,"source_surface_sha256":"b".repeat(64),"axis":0,"positive_side":false,"object_id":1,"face_index":2,"mesh_faces":[[0,3,7,4]]}}),
            )
        };
        assert!(derive(&project, &revision, "load", &path, respond).is_ok());
        assert!(
            derive(&project, &revision, "load", &path, |r| {
                let mut v = respond(r)?;
                v["analysis_admitted"] = json!(true);
                Ok(v)
            })
            .is_err()
        );
        assert!(
            derive(&project, &revision, "load", &path, |r| {
                let mut v = respond(r)?;
                v["mesh_sha256"] = json!("0".repeat(64));
                Ok(v)
            })
            .is_err()
        );
        assert!(
            derive(&project, &revision, "load", &path, |r| {
                let mut v = respond(r)?;
                v["boundary"]["mesh_faces"] = json!([[0, 0, 7, 4]]);
                Ok(v)
            })
            .is_err()
        );
        assert!(derive("bad", &revision, "load", &path, respond).is_err());
        std::fs::write(&path, b"{\"nodes_m\":[],\"cells\":[],\"extra\":true}").unwrap();
        assert!(derive(&project, &revision, "load", &path, respond).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
