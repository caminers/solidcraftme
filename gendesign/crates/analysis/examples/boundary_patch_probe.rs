//! Exact sufficient exterior-patch checks; no whole-volume admission.
use gendesign_analysis::{boundary_separation, exact_cell_p_matrix, exact_jacobian, fem::HexMesh};
use std::{
    env,
    fs::File,
    fs::OpenOptions,
    io::{Read, Write},
};
fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let input = args.next().ok_or("input Hex mesh required")?;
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
        return Err("BOUNDARY_PROBE_FILE_LIMIT".into());
    }
    let mesh: HexMesh = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let jacobian = exact_jacobian::inspect(&mesh)?;
    let injectivity = exact_cell_p_matrix::inspect(&mesh)?;
    let boundary = boundary_separation::inspect(&mesh)?;
    if jacobian.inconclusive_cells != 0
        || injectivity.inconclusive_cells != 0
        || !boundary.all_distinct_pairs_certified
    {
        return Err("BOUNDARY_PROBE_CHECK_INCONCLUSIVE".into());
    }
    let result = serde_json::json!({"schema_version":1,"input_bytes_sha256":gendesign_contracts::digest(&bytes),
        "jacobian":jacobian,"cell_injectivity":injectivity,"distinct_boundary_pairs":boundary,
        "analysis_admitted":false,"whole_volume_qualified":false});
    let bytes = serde_json::to_vec(&result).map_err(|e| e.to_string())?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(|e| e.to_string())?;
    file.write_all(&bytes).map_err(|e| e.to_string())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
