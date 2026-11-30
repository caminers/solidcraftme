//! Download project-owned research blobs and reconstruct a verified local bundle.
use crate::{Store, research_multicase_bundle};
use gendesign_contracts::{Request, Revision, id, valid_digest, valid_id};
use serde_json::Value;
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn export<F>(
    project: &str,
    job: &str,
    expected_study: Option<&str>,
    dest: &Path,
    request: F,
) -> Result<Value, String>
where
    F: FnMut(Request) -> Result<Value, String>,
{
    export_with_surface_records(project, job, expected_study, dest, &[], request)
}

/// Export with explicitly selected project-owned surface diagnostic records.
pub fn export_with_surface_records<F>(
    project: &str,
    job: &str,
    expected_study: Option<&str>,
    dest: &Path,
    surface_records: &[String],
    mut request: F,
) -> Result<Value, String>
where
    F: FnMut(Request) -> Result<Value, String>,
{
    if !valid_id(project) || !valid_id(job) || expected_study.is_some_and(|v| !valid_id(v)) {
        return Err("RESEARCH_EXPORT_IDENTITY_INVALID".into());
    }
    if fs::symlink_metadata(dest).is_ok() {
        return Err("RESEARCH_EXPORT_DESTINATION_EXISTS".into());
    }
    if surface_records.len() > 128
        || surface_records.iter().any(|h| !valid_digest(h))
        || surface_records
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != surface_records.len()
    {
        return Err("SURFACE_PAIR_EXPORT_SELECTION_INVALID".into());
    }
    let descriptor = request(Request::ResearchExportDescriptor {
        project_id: project.into(),
        job_id: job.into(),
    })?;
    if descriptor["schema_version"] != 1
        || descriptor["qualification"] != "research_only_unqualified"
        || descriptor["analysis_admitted"] != false
        || descriptor["result"]["job_id"] != job
    {
        return Err("RESEARCH_EXPORT_DESCRIPTOR_INVALID".into());
    }
    let revision: Revision =
        serde_json::from_value(descriptor["revision"].clone()).map_err(|e| e.to_string())?;
    if revision.study.project_id != project
        || expected_study.is_some_and(|study| revision.study.study_id != study)
        || descriptor["result"]["revision_id"] != revision.revision_id
    {
        return Err("RESEARCH_EXPORT_IDENTITY_INVALID".into());
    }
    let base = descriptor["base_input_sha256"]
        .as_str()
        .ok_or("RESEARCH_EXPORT_DESCRIPTOR_INVALID")?;
    let attempt = descriptor["attempt_input_sha256"]
        .as_str()
        .ok_or("RESEARCH_EXPORT_DESCRIPTOR_INVALID")?;
    let expected = research_multicase_bundle::export_blob_digests(
        &revision,
        &descriptor["result"],
        base,
        attempt,
    )?;
    let declared: Vec<String> =
        serde_json::from_value(descriptor["blob_digests"].clone()).map_err(|e| e.to_string())?;
    if declared != expected {
        return Err("RESEARCH_EXPORT_BLOB_LIST_MISMATCH".into());
    }
    let scratch_path = std::env::temp_dir().join(format!("gendesign-export-{}", id()));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&scratch_path)
        .map_err(|e| e.to_string())?;
    let scratch = Scratch(scratch_path);
    let store = Store::open(&scratch.0)?;
    let mut download: std::collections::BTreeSet<String> = expected.iter().cloned().collect();
    download.extend(surface_records.iter().cloned());
    for hash in &download {
        let value = request(Request::Artifact {
            project_id: project.into(),
            digest: hash.clone(),
        })?;
        if value["digest"] != *hash {
            return Err("RESEARCH_EXPORT_BLOB_IDENTITY".into());
        }
        let bytes: Vec<u8> =
            serde_json::from_value(value["bytes"].clone()).map_err(|e| e.to_string())?;
        let artifact = store.put("research_export_blob", "application/octet-stream", &bytes)?;
        if artifact.digest != *hash {
            return Err("RESEARCH_EXPORT_BLOB_CORRUPT".into());
        }
    }
    research_multicase_bundle::write_bundle_with_surface_records(
        dest,
        &store,
        &revision,
        &descriptor["result"],
        base,
        attempt,
        surface_records,
    )?;
    let verified = research_multicase_bundle::verify_bundle(dest)?;
    Ok(
        serde_json::json!({"job_id":job,"project_id":project,"study_id":revision.study.study_id,"revision_id":revision.revision_id,"blob_count":download.len(),"surface_pair_record_count":surface_records.len(),"surface_pair_records":surface_records,"qualification":verified["qualification"],"analysis_admitted":false,"verified":true}),
    )
}
