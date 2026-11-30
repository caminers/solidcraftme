//! Exercise the research worker's optional virtual-address-space control.
fn run() -> Result<(), String> {
    let applied = gendesign_analysis::worker_resource::apply_from_environment()?;
    let mut bytes = Vec::<u8>::new();
    let allocation_refused = std::hint::black_box(&mut bytes)
        .try_reserve_exact(std::hint::black_box(256 * 1024 * 1024))
        .is_err();
    println!(
        "{}",
        serde_json::json!({"applied_bytes": applied, "allocation_refused": allocation_refused})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
