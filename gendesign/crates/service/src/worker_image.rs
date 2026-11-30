//! Bind Linux ELF launches to immutable bytes. This is not source authentication,
//! dynamic-library provenance, or a sandbox for an untrusted worker.
use gendesign_contracts::digest;
use serde_json::{Value, json};
use std::{
    io::Read,
    path::{Path, PathBuf},
};

const LIMIT: u64 = 64 * 1024 * 1024;

pub(crate) struct WorkerImage {
    path: PathBuf,
    observation: Value,
    #[cfg(target_os = "linux")]
    _sealed: Option<std::fs::File>,
}

impl WorkerImage {
    pub(crate) fn prepare(path: &Path) -> Result<Self, String> {
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32);
        }
        let file = options
            .open(path)
            .map_err(|e| format!("RESEARCH_WORKER_OPEN: {e}"))?;
        let metadata = file.metadata().map_err(|e| e.to_string())?;
        if !metadata.is_file() || metadata.len() > LIMIT {
            return Err("RESEARCH_WORKER_FILE_UNSUPPORTED".into());
        }
        let mut bytes = Vec::new();
        (&file)
            .take(LIMIT + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > LIMIT {
            return Err("RESEARCH_WORKER_FILE_UNSUPPORTED".into());
        }
        #[cfg(target_os = "linux")]
        if bytes.starts_with(b"\x7fELF") {
            // Preserve the opened source inode's effective execute/noexec checks;
            // snapshotting is not permission to execute an otherwise denied file.
            use std::os::fd::AsRawFd;
            let source_fd = format!("/proc/self/fd/{}", file.as_raw_fd());
            rustix::fs::accessat(
                rustix::fs::CWD,
                source_fd,
                rustix::fs::Access::EXEC_OK,
                rustix::fs::AtFlags::EACCESS,
            )
            .map_err(|e| format!("RESEARCH_WORKER_EXECUTE_DENIED: {e}"))?;
            return Self::sealed(&bytes);
        }
        Ok(Self {
            path: path.to_owned(),
            observation: json!({"status":"observed_prelaunch_path", "sha256":digest(&bytes),
                                "bytes":bytes.len(), "authenticated":false}),
            #[cfg(target_os = "linux")]
            _sealed: None,
        })
    }

    #[cfg(target_os = "linux")]
    fn sealed(bytes: &[u8]) -> Result<Self, String> {
        use rustix::fs::{
            MemfdFlags, Mode, SealFlags, fchmod, fcntl_add_seals, fcntl_get_seals, memfd_create,
        };
        use std::{io::Write, os::fd::AsRawFd};
        if bytes.len() < 64 {
            return Err("RESEARCH_WORKER_ELF_INVALID".into());
        }
        // Explicit MFD_EXEC respects a kernel policy which prohibits executable
        // memfds: no fallback to a mutable pathname when creation/sealing fails.
        let fd = memfd_create(
            "gendesign-worker",
            MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING | MemfdFlags::EXEC,
        )
        .map_err(|e| format!("RESEARCH_WORKER_SNAPSHOT: {e}"))?;
        let mut file = std::fs::File::from(fd);
        file.write_all(bytes)
            .map_err(|e| format!("RESEARCH_WORKER_SNAPSHOT: {e}"))?;
        fchmod(&file, Mode::RUSR | Mode::XUSR).map_err(|e| e.to_string())?;
        let seals = SealFlags::WRITE | SealFlags::GROW | SealFlags::SHRINK | SealFlags::SEAL;
        fcntl_add_seals(&file, seals).map_err(|e| format!("RESEARCH_WORKER_SEAL: {e}"))?;
        if !fcntl_get_seals(&file)
            .map_err(|e| e.to_string())?
            .contains(seals)
        {
            return Err("RESEARCH_WORKER_SEAL_MISSING".into());
        }
        // The supervisor retains this CLOEXEC descriptor through worker reaping.
        // A launcher opens the supervisor's fd path, never a re-resolved source
        // path. No descriptor needs to leak across exec into either executable.
        let path = PathBuf::from(format!(
            "/proc/{}/fd/{}",
            std::process::id(),
            file.as_raw_fd()
        ));
        Ok(Self {
            path,
            observation: json!({"status":"sealed_elf_snapshot", "sha256":digest(bytes),
                                "bytes":bytes.len(), "authenticated":false,
                                "execution_binding":"linux_sealed_memfd", "launcher":null}),
            _sealed: Some(file),
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn observation(&self, launcher: Option<&Self>) -> Value {
        let mut result = self.observation.clone();
        if result["status"] == "sealed_elf_snapshot"
            && let Some(launcher) = launcher
        {
            // Only claim a sealed launch chain if the launcher is also ELF.
            // Interpreter scripts intentionally retain legacy observation scope.
            if launcher.observation["status"] != "sealed_elf_snapshot" {
                return json!({"status":"observed_prelaunch_path", "sha256":result["sha256"],
                              "bytes":result["bytes"], "authenticated":false});
            }
            result["launcher"] = json!({"sha256":launcher.observation["sha256"],
                                         "bytes":launcher.observation["bytes"]});
        }
        result
    }
}

#[cfg(all(test, target_os = "linux"))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::WorkerImage;
    use std::{io::Write, process::Command};

    // Compile original fixtures instead of copying code from system programs.
    fn fixture(dir: &Path, name: &str, program: &str) -> std::path::PathBuf {
        let source = dir.join(format!("{name}.rs"));
        let executable = dir.join(name);
        std::fs::write(&source, program).unwrap();
        assert!(
            Command::new("rustc")
                .args(["--edition=2024", "--crate-name", name])
                .arg(&source)
                .arg("-o")
                .arg(&executable)
                .status()
                .unwrap()
                .success()
        );
        executable
    }

    #[test]
    fn sealed_image_survives_source_replacement_and_rejects_writes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("worker");
        let succeeds = fixture(dir.path(), "succeeds", "fn main() {}");
        std::fs::copy(&succeeds, &path).unwrap();
        let image = WorkerImage::prepare(&path).unwrap();
        let original = image.observation(None);
        assert_eq!(original["status"], "sealed_elf_snapshot");
        gendesign_contracts::worker_observation::validate(&original).unwrap();
        std::fs::remove_file(&path).unwrap();
        let fails = fixture(dir.path(), "fails", "fn main() { std::process::exit(7); }");
        std::fs::copy(&fails, &path).unwrap();
        assert!(Command::new(image.path()).status().unwrap().success());
        assert!(!Command::new(&path).status().unwrap().success());
        let file = image._sealed.as_ref().unwrap();
        assert!(file.set_len(0).is_err());
        assert!(file.set_len(128 * 1024 * 1024).is_err());
        assert!(file.try_clone().unwrap().write_all(b"bad").is_err());
        let launcher_path = dir.path().join("launcher");
        let trampoline = fixture(
            dir.path(),
            "trampoline",
            r#"
fn main() {
    use std::os::unix::process::CommandExt;
    let mut args = std::env::args_os().skip(1);
    if let Some(program) = args.next() {
        let error = std::process::Command::new(program).args(args).exec();
        eprintln!("{error}");
    }
    std::process::exit(9);
}
"#,
        );
        std::fs::copy(&trampoline, &launcher_path).unwrap();
        let launcher = WorkerImage::prepare(&launcher_path).unwrap();
        std::fs::remove_file(&launcher_path).unwrap();
        std::fs::copy(&fails, &launcher_path).unwrap();
        assert!(
            Command::new(launcher.path())
                .arg(image.path())
                .status()
                .unwrap()
                .success()
        );
        assert!(
            !Command::new(&launcher_path)
                .arg(image.path())
                .status()
                .unwrap()
                .success()
        );
        let chain = image.observation(Some(&launcher));
        gendesign_contracts::worker_observation::validate(&chain).unwrap();
        assert!(chain["launcher"]["sha256"].is_string());
    }

    use std::path::Path;

    #[test]
    fn scripts_and_invalid_files_do_not_claim_sealed_elf() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("worker");
        std::fs::write(&path, b"#!/bin/sh\nexit 0\n").unwrap();
        let script = WorkerImage::prepare(&path).unwrap();
        assert_eq!(
            script.observation(None)["status"],
            "observed_prelaunch_path"
        );
        let succeeds = fixture(dir.path(), "succeeds", "fn main() {}");
        let elf = WorkerImage::prepare(&succeeds).unwrap();
        assert_eq!(
            elf.observation(Some(&script))["status"],
            "observed_prelaunch_path"
        );
        std::fs::write(&path, b"\x7fELF").unwrap();
        assert!(WorkerImage::prepare(&path).is_err());
        assert!(WorkerImage::prepare(dir.path()).is_err());
        std::fs::copy(&succeeds, &path).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(WorkerImage::prepare(&path).is_err());
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(64 * 1024 * 1024 + 1).unwrap();
        assert!(WorkerImage::prepare(&path).is_err());
    }
}
