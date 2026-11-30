//! Bounded input reads for the research workers.
use std::{fs::File, io::Read, path::Path};

fn read_bounded(reader: impl Read, limit: u64, error: &str) -> Result<Vec<u8>, String> {
    let cap = limit.checked_add(1).ok_or_else(|| error.to_owned())?;
    let mut bytes = Vec::new();
    reader
        .take(cap)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err(error.into());
    }
    Ok(bytes)
}

#[cfg(target_os = "linux")]
fn open_input(path: &Path, nofollow: bool) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut flags = rustix::fs::OFlags::NONBLOCK;
    if nofollow {
        flags |= rustix::fs::OFlags::NOFOLLOW;
    }
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(flags.bits() as i32)
        .open(path)
}

#[cfg(not(target_os = "linux"))]
fn open_input(path: &Path, _nofollow: bool) -> std::io::Result<File> {
    File::open(path)
}

/// Read no more than limit plus one byte, even if a regular file grows after metadata is read.
pub fn read_file(path: &Path, limit: u64, error: &str) -> Result<Vec<u8>, String> {
    // Reject non-files before opening; also open nonblocking on Linux to prevent
    // a raced replacement with a FIFO from blocking before the post-open check.
    let before = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !before.is_file() || before.len() > limit {
        return Err(error.into());
    }
    let file = open_input(path, false).map_err(|e| e.to_string())?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(error.into());
    }
    read_bounded(file, limit, error)
}

/// Read an existing nonempty regular file without following a final-component
/// symlink, bounded by the actual bytes read. Linux enforces no-follow at open;
/// elsewhere the pre-open symlink check cannot prevent replacement races.
pub fn read_file_no_symlink(path: &Path, limit: u64, error: &str) -> Result<Vec<u8>, String> {
    read_no_symlink(path, limit, error, false)
}

/// As above, but accepts a zero-length file when the caller's contract permits it.
pub fn read_file_no_symlink_allow_empty(
    path: &Path,
    limit: u64,
    error: &str,
) -> Result<Vec<u8>, String> {
    read_no_symlink(path, limit, error, true)
}

fn read_no_symlink(
    path: &Path,
    limit: u64,
    error: &str,
    allow_empty: bool,
) -> Result<Vec<u8>, String> {
    let before = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !before.is_file() || (!allow_empty && before.len() == 0) || before.len() > limit {
        return Err(error.into());
    }
    let file = open_input(path, true).map_err(|e| e.to_string())?;
    let after = file.metadata().map_err(|e| e.to_string())?;
    if !after.is_file() || (!allow_empty && after.len() == 0) || after.len() > limit {
        return Err(error.into());
    }
    let bytes = read_bounded(file, limit, error)?;
    if !allow_empty && bytes.is_empty() {
        return Err(error.into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    #[test]
    fn fifo_open_after_replacement_is_nonblocking_and_rejected()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::{
            process::Command,
            time::{SystemTime, UNIX_EPOCH},
        };
        let dir = std::env::temp_dir().join(format!(
            "gendesign-input-fifo-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        std::fs::create_dir(&dir)?;
        let path = dir.join("input");
        assert!(Command::new("mkfifo").arg(&path).status()?.success());
        let file = open_input(&path, false)?;
        assert!(!file.metadata()?.is_file());
        assert_eq!(read_file(&path, 1024, "LIMIT"), Err("LIMIT".into()));
        std::fs::remove_file(&path)?;
        std::fs::write(&path, b"abcd")?;
        assert_eq!(
            read_file_no_symlink(&path, 4, "LIMIT"),
            Ok(b"abcd".to_vec())
        );
        assert_eq!(read_file_no_symlink(&path, 3, "LIMIT"), Err("LIMIT".into()));
        let link = dir.join("link");
        std::os::unix::fs::symlink(&path, &link)?;
        assert_eq!(read_file_no_symlink(&link, 4, "LIMIT"), Err("LIMIT".into()));
        assert!(open_input(&link, true).is_err());
        std::fs::remove_file(link)?;
        std::fs::remove_file(path)?;
        std::fs::remove_dir(dir)?;
        Ok(())
    }
    #[test]
    fn enforces_limit_on_actual_stream_even_if_size_check_was_stale() {
        assert_eq!(read_bounded(&b"abcd"[..], 4, "LIMIT"), Ok(b"abcd".to_vec()));
        assert_eq!(read_bounded(&b"abcde"[..], 4, "LIMIT"), Err("LIMIT".into()));
        let mut reader = &b"abcdef"[..];
        assert_eq!(read_bounded(&mut reader, 4, "LIMIT"), Err("LIMIT".into()));
        assert_eq!(reader, b"f");
        assert_eq!(
            read_bounded(&b""[..], u64::MAX, "LIMIT"),
            Err("LIMIT".into())
        );
    }
}
