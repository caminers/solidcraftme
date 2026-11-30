//! Rebuild a generation preview from a worker's spec and checkpoint:
//! `preview_from_checkpoint WORK_DIR OUT.3mf` (reads WORK_DIR/spec.json and
//! WORK_DIR/resume/checkpoint.bin).
fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, out] = args.as_slice() else {
        return Err("usage: preview_from_checkpoint WORK_DIR OUT.3mf".into());
    };
    let dir = std::path::Path::new(dir);
    let spec = gendesign_topopt::spec::Spec::from_json(
        &std::fs::read_to_string(dir.join("spec.json")).map_err(|e| e.to_string())?,
    )?;
    let (problem, _) = gendesign_topopt::problem::build_in(&spec, dir)?;
    let state = gendesign_topopt::run::read_checkpoint(&dir.join("resume/checkpoint.bin"))?;
    let tilde = gendesign_topopt::optimize::printed_field(&problem, &state.x)?;
    let mesh = gendesign_topopt::worker::preview_mesh(&problem, &tilde, state.beta)?;
    let bytes = gendesign_meshops::threemf::write(&mesh, "preview")?;
    std::fs::write(out, bytes).map_err(|e| e.to_string())?;
    println!(
        "iteration {} beta {} triangles {}",
        state.iteration,
        state.beta,
        mesh.triangles.len()
    );
    Ok(())
}
