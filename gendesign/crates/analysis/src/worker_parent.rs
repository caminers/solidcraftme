//! Research-worker parent-death guard, only when explicitly supervised.
//! A trusted worker must call this before doing work and must not spawn children.
const SUPERVISOR_PID: &str = "GENDESIGN_SUPERVISOR_PID";

/// On Linux, request SIGKILL when the spawning parent thread dies, then check
/// that the expected parent is still present. The check closes the ordinary
/// parent-exited-before-prctl window; this does not manage descendants or
/// protect against untrusted executables, privilege transitions, PID-namespace
/// edge cases or malicious environment changes.
pub fn arm_if_supervised() -> Result<(), String> {
    let expected = match std::env::var(SUPERVISOR_PID) {
        Ok(v) => v.parse::<u32>().map_err(|_| "WORKER_SUPERVISOR_INVALID")?,
        Err(std::env::VarError::NotPresent) => return Ok(()),
        Err(_) => return Err("WORKER_SUPERVISOR_INVALID".into()),
    };
    if expected == 0 {
        return Err("WORKER_SUPERVISOR_INVALID".into());
    }
    #[cfg(target_os = "linux")]
    {
        use rustix::process::{Signal, getppid, set_parent_process_death_signal};
        set_parent_process_death_signal(Some(Signal::KILL))
            .map_err(|e| format!("WORKER_PARENT_GUARD_FAILED: {e}"))?;
        if getppid().map(|p| p.as_raw_pid() as u32) != Some(expected) {
            return Err("WORKER_SUPERVISOR_GONE".into());
        }
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = expected;
        Err("WORKER_PARENT_GUARD_UNSUPPORTED".into())
    }
}
