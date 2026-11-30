//! Export the inspector's actual research representation for independent checks.
use gendesign_analysis::geometry::inspect_3mf;
use std::{env, fs};

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let input = args.next().ok_or("input path missing")?;
    let object_id = args
        .next()
        .ok_or("object id missing")?
        .parse()
        .map_err(|_| "invalid object id")?;
    let output = args.next().ok_or("output path missing")?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let surface = inspect_3mf(
        &fs::read(input).map_err(|e| e.to_string())?,
        object_id,
        1e-9,
    )?;
    let bytes = serde_json::to_vec(&surface).map_err(|e| e.to_string())?;
    fs::write(output, bytes).map_err(|e| e.to_string())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
