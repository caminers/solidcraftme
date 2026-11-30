//! Read-only integrity verification; this does not validate engineering suitability.
use std::{env, path::Path};
fn main() -> std::process::ExitCode {
    let Some(path) = env::args().nth(1) else {
        eprintln!("usage: verify_research_bundle DIRECTORY");
        return std::process::ExitCode::FAILURE;
    };
    match gendesign_artifacts::research_bundle::verify_bundle(Path::new(&path)) {
        Ok(v) => {
            println!(
                "{}",
                serde_json::json!({"integrity":"verified","qualification":v["qualification"],"job_id":v["result"]["job_id"],"revision_id":v["revision"]["revision_id"],"evidence_scope":gendesign_artifacts::research_input_scope(),"scope_recorded_in_manifest":v["result"].get("evidence_scope").is_some()})
            );
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
