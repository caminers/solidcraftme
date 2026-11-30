//! The `solidcraft-cli` program: the CLI in [`solidcraft_cli::run`].
//!
//! Kept small because the same code also runs from the desktop app on macOS, where the
//! app bundle ships one engine binary under two names (packaging/macos/package.sh).

#[cfg(unix)]
use solidcraft_gendesign_client as study_client;

fn main() -> std::process::ExitCode {
    #[cfg(unix)]
    study_client::install();
    solidcraft_cli::run()
}
