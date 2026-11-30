//! Controlled no-child worker for parent-death testing; never an analysis backend.
use std::{env, fs, path::Path, time::Duration};
fn run() -> Result<(), String> {
    gendesign_analysis::worker_parent::arm_if_supervised()?;
    let input = env::args_os().nth(1).ok_or("input missing")?;
    let parent = Path::new(&input).parent().ok_or("input parent missing")?;
    fs::write(parent.join("guard-ready"), b"ready").map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_secs(30));
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
