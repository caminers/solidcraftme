//! Linux research launch boundary. This is not a security sandbox.
#[cfg(target_os = "linux")]
fn run() -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    use std::path::Path;
    use std::process::Command;

    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 3 || !Path::new(&args[0]).is_absolute() {
        return Err("RESEARCH_LAUNCHER_ARGUMENTS_INVALID".into());
    }
    // Fail closed when launched without a valid explicit cap. Apply both the
    // hard and soft limits before exec so an ordinary worker inherits them.
    gendesign_analysis::worker_parent::arm_if_supervised()?;
    if gendesign_analysis::worker_resource::apply_from_environment()?.is_none() {
        return Err("RESEARCH_MEMORY_LIMIT_REQUIRED".into());
    }
    gendesign_analysis::worker_resource::apply_launcher_extra_limits()?;
    let error = Command::new(&args[0])
        .args(&args[1..])
        .env_remove("GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES")
        .env_remove("GENDESIGN_RESEARCH_MAX_CPU_SECONDS")
        .env_remove("GENDESIGN_RESEARCH_MAX_FILE_BYTES")
        .exec();
    Err(format!("RESEARCH_LAUNCHER_EXEC_FAILED: {error}"))
}

#[cfg(not(target_os = "linux"))]
fn run() -> Result<(), String> {
    Err("RESEARCH_LAUNCHER_UNSUPPORTED".into())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
