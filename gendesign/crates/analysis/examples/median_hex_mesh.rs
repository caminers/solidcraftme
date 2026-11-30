//! Bounded non-admitting construction from an explicit positive tetra mesh.
use gendesign_analysis::{median_hex, tetra::TetraMesh};
use std::{
    env,
    fs::File,
    fs::OpenOptions,
    io::{Read, Write},
};

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let input = args.next().ok_or("input tetra mesh path required")?;
    let output = args.next().ok_or("new output path required")?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let mut bytes = Vec::new();
    File::open(input)
        .map_err(|e| e.to_string())?
        .take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 16 * 1024 * 1024 {
        return Err("MEDIAN_HEX_INPUT_FILE_LIMIT".into());
    }
    let parent: TetraMesh = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let construction = median_hex::construct(&parent)?;
    let result = serde_json::json!({"schema_version":1,
        "input_bytes_sha256":gendesign_contracts::digest(&bytes),"construction":construction});
    let result = serde_json::to_vec(&result).map_err(|e| e.to_string())?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(|e| e.to_string())?;
    file.write_all(&result).map_err(|e| e.to_string())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
