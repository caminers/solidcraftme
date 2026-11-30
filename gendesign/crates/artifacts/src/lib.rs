//! Immutable content-addressed publication; callers commit references only after publication.
#![forbid(unsafe_code)]
pub mod analysis_bundle;
pub mod analysis_client;
pub mod analysis_output;
pub mod calibration_dataset;
pub mod calibration_export;
pub mod research_bundle;
pub mod research_cuboid_client;
pub mod research_cuboid_prepare;
pub mod research_field_import;
pub mod research_inspection;
pub mod research_material_inspection;
#[cfg(feature = "exact-jacobian")]
pub mod research_mesh_screen;
pub mod research_multicase;
pub mod research_multicase_bundle;
pub mod research_prepare_client;
pub mod research_rectilinear_client;
#[cfg(unix)]
pub mod research_remote_export;
pub mod research_support_footprint_client;
pub mod research_voxel_client;
use gendesign_contracts::{Artifact, MAX_ARTIFACT, digest, id, valid_digest};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub struct Store {
    root: PathBuf,
}

/// Scope of the internal research pipeline. A revision digest binds identities
/// but does not establish that the separately supplied case derives from it.
pub fn research_input_scope() -> serde_json::Value {
    serde_json::json!({
        "revision_and_artifact_identity": "digest_checked",
        "mesh_to_captured_geometry": "not_verified",
        "loads_and_supports_to_captured_study": "not_verified",
        "material_to_process_profile": "not_verified",
        "physical_calibration": "not_verified"
    })
}

