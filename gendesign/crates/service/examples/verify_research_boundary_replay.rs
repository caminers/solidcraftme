//! Replay retained research boundary requests from a verified bundle.
use std::{env, path::Path};
fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let bundle = args.next().ok_or("bundle directory required")?;
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let result = gendesign_service::replay_research_boundaries(Path::new(&bundle))?;
    println!("{result}");
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
