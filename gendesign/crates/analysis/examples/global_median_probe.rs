//! Recompute the Rust median construction and exact global map certificate.
use gendesign_analysis::{
    global_median::{self, ReferenceCone},
    median_hex,
    tetra::TetraMesh,
};
use serde::Deserialize;
use std::{
    env,
    fs::{File, OpenOptions},
    io::{Read, Write},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    reference: ReferenceCone,
    actual_parent: TetraMesh,
}
fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let input = args.next().ok_or("input required")?;
    let output = args.next().ok_or("new output required")?;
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
        return Err("GLOBAL_MEDIAN_PROBE_FILE_LIMIT".into());
    }
    let i: Input = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if i.actual_parent.cells != i.reference.cells
        || i.actual_parent.nodes_m.len() != i.reference.nodes_m_rational.len()
    {
        return Err("GLOBAL_MEDIAN_PROBE_PARENT_IDENTITY_MISMATCH".into());
    }
    let construction = median_hex::construct(&i.actual_parent)?;
    let global = global_median::inspect(&i.reference, &construction)?;
    let report = serde_json::json!({"schema_version":1,"input_bytes_sha256":gendesign_contracts::digest(&bytes),"construction":construction,"global_geometry":global,"analysis_admitted":false});
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(|e| e.to_string())?;
    file.write_all(&serde_json::to_vec(&report).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
