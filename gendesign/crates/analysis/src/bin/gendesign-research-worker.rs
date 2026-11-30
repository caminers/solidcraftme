//! Explicitly unqualified direct-child research worker; not an admitted backend.
#[path = "../../examples/experimental_multicase_direct.rs"]
mod implementation;

fn main() {
    if let Err(error) = gendesign_analysis::worker_resource::apply_from_environment() {
        eprintln!("{error}");
        std::process::exit(1);
    }
    implementation::main();
}
