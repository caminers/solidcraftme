//! Compose captured-cuboid boundary derivation and non-admitting input preparation.
use crate::{research_prepare_client, research_rectilinear_client};
use gendesign_analysis::rectilinear;
use gendesign_contracts::{
    MAX_ARTIFACT, Request, ResearchHexMesh, ResearchPreparation, ResearchPreparationCase,
    canonical, digest,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{fs::File, io::Read, path::Path};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CuboidPreparation {
    pub schema_version: u32,
    /// Embed and verify the captured surface for a pre-solve cuboid guard.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub include_captured_cuboid_guard: bool,
    pub material: Value,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "gendesign_contracts::research_mesh_policy::deserialize_present"
    )]
    pub mesh_screen_policy:
        Option<gendesign_contracts::research_mesh_policy::ResearchMeshScreenPolicy>,
    pub surface_weld_tolerance_m: f64,
    pub plane_tolerance_m: f64,
    pub moment_origin_m: [f64; 3],
    pub cases: Vec<CuboidPreparationCase>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CuboidPreparationCase {
    pub name: String,
    pub load_case_name: String,
    pub support_case_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer_policy: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_policy: Option<Value>,
}
/// Read bounded explicit preparation settings.
pub fn read_spec(path: &Path) -> Result<CuboidPreparation, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|e| e.to_string())?
        .take(2 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.is_empty() || bytes.len() > 2 * 1024 * 1024 {
        return Err("CUBOID_PREPARATION_SPEC_LIMIT".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}
type DerivedFace = (Vec<[usize; 4]>, [f64; 3], [f64; 3], [f64; 3]);

/// Derive two captured boundaries per case, then save the prepared input.
/// This assumes the mesh file and destination directory are not modified concurrently.
/// Service claims are not authenticated and none of this qualifies analysis.
pub fn prepare_to_file<F>(
    project: &str,
    revision: &str,
    mesh_path: &Path,
    spec: CuboidPreparation,
    destination: &Path,
    mut send: F,
) -> Result<Value, String>
where
    F: FnMut(&Request) -> Result<Value, String>,
{
    if spec.schema_version != 1
        || spec.cases.is_empty()
        || spec.cases.len() > 64
        || !spec.surface_weld_tolerance_m.is_finite()
        || spec.surface_weld_tolerance_m <= 0.
        || !spec.plane_tolerance_m.is_finite()
        || spec.plane_tolerance_m <= 0.
        || spec.moment_origin_m.iter().any(|v| !v.is_finite())
    {
        return Err("CUBOID_PREPARATION_SPEC_INVALID".into());
    }
    let mut bytes = Vec::new();
    File::open(mesh_path)
        .map_err(|e| e.to_string())?
        .take(MAX_ARTIFACT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.is_empty() || bytes.len() > MAX_ARTIFACT {
        return Err("CUBOID_PREPARATION_MESH_LIMIT".into());
    }
    let mesh: ResearchHexMesh = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let hex = gendesign_analysis::fem::HexMesh {
        nodes_m: mesh.nodes_m.clone(),
        cells: mesh.cells.clone(),
    };
    let bounds = rectilinear::inspect(&hex)?;
    let mesh_hash = digest(&canonical(&mesh)?);
    let spec_hash = digest(&canonical(&spec)?);
    let mut prepared = Vec::with_capacity(spec.cases.len());
    let mut context: Option<(Value, Value, Value)> = None;
    for case in &spec.cases {
        let mut derive = |name: &str| -> Result<DerivedFace, String> {
            let response =
                research_rectilinear_client::derive(project, revision, name, mesh_path, |req| {
                    send(req)
                })?;
            let b = &response["boundary"];
            if response["mesh_sha256"] != mesh_hash {
                return Err("CUBOID_PREPARATION_MESH_CHANGED".into());
            }
            let identity = (
                response["face_map_sha256"].clone(),
                b["source_surface_sha256"].clone(),
                b["object_id"].clone(),
            );
            if context.as_ref().is_some_and(|old| old != &identity) {
                return Err("CUBOID_PREPARATION_SOURCE_MISMATCH".into());
            }
            context = Some(identity);
            let axis = b["axis"]
                .as_u64()
                .ok_or("CUBOID_PREPARATION_RESPONSE_INVALID")? as usize;
            let side = b["positive_side"]
                .as_bool()
                .ok_or("CUBOID_PREPARATION_RESPONSE_INVALID")?;
            let faces: Vec<[usize; 4]> = serde_json::from_value(b["mesh_faces"].clone())
                .map_err(|_| "CUBOID_PREPARATION_RESPONSE_INVALID")?;
            let plane = if side {
                bounds.bounds_max_m[axis]
            } else {
                bounds.bounds_min_m[axis]
            };
            const FACES: [[usize; 4]; 6] = [
                [3, 0, 4, 7],
                [1, 2, 6, 5],
                [0, 1, 5, 4],
                [2, 3, 7, 6],
                [0, 3, 2, 1],
                [4, 5, 6, 7],
            ];
            let order = FACES[axis * 2 + usize::from(side)];
            let expected: Vec<[usize; 4]> = hex
                .cells
                .iter()
                .map(|c| order.map(|i| c[i]))
                .filter(|f| f.iter().all(|i| hex.nodes_m[*i][axis] == plane))
                .collect();
            if faces != expected || faces.is_empty() {
                return Err("CUBOID_PREPARATION_BOUNDARY_MISMATCH".into());
            }
            let origin = hex.nodes_m[faces[0][0]];
            let mut u = [0.; 3];
            let mut v = [0.; 3];
            u[(axis + 1) % 3] = 1.;
            v[(axis + 2) % 3] = 1.;
            Ok((faces, origin, u, v))
        };
        let (load_faces, load_origin, load_u, load_v) = derive(&case.load_case_name)?;
        let (support_faces, support_origin, support_u, support_v) =
            derive(&case.support_case_name)?;
        let mut load = json!({"schema_version":1,"mesh_faces":load_faces,"load_case_name":case.load_case_name,"surface_weld_tolerance_m":spec.surface_weld_tolerance_m,"plane_origin_m":load_origin,"plane_u":load_u,"plane_v":load_v,"plane_tolerance_m":spec.plane_tolerance_m,"moment_origin_m":spec.moment_origin_m});
        let mut support = json!({"schema_version":1,"mesh_faces":support_faces,"support_case_name":case.support_case_name,"surface_weld_tolerance_m":spec.surface_weld_tolerance_m,"plane_origin_m":support_origin,"plane_u":support_u,"plane_v":support_v,"plane_tolerance_m":spec.plane_tolerance_m});
        if let Some(policy) = &case.transfer_policy {
            load["transfer_policy"] = policy.clone();
        }
        if let Some(policy) = &case.coverage_policy {
            support["coverage_policy"] = policy.clone();
        }
        prepared.push(ResearchPreparationCase {
            name: case.name.clone(),
            load,
            support,
        });
    }
    let include_guard = spec.include_captured_cuboid_guard;
    let preparation = ResearchPreparation {
        schema_version: 1,
        mesh,
        material: spec.material,
        mesh_screen_policy: spec.mesh_screen_policy,
        cases: prepared,
    };
    let (face_map, surface, object_id) = context.ok_or("CUBOID_PREPARATION_SOURCE_MISMATCH")?;
    let guard = if include_guard {
        let surface_hash = surface
            .as_str()
            .ok_or("CUBOID_PREPARATION_SOURCE_MISMATCH")?;
        let object = object_id
            .as_u64()
            .ok_or("CUBOID_PREPARATION_SOURCE_MISMATCH")?;
        let artifact = send(&Request::Artifact {
            project_id: project.into(),
            digest: surface_hash.into(),
        })?;
        if artifact["digest"] != surface_hash {
            return Err("CUBOID_GUARD_ARTIFACT_INVALID".into());
        }
        let bytes: Vec<u8> = serde_json::from_value(artifact["bytes"].clone())
            .map_err(|_| "CUBOID_GUARD_ARTIFACT_INVALID")?;
        let guard = gendesign_contracts::research_cuboid_guard::CapturedCuboidGuard {
            schema_version: 1,
            object_id: object,
            require_complete_boundary_replay: true,
            surface_bytes: bytes,
        };
        gendesign_analysis::mesh_policy::enforce_captured_cuboid(&hex, &guard, surface_hash)?;
        Some(serde_json::to_value(guard).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let mut receipt = research_prepare_client::prepare_to_file(
        project,
        revision,
        preparation,
        destination,
        |req| {
            let mut response = send(req)?;
            if response["input_sha256"] != digest(&canonical(&response["input"])?)
                || response["input"].get("captured_cuboid_guard").is_some()
            {
                return Err("CUBOID_PREPARATION_RESPONSE_INVALID".into());
            }
            if response["input"]["source_surface_sha256"] != surface
                || response["input"]["boundary_evidence"]
                    .as_array()
                    .is_none_or(|v| v.iter().any(|e| e["face_map_sha256"] != face_map))
            {
                return Err("CUBOID_PREPARATION_SOURCE_MISMATCH".into());
            }
            if let Some(guard) = &guard {
                response["input"]["captured_cuboid_guard"] = guard.clone();
                let encoded = canonical(&response["input"])?;
                if encoded.len() > MAX_ARTIFACT {
                    return Err("CUBOID_GUARD_INPUT_LIMIT".into());
                }
                response["input_sha256"] = json!(digest(&encoded));
            }
            Ok(response)
        },
    )?;
    receipt["captured_cuboid_guard"] = json!(include_guard);
    receipt["geometry_scope"] = json!("captured_cuboid_tessellation_only");
    receipt["mesh_sha256"] = json!(mesh_hash);
    receipt["parsed_spec_sha256"] = json!(spec_hash);
    receipt["face_map_sha256"] = face_map;
    receipt["source_surface_sha256"] = surface;
    receipt["object_id"] = object_id;
    Ok(receipt)
}
