use gendesign_artifacts::research_multicase_bundle;
use std::{env, path::Path};
fn run() -> Result<(), String> {
    let p = env::args().nth(1).ok_or("bundle directory required")?;
    let value = research_multicase_bundle::verify_bundle(Path::new(&p))?;
    println!(
        "{}",
        serde_json::to_string(&value).map_err(|e| e.to_string())?
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
