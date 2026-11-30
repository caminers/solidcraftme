//! Isolated research worker for explicit Hex8 cases, with manifest-last
//! publication. It is NOT wired into the service or an approved analysis backend.
use gendesign_analysis::fem::{ElasticCase, solve_block};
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    case_id: Option<String>,
    case: ElasticCase,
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
pub(crate) fn run_paths(input: &Path, path: &Path) -> Result<(), String> {
    let input_bytes =
        gendesign_analysis::worker_input::read_file(Path::new(input), LIMIT, "WORKER_INPUT_LIMIT")?;
    let request: Request = serde_json::from_slice(&input_bytes).map_err(|e| e.to_string())?;
    if request.schema_version != 1
        || request.revision_id.is_empty()
        || request.revision_id.len() > 128
        || !hex(&request.source_surface_sha256)
        || !hex(&request.process_sha256)
        || request.case_id.as_ref().is_some_and(|v| {
            v.is_empty() || v.len() > 128 || v.trim() != v || v.chars().any(char::is_control)
        })
        || !request.experimental_unqualified
        || request
            .attempt
            .as_ref()
            .is_some_and(|a| !gendesign_contracts::valid_id(&a.job_id) || a.generation == 0)
    {
        return Err("WORKER_REQUEST_INVALID".into());
    }
    fs::create_dir(path).map_err(|e| format!("WORKER_DESTINATION: {e}"))?;
    let solved = solve_block(&request.case)?;
    let case_id = request.case_id.as_deref().unwrap_or("experimental-case-1");
    let fields =
        gendesign_analysis::field_output::write_solution(path, &request.case, &solved, case_id)?;
    let mut manifest = serde_json::json!({"schema_version":1,"revision_id":request.revision_id,"input_sha256":hash(&input_bytes),"attempt":request.attempt,"source_surface_sha256":request.source_surface_sha256,"process_sha256":request.process_sha256,"mesh_sha256":fields.mesh_sha256,"ordering_sha256":fields.ordering_sha256,"summary_sha256":fields.summary_sha256,"chunked_fields":fields.chunked_fields,"backend":"experimental-rust-hex8-block-v1","numerical_evidence":"unqualified","manufacturing_evidence":"not_run","physical_evidence":"not_run","geometry_mapping":"unqualified","calibration":"unverified"});
    if request.case_id.is_some() {
        manifest["case_id"] = serde_json::json!(case_id);
    }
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
fn run() -> Result<(), String> {
    gendesign_analysis::worker_parent::arm_if_supervised()?;
    let mut args = env::args_os().skip(1);
    let input = args.next().ok_or("input path missing")?;
    let dest = args.next().ok_or("output directory missing")?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    run_paths(Path::new(&input), Path::new(&dest))
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
