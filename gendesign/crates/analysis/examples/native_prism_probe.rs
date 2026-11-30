//! Derive a source-bound native scientific mesh; never grants analysis admission.
use gendesign_analysis::{native_prism, worker_input::read_file_no_symlink};
use gendesign_contracts::analysis_contract::parse_revision;
use std::{env, fs::OpenOptions, io::Write, path::Path};
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.len() != 4 {
        return Err("revision source face_map new_output required".into());
    }
    let revision = parse_revision(&read_file_no_symlink(
        Path::new(&args[0]),
        1024 * 1024,
        "NATIVE_PRISM_REVISION_FILE_LIMIT",
    )?)?;
    let source = read_file_no_symlink(
        Path::new(&args[1]),
        8 * 1024 * 1024,
        "NATIVE_PRISM_SOURCE_FILE_LIMIT",
    )?;
    let map = read_file_no_symlink(
        Path::new(&args[2]),
        1024 * 1024,
        "NATIVE_PRISM_MAP_FILE_LIMIT",
    )?;
    let result = native_prism::build(&revision, &source, &map)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&args[3])
        .map_err(|e| e.to_string())?;
    file.write_all(&serde_json::to_vec(&result).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
