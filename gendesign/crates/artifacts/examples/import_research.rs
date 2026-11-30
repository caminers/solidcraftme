use gendesign_artifacts::{Store, research_field_import};
use std::{env, path::Path};
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().collect();
    if args.len() != 7 {
        return Err(
            "usage: import_research STORE OUTPUT REVISION INPUT_SHA SURFACE_SHA PROCESS_SHA".into(),
        );
    }
    let store = Store::open(Path::new(&args[1]))?;
    let receipt = research_field_import::import(
        &store,
        Path::new(&args[2]),
        &args[3],
        &args[4],
        &args[5],
        &args[6],
    )?;
    println!("{}", receipt);
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
