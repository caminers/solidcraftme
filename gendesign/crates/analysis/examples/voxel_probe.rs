//! Research-only voxel probe; output is explicitly not solver-admitted.
use gendesign_analysis::{geometry::inspect_3mf, voxel::voxelize_experimental};
use std::{env, fs};
fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let path = args.next().ok_or("missing 3mf path")?;
    let id = args
        .next()
        .ok_or("missing object id")?
        .parse()
        .map_err(|_| "invalid id")?;
    let h = args
        .next()
        .ok_or("missing max spacing in metres")?
        .parse()
        .map_err(|_| "invalid spacing")?;
    let input = fs::read(path).map_err(|e| e.to_string())?;
    let surface = inspect_3mf(&input, id, 1e-9)?;
    let voxel = voxelize_experimental(&surface, h)?;
    println!(
        "{}",
        serde_json::json!({"analysis_ready":voxel.analysis_ready,"self_intersections_checked":voxel.self_intersections_checked,"grid_dimensions":voxel.grid_dimensions,"spacing_m":voxel.spacing_m,"nodes":voxel.mesh.nodes_m.len(),"cells":voxel.mesh.cells.len(),"occupied_volume_m3":voxel.occupied_volume_m3,"surface_volume_m3":voxel.surface_volume_m3,"relative_volume_difference":voxel.relative_volume_difference})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