/// Publish a portable directory. An exclusively created destination and a final manifest
/// distinguish an incomplete export from a published bundle; existing directories are refused.
pub fn write_bundle(root: &Path, mut bundle: serde_json::Value) -> Result<(), String> {
    let parent = root.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    fs::create_dir(root).map_err(|e| format!("EXPORT_DESTINATION: {e}"))?;
    let outcome = (|| {
        fs::create_dir(root.join("blobs")).map_err(|e| e.to_string())?;
        let blobs = bundle
            .as_object_mut()
            .and_then(|m| m.remove("blobs"))
            .ok_or("EXPORT_BLOBS_MISSING")?;
        for (hash, data) in blobs.as_object().ok_or("EXPORT_BLOBS_INVALID")? {
            if !valid_digest(hash) {
                return Err("DIGEST_INVALID".into());
            }
            let bytes: Vec<u8> = serde_json::from_value(data.clone()).map_err(|e| e.to_string())?;
            if bytes.len() > MAX_ARTIFACT || digest(&bytes) != *hash {
                return Err("EXPORT_INTEGRITY".into());
            }
            let mut f = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(root.join("blobs").join(hash))
                .map_err(|e| e.to_string())?;
            f.write_all(&bytes)
                .and_then(|_| f.sync_all())
                .map_err(|e| e.to_string())?;
        }
        for (name, artifact) in friendly_files(&bundle) {
            let hash = artifact["digest"]
                .as_str()
                .ok_or("EXPORT_ARTIFACT_MISSING")?;
            let data = Store {
                root: root.join("blobs"),
            }
            .read(hash)?;
            let mut file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(root.join(name))
                .map_err(|e| e.to_string())?;
            file.write_all(&data)
                .and_then(|_| file.sync_all())
                .map_err(|e| e.to_string())?;
        }
        verify_manifest(root, &bundle)?;
        File::open(root.join("blobs"))
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        let bytes = gendesign_contracts::canonical(&bundle)?;
        let tmp = root.join(".manifest.pending");
        let mut f = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        f.write_all(&bytes)
            .and_then(|_| f.sync_all())
            .map_err(|e| e.to_string())?;
        fs::hard_link(&tmp, root.join("manifest.json")).map_err(|e| e.to_string())?;
        fs::remove_file(tmp).map_err(|e| e.to_string())?;
        File::open(root)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        Ok(())
    })();
    if outcome.is_err() {
        let _ = fs::remove_dir_all(root);
    }
    outcome
}
pub fn verify_manifest(root: &Path, manifest: &serde_json::Value) -> Result<(), String> {
    let revision: gendesign_contracts::Revision =
        serde_json::from_value(manifest["revision"].clone()).map_err(|e| e.to_string())?;
    let candidate: gendesign_contracts::Candidate =
        serde_json::from_value(manifest["candidate"].clone()).map_err(|e| e.to_string())?;
    revision.study.validate()?;
    if manifest["schema_version"] != gendesign_contracts::VERSION
        || candidate.schema_version != gendesign_contracts::VERSION
        || revision.schema_version != gendesign_contracts::VERSION
        || candidate.revision_id != revision.revision_id
    {
        return Err("EXPORT_SCHEMA_OR_IDENTITY".into());
    }
    let store = Store {
        root: root.join("blobs"),
    };
    for a in [
        &revision.source,
        &revision.surface,
        &revision.face_map,
        &candidate.geometry,
    ] {
        if store.read(&a.digest)?.len() as u64 != a.bytes {
            return Err("EXPORT_SIZE_MISMATCH".into());
        }
    }
    for (name, artifact) in friendly_files(manifest) {
        let path = root.join(name);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.to_string()),
            Ok(meta) if !meta.is_file() || meta.len() > MAX_ARTIFACT as u64 => {
                return Err("EXPORT_NAMED_FILE_MISMATCH".into());
            }
            Ok(_) => {}
        }
        let bytes = gendesign_analysis::worker_input::read_file_no_symlink_allow_empty(
            &path,
            MAX_ARTIFACT as u64,
            "EXPORT_NAMED_FILE_MISMATCH",
        )?;
        if Some(digest(&bytes)) != artifact["digest"].as_str().map(str::to_owned) {
            return Err("EXPORT_NAMED_FILE_MISMATCH".into());
        }
    }
    if candidate.profile_digest
        != digest(&gendesign_contracts::canonical(
            &revision.study.process_profile,
        )?)
    {
        return Err("EXPORT_PROFILE_MISMATCH".into());
    }
    Ok(())
}
fn friendly_files(manifest: &serde_json::Value) -> [(&str, &serde_json::Value); 4] {
    [
        ("candidate.3mf", &manifest["candidate"]["geometry"]),
        ("source.solidcraft", &manifest["revision"]["source"]),
        ("engineering-surface.3mf", &manifest["revision"]["surface"]),
        ("face-map.json", &manifest["revision"]["face_map"]),
    ]
}
impl Store {
    pub fn open(root: &Path) -> Result<Self, String> {
        fs::create_dir_all(root).map_err(|e| e.to_string())?;
        Ok(Self {
            root: root.to_owned(),
        })
    }
    pub fn path(&self, hash: &str) -> Result<PathBuf, String> {
        if !valid_digest(hash) {
            return Err("DIGEST_INVALID".into());
        }
        Ok(self.root.join(hash))
    }
    pub fn put(&self, role: &str, media_type: &str, bytes: &[u8]) -> Result<Artifact, String> {
        self.put_limited(role, media_type, bytes, MAX_ARTIFACT)
    }
    /// As `put`, with an explicit size cap. Versioned analysis artifacts use
    /// `MAX_ANALYSIS_ARTIFACT`; every other caller keeps `put` (`MAX_ARTIFACT`).
    pub fn put_limited(
        &self,
        role: &str,
        media_type: &str,
        bytes: &[u8],
        limit: usize,
    ) -> Result<Artifact, String> {
        if bytes.is_empty() || bytes.len() > limit {
            return Err("ARTIFACT_SIZE_LIMIT".into());
        }
        let hash = digest(bytes);
        let target = self.path(&hash)?;
        if target.exists() {
            if self.read_limited(&hash, limit)? != bytes {
                return Err("ARTIFACT_COLLISION".into());
            }
        } else {
            let tmp = self.root.join(format!(".{}", id()));
            let result = (|| {
                let mut f = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&tmp)
                    .map_err(|e| e.to_string())?;
                #[cfg(feature = "test-hooks")]
                let written = if role == "research_field_chunk" && bytes.len() > 1 {
                    if let Some(marker) = std::env::var_os("GENDESIGN_TEST_PARTIAL_BLOB_READY") {
                        let written = bytes.len() / 2;
                        f.write_all(&bytes[..written])
                            .and_then(|_| f.sync_all())
                            .map_err(|e| e.to_string())?;
                        let mut signal = OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .open(marker)
                            .map_err(|e| e.to_string())?;
                        let info = serde_json::to_vec(&serde_json::json!({"target":hash,"temporary_name":tmp.file_name().and_then(|s|s.to_str()).ok_or("TEST_TEMP_INVALID")?,"written":written,"total":bytes.len()})).map_err(|e|e.to_string())?;
                        signal
                            .write_all(&info)
                            .and_then(|_| signal.sync_all())
                            .map_err(|e| e.to_string())?;
                        std::thread::sleep(std::time::Duration::from_secs(30));
                        written
                    } else {
                        0
                    }
                } else {
                    0
                };
                #[cfg(not(feature = "test-hooks"))]
                let written = 0;
                f.write_all(&bytes[written..])
                    .and_then(|_| f.sync_all())
                    .map_err(|e| e.to_string())?;
                match fs::hard_link(&tmp, &target) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        self.read_limited(&hash, limit)?;
                    }
                    Err(e) => return Err(e.to_string()),
                }
                #[cfg(feature = "test-hooks")]
                if role == "research_field_chunk"
                    && let Some(marker) = std::env::var_os("GENDESIGN_TEST_LINKED_BLOB_READY")
                {
                    let mut signal = OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(marker)
                        .map_err(|e| e.to_string())?;
                    let info = serde_json::to_vec(&serde_json::json!({"target":hash,"temporary_name":tmp.file_name().and_then(|s|s.to_str()).ok_or("TEST_TEMP_INVALID")?,"bytes":bytes.len()})).map_err(|e|e.to_string())?;
                    signal
                        .write_all(&info)
                        .and_then(|_| signal.sync_all())
                        .map_err(|e| e.to_string())?;
                    std::thread::sleep(std::time::Duration::from_secs(30));
                }
                File::open(&self.root)
                    .and_then(|f| f.sync_all())
                    .map_err(|e| e.to_string())?;
                Ok(())
            })();
            let _ = fs::remove_file(tmp);
            result?;
        }
        Ok(Artifact {
            digest: hash,
            role: role.into(),
            media_type: media_type.into(),
            bytes: bytes.len() as u64,
        })
    }
    pub fn read(&self, hash: &str) -> Result<Vec<u8>, String> {
        self.read_limited(hash, MAX_ARTIFACT)
    }
    /// As `read`, with an explicit size cap (see `put_limited`).
    pub fn read_limited(&self, hash: &str, limit: usize) -> Result<Vec<u8>, String> {
        let path = self.path(hash)?;
        let meta = fs::symlink_metadata(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "ARTIFACT_MISSING".to_string()
            } else {
                e.to_string()
            }
        })?;
        if !meta.is_file() || meta.len() > limit as u64 {
            return Err("ARTIFACT_INVALID".into());
        }
        let bytes = gendesign_analysis::worker_input::read_file_no_symlink_allow_empty(
            &path,
            limit as u64,
            "ARTIFACT_INVALID",
        )
        .map_err(|error| {
            if fs::symlink_metadata(&path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            {
                "ARTIFACT_MISSING".to_string()
            } else {
                error
            }
        })?;
        if digest(&bytes) != hash {
            return Err("ARTIFACT_CORRUPT".into());
        }
        Ok(bytes)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    #[test]
    fn store_read_rejects_missing_oversized_and_symlinked_files() {
        let t = tempfile::tempdir().unwrap();
        let s = Store::open(t.path()).unwrap();
        let hash = digest(b"fixture");
        let path = s.path(&hash).unwrap();
        assert_eq!(s.read(&hash).unwrap_err(), "ARTIFACT_MISSING");
        let file = File::create(&path).unwrap();
        file.set_len(MAX_ARTIFACT as u64 + 1).unwrap();
        assert_eq!(s.read(&hash).unwrap_err(), "ARTIFACT_INVALID");
        drop(file);
        fs::remove_file(&path).unwrap();
        #[cfg(unix)]
        {
            let target = t.path().join("other");
            fs::write(&target, b"fixture").unwrap();
            std::os::unix::fs::symlink(target, &path).unwrap();
            assert_eq!(s.read(&hash).unwrap_err(), "ARTIFACT_INVALID");
        }
        let empty_hash = digest(b"");
        fs::write(s.path(&empty_hash).unwrap(), b"").unwrap();
        assert_eq!(s.read(&empty_hash).unwrap(), b"");
    }
    #[test]
    fn analysis_cap_is_separate_and_default_cap_is_unchanged() {
        use gendesign_contracts::MAX_ANALYSIS_ARTIFACT;
        let t = tempfile::tempdir().unwrap();
        let s = Store::open(t.path()).unwrap();
        let large = vec![7_u8; MAX_ARTIFACT + 1];
        assert_eq!(
            s.put("analysis_input", "application/json", &large)
                .unwrap_err(),
            "ARTIFACT_SIZE_LIMIT"
        );
        let a = s
            .put_limited(
                "analysis_input",
                "application/json",
                &large,
                MAX_ANALYSIS_ARTIFACT,
            )
            .unwrap();
        assert_eq!(a.bytes, large.len() as u64);
        assert_eq!(s.read(&a.digest).unwrap_err(), "ARTIFACT_INVALID");
        assert_eq!(
            s.read_limited(&a.digest, MAX_ANALYSIS_ARTIFACT).unwrap(),
            large
        );
        // Idempotent re-put of an existing large artifact rereads it under the same cap.
        s.put_limited(
            "analysis_input",
            "application/json",
            &large,
            MAX_ANALYSIS_ARTIFACT,
        )
        .unwrap();
        let hash = digest(b"oversized");
        let file = File::create(s.path(&hash).unwrap()).unwrap();
        file.set_len(MAX_ANALYSIS_ARTIFACT as u64 + 1).unwrap();
        assert_eq!(
            s.read_limited(&hash, MAX_ANALYSIS_ARTIFACT).unwrap_err(),
            "ARTIFACT_INVALID"
        );
    }
    #[test]
    fn publication_and_corruption() {
        let t = tempfile::tempdir().unwrap();
        let s = Store::open(t.path()).unwrap();
        let a = s
            .put("source_cad", "application/json", b"original")
            .unwrap();
        assert_eq!(
            s.put("source_cad", "application/json", b"original")
                .unwrap()
                .digest,
            a.digest
        );
        fs::write(s.path(&a.digest).unwrap(), b"changed").unwrap();
        assert!(s.read(&a.digest).is_err());
        assert!(s.path("../escape").is_err());
    }
}
