//! Versioned numerical-verification worker. Invoked by a separate supervisor.
fn run() -> Result<(), String> {
    gendesign_analysis::worker_resource::apply_from_environment()?;
    gendesign_analysis::worker_parent::arm_if_supervised()?;
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err("usage: gendesign-analysis-worker INPUT_DIRECTORY NEW_OUTPUT_DIRECTORY".into());
    }
    gendesign_analysis::analysis_worker::await_supervisor(std::path::Path::new(&args[0]))?;
    gendesign_analysis::analysis_worker::run(
        std::path::Path::new(&args[0]),
        std::path::Path::new(&args[1]),
    )
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
