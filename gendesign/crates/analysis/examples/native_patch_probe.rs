//! Research-only explicit exterior-patch load and support footprint probe.
use gendesign_analysis::{
    fem::{Constraint, HexMesh},
    surface::{SurfaceLoad, integrate},
};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    env,
    fs::{File, OpenOptions},
    io::{Read, Write},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    mesh: HexMesh,
    load: SurfaceLoad,
    /// Zero displacement on these axes of the same explicit patch.
    support_axes: Vec<usize>,
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let input = args.next().ok_or("input required")?;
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
        return Err("PATCH_PROBE_FILE_LIMIT".into());
    }
    let i: Input = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let axes: BTreeSet<_> = i.support_axes.iter().copied().collect();
    if axes.len() != i.support_axes.len() || axes.iter().any(|a| *a > 2) {
        return Err("PATCH_SUPPORT_AXES_INVALID".into());
    }
    let result = integrate(&i.mesh, &i.load)?;
    let nodes: BTreeSet<_> = i.load.faces.iter().flatten().copied().collect();
    let constraints: Vec<_> = nodes
        .into_iter()
        .flat_map(|node| {
            axes.iter().map(move |axis| Constraint {
                node,
                axis: *axis,
                displacement_m: 0.0,
            })
        })
        .collect();
    let report = serde_json::json!({"schema_version":1,
        "input_bytes_sha256":gendesign_contracts::digest(&bytes),
        "integrated_load":result,"constraints":constraints,
        "analysis_admitted":false,
        "scope":"explicit patch only; native identity and global mesh qualification required separately"});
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
