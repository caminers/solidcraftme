//! Research-only coordinator for the standalone Hex8 worker.
//!
//! It spawns child workers and MUST NOT be run under the current direct-child
//! supervisor: process-tree cancellation/recovery is not implemented. The final
//! manifest is written only after every child succeeds. Partial files are not
//! results and require cleanup by an owner that can prove all children stopped.
use gendesign_analysis::{fem::ElasticCase, multicase::HexStudy};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

const INPUT_LIMIT: u64 = 128 * 1024 * 1024;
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
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "gendesign_contracts::research_boundary::deserialize_present"
    )]
    boundary_evidence: Option<Vec<gendesign_contracts::research_boundary::BoundaryEvidence>>,
    study: HexStudy,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Attempt {
    job_id: String,
    generation: u64,
}
fn valid_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn hash(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    f.write_all(bytes)
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())
}
fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let input = args.next().ok_or("input path missing")?;
    let dest = args.next().ok_or("output directory missing")?;
    let worker = args.next().ok_or("single-case worker path missing")?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let raw = gendesign_analysis::worker_input::read_file(
        Path::new(&input),
        INPUT_LIMIT,
        "MULTICASE_INPUT_LIMIT",
    )?;
    let req: Request = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    if req.schema_version != 1
        || req.revision_id.is_empty()
        || req.revision_id.len() > 128
        || !valid_hash(&req.source_surface_sha256)
        || !valid_hash(&req.process_sha256)
        || req
            .attempt
            .as_ref()
            .is_some_and(|a| !gendesign_contracts::valid_id(&a.job_id) || a.generation == 0)
        || !req.experimental_unqualified
    {
        return Err("MULTICASE_REQUEST_INVALID".into());
    }
    req.study.validate_identity()?;
    if let Some(evidence) = &req.boundary_evidence {
        gendesign_contracts::research_boundary::validate_boundary_evidence(
            evidence,
            &serde_json::to_value(&req.study).map_err(|e| e.to_string())?,
        )?;
    }
    let dir = Path::new(&dest);
    fs::create_dir(dir).map_err(|e| format!("MULTICASE_DESTINATION: {e}"))?;
    let mut cases = Vec::new();
    for (i, c) in req.study.cases.iter().enumerate() {
        let input_name = format!("case-{i:03}.input.json");
        let dir_name = format!("case-{i:03}");
        let single = serde_json::json!({"schema_version":1,"revision_id":req.revision_id,"source_surface_sha256":req.source_surface_sha256,"process_sha256":req.process_sha256,"experimental_unqualified":true,"case_id":c.name,"case":ElasticCase{mesh:req.study.mesh.clone(),material:req.study.material.clone(),constraints:c.constraints.clone(),forces:c.forces.clone()}});
        let bytes = serde_json::to_vec(&single).map_err(|e| e.to_string())?;
        write_new(&dir.join(&input_name), &bytes)?;
        let exit = Command::new(&worker)
            .arg(dir.join(&input_name))
            .arg(dir.join(&dir_name))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
        if !exit.success() {
            return Err(format!("MULTICASE_CHILD_FAILED [{}]: {exit}", c.name));
        }
        let manifest =
            fs::read(dir.join(&dir_name).join("manifest.json")).map_err(|e| e.to_string())?;
        let parsed: serde_json::Value =
            serde_json::from_slice(&manifest).map_err(|e| e.to_string())?;
        if parsed["input_sha256"].as_str() != Some(hash(&bytes).as_str())
            || parsed["revision_id"].as_str() != Some(req.revision_id.as_str())
            || parsed["case_id"].as_str() != Some(c.name.as_str())
        {
            return Err("MULTICASE_CHILD_IDENTITY_MISMATCH".into());
        }
        cases.push(serde_json::json!({"name":c.name,"input_file":input_name,"input_sha256":hash(&bytes),"directory":dir_name,"manifest_sha256":hash(&manifest)}));
    }
    let manifest=serde_json::to_vec_pretty(&serde_json::json!({"schema_version":1,"input_sha256":hash(&raw),"revision_id":req.revision_id,"cases":cases,"qualification":"research_only_unqualified","case_identity":"outer case name matches child and field case_id","limitations":["no process-tree supervision","no service or importer integration","geometry and calibration unqualified"]})).map_err(|e|e.to_string())?;
    let pending = dir.join(".manifest.pending");
    write_new(&pending, &manifest)?;
    fs::hard_link(&pending, dir.join("manifest.json")).map_err(|e| e.to_string())?;
    fs::remove_file(pending).map_err(|e| e.to_string())?;
    fs::File::open(dir)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())?;
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
