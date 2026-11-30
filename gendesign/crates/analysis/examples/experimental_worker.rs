//! Isolated research worker for explicit tetrahedral cases, with manifest-last
//! publication. It is NOT wired into the service or an approved analysis backend.
use gendesign_analysis::tetra::{TetraCase, solve};
use gendesign_contracts::field::{FieldChunk, FieldManifest, Location, Quantity};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};
const LIMIT: u64 = 128 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema_version: u32,
    revision_id: String,
    source_surface_sha256: String,
    process_sha256: String,
    experimental_unqualified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attempt: Option<Attempt>,
    case: TetraCase,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Attempt {
    job_id: String,
    generation: u64,
}
fn hex(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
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
fn write_field<const N: usize>(
    path: &Path,
    name: &str,
    records: &[[f64; N]],
    quantity: Quantity,
    location: Location,
    mesh_sha256: &str,
    ordering_sha256: &str,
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
        mesh_sha256: mesh_sha256.into(),
        ordering_sha256: ordering_sha256.into(),
        case_id: "experimental-case-1".into(),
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
fn run() -> Result<(), String> {
    gendesign_analysis::worker_parent::arm_if_supervised()?;
    let mut args = env::args().skip(1);
    let input = args.next().ok_or("input path missing")?;
    let dest = args.next().ok_or("output directory missing")?;
    let path = Path::new(&dest);
    let input_bytes = gendesign_analysis::worker_input::read_file(
        Path::new(&input),
        LIMIT,
        "WORKER_INPUT_LIMIT",
    )?;
    let request: Request = serde_json::from_slice(&input_bytes).map_err(|e| e.to_string())?;
    if request.schema_version != 1
        || request.revision_id.is_empty()
        || request.revision_id.len() > 128
        || !hex(&request.source_surface_sha256)
        || !hex(&request.process_sha256)
        || !request.experimental_unqualified
        || request
            .attempt
            .as_ref()
            .is_some_and(|a| !gendesign_contracts::valid_id(&a.job_id) || a.generation == 0)
    {
        return Err("WORKER_REQUEST_INVALID".into());
    }
    fs::create_dir(path).map_err(|e| format!("WORKER_DESTINATION: {e}"))?;
    let solved = solve(&request.case)?;
    if solved.fields.len() != request.case.mesh.cells.len()
        || solved.fields.iter().enumerate().any(|(i, f)| f.cell != i)
    {
        return Err("WORKER_FIELD_ORDER_INVALID".into());
    }
    let mesh = serde_json::to_vec(&request.case.mesh).map_err(|e| e.to_string())?;
    let ordering = serde_json::to_vec(&serde_json::json!({"schema_version":1,"mesh_format":"tetra_mesh_json_v1","node_records":"nodes_m array order, zero-based","integration_point_records":"cells array order, one constant-strain point at tetrahedron centroid per cell","coordinates":"part frame, metres","cell_node_indices":"zero-based indices into nodes_m"})).map_err(|e| e.to_string())?;
    if mesh.len() > gendesign_contracts::MAX_ARTIFACT {
        return Err("WORKER_MESH_ARTIFACT_LIMIT".into());
    }
    exclusive(&path.join("mesh.json"), &mesh)?;
    exclusive(&path.join("ordering.json"), &ordering)?;
    let mesh_hash = hash(&mesh);
    let ordering_hash = hash(&ordering);
    let strains: Vec<_> = solved.fields.iter().map(|f| f.strain).collect();
    let stresses: Vec<_> = solved.fields.iter().map(|f| f.stress_pa).collect();
    let displacement = write_field(
        path,
        "displacement",
        &solved.displacement_m,
        Quantity::Displacement,
        Location::Node,
        &mesh_hash,
        &ordering_hash,
    )?;
    let reaction = write_field(
        path,
        "reaction",
        &solved.reactions_n,
        Quantity::Reaction,
        Location::Node,
        &mesh_hash,
        &ordering_hash,
    )?;
    let strain = write_field(
        path,
        "strain",
        &strains,
        Quantity::Strain,
        Location::IntegrationPoint,
        &mesh_hash,
        &ordering_hash,
    )?;
    let stress = write_field(
        path,
        "stress",
        &stresses,
        Quantity::Stress,
        Location::IntegrationPoint,
        &mesh_hash,
        &ordering_hash,
    )?;
    let fields = serde_json::to_vec(&solved).map_err(|e| e.to_string())?;
    if fields.len() as u64 > LIMIT {
        return Err("WORKER_OUTPUT_LIMIT".into());
    }
    let fields_sha = hash(&fields);
    exclusive(&path.join("fields.json"), &fields)?;
    let summary = serde_json::json!({"schema_version":1,"free_relative_residual":solved.relative_residual,"force_imbalance_n":solved.force_imbalance_n,"moment_imbalance_nm":solved.moment_imbalance_nm,"strain_energy_j":solved.strain_energy_j,"applied_work_j":solved.applied_work_j,"constraint_work_j":solved.constraint_work_j,"energy_balance_error_j":solved.energy_balance_error_j,"iterations":solved.iterations});
    let summary_bytes = serde_json::to_vec(&summary).map_err(|e| e.to_string())?;
    exclusive(&path.join("summary.json"), &summary_bytes)?;
    let manifest = serde_json::json!({"schema_version":1,"revision_id":request.revision_id,"input_sha256":hash(&input_bytes),"attempt":request.attempt,"source_surface_sha256":request.source_surface_sha256,"process_sha256":request.process_sha256,"fields_sha256":fields_sha,"fields_bytes":fields.len(),"mesh_sha256":mesh_hash,"ordering_sha256":ordering_hash,"summary_sha256":hash(&summary_bytes),"chunked_fields":{"displacement":displacement,"reaction":reaction,"strain":strain,"stress":stress},"backend":"experimental-rust-tetra-v1","numerical_evidence":"unqualified","manufacturing_evidence":"not_run","physical_evidence":"not_run","geometry_mapping":"unqualified","calibration":"unverified","free_relative_residual":solved.relative_residual});
    let bytes = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    let pending = path.join(".manifest.pending");
    exclusive(&pending, &bytes)?;
    fs::hard_link(&pending, path.join("manifest.json")).map_err(|e| e.to_string())?;
    fs::remove_file(pending).map_err(|e| e.to_string())?;
    fs::File::open(path)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())?;
    println!("{}", manifest);
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
