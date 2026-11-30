//! Conservative ZIP central-directory identity check for captured 3MF packages.
//! ZIP64, multi-disk archives and trailing data are deliberately unsupported.
use std::collections::BTreeSet;

fn u16_at(bytes: &[u8], at: usize) -> Result<usize, String> {
    let b = bytes
        .get(at..at + 2)
        .ok_or("SURFACE_ZIP_DIRECTORY_INVALID")?;
    Ok(u16::from_le_bytes([b[0], b[1]]) as usize)
}
fn u32_at(bytes: &[u8], at: usize) -> Result<usize, String> {
    let b = bytes
        .get(at..at + 4)
        .ok_or("SURFACE_ZIP_DIRECTORY_INVALID")?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}
/// Verify raw directory entries before a ZIP reader can collapse duplicate names.
pub fn validate_directory(bytes: &[u8], reader_entry_count: usize) -> Result<(), String> {
    if bytes.len() > super::MAX_ARTIFACT || bytes.len() < 22 {
        return Err("SURFACE_ZIP_DIRECTORY_INVALID".into());
    }
    let start = bytes.len().saturating_sub(22 + 65_535);
    let mut candidates = (start..=bytes.len() - 22).rev().filter(|&i| {
        bytes.get(i..i + 4) == Some(b"PK\x05\x06")
            && u16_at(bytes, i + 20).is_ok_and(|n| i + 22 + n == bytes.len())
    });
    let end = candidates.next().ok_or("SURFACE_ZIP_DIRECTORY_INVALID")?;
    if candidates.next().is_some() {
        return Err("SURFACE_ZIP_DIRECTORY_AMBIGUOUS".into());
    }
    let disk = u16_at(bytes, end + 4)?;
    let directory_disk = u16_at(bytes, end + 6)?;
    let disk_entries = u16_at(bytes, end + 8)?;
    let entries = u16_at(bytes, end + 10)?;
    let size = u32_at(bytes, end + 12)?;
    let offset = u32_at(bytes, end + 16)?;
    if disk != 0
        || directory_disk != 0
        || disk_entries != entries
        || entries == 0xffff
        || size == u32::MAX as usize
        || offset == u32::MAX as usize
        || entries > 32
        || offset.checked_add(size) != Some(end)
    {
        return Err("SURFACE_ZIP_FORMAT_UNSUPPORTED".into());
    }
    if entries != reader_entry_count {
        return Err("SURFACE_ZIP_ENTRY_IDENTITY_AMBIGUOUS".into());
    }
    let mut names = BTreeSet::new();
    let mut cursor = offset;
    for _ in 0..entries {
        if bytes.get(cursor..cursor + 4) != Some(b"PK\x01\x02")
            || cursor.checked_add(46).is_none_or(|v| v > end)
        {
            return Err("SURFACE_ZIP_DIRECTORY_INVALID".into());
        }
        let name_len = u16_at(bytes, cursor + 28)?;
        let extra_len = u16_at(bytes, cursor + 30)?;
        let comment_len = u16_at(bytes, cursor + 32)?;
        let name_start = cursor + 46;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or("SURFACE_ZIP_DIRECTORY_INVALID")?;
        let next = name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
            .ok_or("SURFACE_ZIP_DIRECTORY_INVALID")?;
        if next > end || name_len == 0 {
            return Err("SURFACE_ZIP_DIRECTORY_INVALID".into());
        }
        let name = bytes
            .get(name_start..name_end)
            .ok_or("SURFACE_ZIP_DIRECTORY_INVALID")?;
        if !names.insert(name) {
            return Err("SURFACE_ZIP_ENTRY_IDENTITY_AMBIGUOUS".into());
        }
        cursor = next;
    }
    if cursor != end {
        return Err("SURFACE_ZIP_DIRECTORY_INVALID".into());
    }
    Ok(())
}
