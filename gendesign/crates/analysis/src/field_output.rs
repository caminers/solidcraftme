//! Shared Hex8 binary64 output encoding; this does not grant engineering admission.
use crate::fem::{ElasticCase, ElasticSolution};
use gendesign_contracts::field::{FieldChunk, FieldManifest, Location, Quantity};
use std::{fs::OpenOptions, io::Write, path::Path};
fn hash(bytes: &[u8]) -> String {
    gendesign_contracts::digest(bytes)
}
fn exclusive(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    f.write_all(bytes)
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())
}
// Keep chunks comfortably below the service's artifact cap. Each chunk consists
// solely of complete records, and is checked against its manifest before publish.
struct FieldIdentity<'a> {
    mesh: &'a str,
    ordering: &'a str,
    case_id: &'a str,
}
fn write_field<const N: usize>(
    path: &Path,
    name: &str,
    records: &[[f64; N]],
    quantity: Quantity,
    location: Location,
    identity: &FieldIdentity<'_>,
) -> Result<serde_json::Value, String> {
    let per_chunk = (1024 * 1024) / (N * 8);
    let mut chunks = Vec::new();
    let mut payloads = Vec::new();
    for (i, group) in records.chunks(per_chunk).enumerate() {
        let mut bytes = Vec::with_capacity(group.len() * N * 8);
        for record in group {
            for value in record {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        chunks.push(FieldChunk {
            start_record: (i * per_chunk) as u64,
            record_count: group.len() as u64,
            sha256: hash(&bytes),
            bytes: bytes.len() as u64,
        });
        payloads.push(bytes);
    }
    let manifest = FieldManifest {
        schema_version: 1,
        mesh_sha256: identity.mesh.into(),
        ordering_sha256: identity.ordering.into(),
        case_id: identity.case_id.into(),
        quantity,
        location,
        record_count: records.len() as u64,
        chunks,
    };
    manifest.validate()?;
    for (i, bytes) in payloads.iter().enumerate() {
        manifest.verify_chunk(i, bytes)?;
        exclusive(&path.join(format!("{name}-{i:06}.bin")), bytes)?;
    }
    let bytes = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    exclusive(&path.join(format!("{name}.manifest.json")), &bytes)?;
    Ok(serde_json::json!({"file":format!("{name}.manifest.json"),"sha256":hash(&bytes)}))
}

pub struct WrittenFields {
    pub mesh_sha256: String,
    pub ordering_sha256: String,
    pub summary_sha256: String,
    pub chunked_fields: serde_json::Value,
}
pub fn write_solution(
    path: &Path,
    case: &ElasticCase,
    solved: &ElasticSolution,
    case_id: &str,
) -> Result<WrittenFields, String> {
    write_solution_limited(
        path,
        case,
        solved,
        case_id,
        gendesign_contracts::MAX_ARTIFACT,
    )
}
/// As `write_solution`, with an explicit mesh-file cap (the versioned analysis
/// worker uses the separate analysis artifact cap). Encoding is unchanged.
pub fn write_solution_limited(
    path: &Path,
    case: &ElasticCase,
    solved: &ElasticSolution,
    case_id: &str,
    max_mesh_bytes: usize,
) -> Result<WrittenFields, String> {
    let g = 0.5773502691896258_f64;
    if solved.fields.len() != case.mesh.cells.len() * 8
        || solved.fields.iter().enumerate().any(|(i, f)| {
            let expected = [
                if (i % 8) / 4 == 0 { -g } else { g },
                if (i % 4) / 2 == 0 { -g } else { g },
                if i % 2 == 0 { -g } else { g },
            ];
            f.cell != i / 8 || f.natural_coordinates != expected
        })
    {
        return Err("WORKER_FIELD_ORDER_INVALID".into());
    }
    let mesh = serde_json::to_vec(&case.mesh).map_err(|e| e.to_string())?;
    let ordering = ordering_bytes()?;
    if mesh.len() > max_mesh_bytes {
        return Err("WORKER_MESH_ARTIFACT_LIMIT".into());
    }
    exclusive(&path.join("mesh.json"), &mesh)?;
    exclusive(&path.join("ordering.json"), &ordering)?;
    let mesh_hash = hash(&mesh);
    let order_hash = hash(&ordering);
    let identity = FieldIdentity {
        mesh: &mesh_hash,
        ordering: &order_hash,
        case_id,
    };
    let strains: Vec<_> = solved.fields.iter().map(|f| f.strain).collect();
    let stresses: Vec<_> = solved.fields.iter().map(|f| f.stress_pa).collect();
    let displacement = write_field(
        path,
        "displacement",
        &solved.displacement_m,
        Quantity::Displacement,
        Location::Node,
        &identity,
    )?;
    let reaction = write_field(
        path,
        "reaction",
        &solved.reactions_n,
        Quantity::Reaction,
        Location::Node,
        &identity,
    )?;
    let strain = write_field(
        path,
        "strain",
        &strains,
        Quantity::Strain,
        Location::IntegrationPoint,
        &identity,
    )?;
    let stress = write_field(
        path,
        "stress",
        &stresses,
        Quantity::Stress,
        Location::IntegrationPoint,
        &identity,
    )?;
    let summary = serde_json::json!({"schema_version":1,"free_relative_residual":solved.free_relative_residual,"force_imbalance_n":solved.force_imbalance_n,"moment_imbalance_nm":solved.moment_imbalance_nm,"strain_energy_j":solved.strain_energy_j,"applied_work_j":solved.applied_work_j,"constraint_work_j":solved.constraint_work_j,"energy_balance_error_j":solved.energy_balance_error_j,"iterations":solved.iterations});
    let summary_bytes = serde_json::to_vec(&summary).map_err(|e| e.to_string())?;
    exclusive(&path.join("summary.json"), &summary_bytes)?;
    Ok(WrittenFields {
        mesh_sha256: mesh_hash,
        ordering_sha256: order_hash,
        summary_sha256: hash(&summary_bytes),
        chunked_fields: serde_json::json!({"displacement":displacement,"reaction":reaction,"strain":strain,"stress":stress}),
    })
}

pub fn ordering_bytes() -> Result<Vec<u8>, String> {
    serde_json::to_vec(&serde_json::json!({"schema_version":1,"mesh_format":"hex8_mesh_json_v1","node_records":"nodes_m array order, zero-based","integration_point_records":"cells array order; x then y then z nested loops, each coordinate [-1/sqrt(3),+1/sqrt(3)]","coordinates":"part frame, metres","cell_node_indices":"zero-based indices into nodes_m"})).map_err(|e|e.to_string())
}
