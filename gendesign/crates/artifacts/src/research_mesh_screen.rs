//! Unqualified pre-solve screening of a caller-supplied Hex8 mesh.
use gendesign_analysis::{exact_jacobian, fem::HexMesh, mesh_topology, near_nodes};
use gendesign_contracts::{MAX_ARTIFACT, canonical, digest};
use serde_json::{Value, json};
use std::path::Path;

/// Screen exact bytes; no CAD, boundary, material or analysis admission is implied.
pub fn inspect(raw: &[u8], tolerance: f64) -> Result<Value, String> {
    if raw.is_empty() || raw.len() > MAX_ARTIFACT {
        return Err("RESEARCH_MESH_INPUT_LIMIT".into());
    }
    let mesh: HexMesh = serde_json::from_slice(raw).map_err(|_| "RESEARCH_MESH_INVALID")?;
    let topology = mesh_topology::inspect(&mesh)?;
    let near = near_nodes::inspect(&mesh, tolerance)?;
    let result = exact_jacobian::inspect(&mesh)?;
    let passed = topology.combinatorial_checks_passed
        && topology.exact_coincident_extra_nodes == 0
        && near.exact_pairs == 0
        && near.nonzero_pairs_within_tolerance == 0
        && result.inconclusive_cells == 0;
    Ok(
        json!({"schema_version":1,"input_sha256":digest(raw),"mesh_sha256":digest(&canonical(&mesh)?),
        "result":result,"topology":topology,"near_nodes":near,"screen_passed":passed,"analysis_admitted":false,
        "qualification":"research_only_unqualified","limitations":[
        "exact positive Jacobian is a local sign check, not global mesh injectivity or intersection proof",
        "near-node tolerance is caller-supplied and may flag intentional small features",
        "no CAD correspondence, boundary transfer, material or physical calibration is established"]}),
    )
}

/// Bound the actual read; the input may change concurrently and is not authenticated.
pub fn inspect_file(path: &Path, tolerance: f64) -> Result<Value, String> {
    let raw = gendesign_analysis::worker_input::read_file(
        path,
        MAX_ARTIFACT as u64,
        "RESEARCH_MESH_INPUT_LIMIT",
    )?;
    inspect(&raw, tolerance)
}
