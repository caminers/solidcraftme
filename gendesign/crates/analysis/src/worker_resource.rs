//! Optional cooperative resource limit for the named research worker.
//! This is not a sandbox and does not constrain other executables.
const VARIABLE: &str = "GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES";
const MIN_BYTES: u64 = 64 * 1024 * 1024;
const MAX_BYTES: u64 = 64 * 1024 * 1024 * 1024;

/// Apply an optional address-space limit before loading a research input.
/// Existing stricter soft and hard limits are never increased. A process that
/// does not execute this code is not contained by it.
pub fn apply_from_environment() -> Result<Option<u64>, String> {
    let value = match std::env::var(VARIABLE) {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => return Ok(None),
        Err(_) => return Err("RESEARCH_MEMORY_LIMIT_INVALID".into()),
    };
    let requested = value
        .parse::<u64>()
        .map_err(|_| "RESEARCH_MEMORY_LIMIT_INVALID")?;
    if !(MIN_BYTES..=MAX_BYTES).contains(&requested) {
        return Err("RESEARCH_MEMORY_LIMIT_INVALID".into());
    }
    #[cfg(target_os = "linux")]
    {
        use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
        let current = getrlimit(Resource::As);
        let hard = current.maximum.map_or(requested, |n| n.min(requested));
        let soft = current.current.map_or(hard, |n| n.min(hard));
        setrlimit(
            Resource::As,
            Rlimit {
                current: Some(soft),
                maximum: Some(hard),
            },
        )
        .map_err(|e| format!("RESEARCH_MEMORY_LIMIT_FAILED: {e}"))?;
        Ok(Some(soft))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = requested;
        Err("RESEARCH_MEMORY_LIMIT_UNSUPPORTED".into())
    }
}

/// Apply optional per-process CPU and per-file size hard limits in the Linux
/// launcher before exec. These are not aggregate quotas or a security sandbox.
/// Stricter inherited limits are retained. The named worker does not call this.
pub fn apply_launcher_extra_limits() -> Result<(), String> {
    fn optional(name: &str, min: u64, max: u64, error: &str) -> Result<Option<u64>, String> {
        match std::env::var(name) {
            Ok(v) => {
                let n = v.parse::<u64>().map_err(|_| error.to_owned())?;
                if !(min..=max).contains(&n) {
                    return Err(error.into());
                }
                Ok(Some(n))
            }
            Err(std::env::VarError::NotPresent) => Ok(None),
            Err(_) => Err(error.into()),
        }
    }
    let cpu = optional(
        "GENDESIGN_RESEARCH_MAX_CPU_SECONDS",
        1,
        86_400,
        "RESEARCH_CPU_LIMIT_INVALID",
    )?;
    let file = optional(
        "GENDESIGN_RESEARCH_MAX_FILE_BYTES",
        1024 * 1024,
        64 * 1024 * 1024 * 1024,
        "RESEARCH_FILE_LIMIT_INVALID",
    )?;
    #[cfg(target_os = "linux")]
    {
        use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
        for (resource, requested) in [(Resource::Cpu, cpu), (Resource::Fsize, file)] {
            if let Some(requested) = requested {
                let existing = getrlimit(resource);
                let hard = existing.maximum.map_or(requested, |n| n.min(requested));
                let soft = existing.current.map_or(hard, |n| n.min(hard));
                setrlimit(
                    resource,
                    Rlimit {
                        current: Some(soft),
                        maximum: Some(hard),
                    },
                )
                .map_err(|e| format!("RESEARCH_EXTRA_LIMIT_FAILED: {e}"))?;
            }
        }
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        if cpu.is_some() || file.is_some() {
            return Err("RESEARCH_EXTRA_LIMIT_UNSUPPORTED".into());
        }
        Ok(())
    }
}
