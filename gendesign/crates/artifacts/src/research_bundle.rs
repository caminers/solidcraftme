//! Portable experimental research bundle. Integrity is not model qualification or authentication.
use crate::{Store, research_field_import};
use gendesign_contracts::{Artifact, Revision, canonical, digest, field::FieldManifest};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::Write,
    path::Path,
};
fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v.get(key)
        .and_then(Value::as_str)
        .ok_or("RESEARCH_EXPORT_INVALID".into())
}
fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    f.write_all(bytes)
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())
}
fn link(store: &Store, root: &Path, name: &str, hash: &str) -> Result<(), String> {
    store.read(hash)?;
    fs::hard_link(store.path(hash)?, root.join(name)).map_err(|e| e.to_string())
}
pub(crate) fn materialize(
    store: &Store,
    worker: &Path,
    backend: &str,
    top_digest: &str,
) -> Result<(), String> {
    let raw = store.read(top_digest)?;
    let top: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    link(store, worker, "manifest.json", top_digest)?;
    link(store, worker, "mesh.json", text(&top, "mesh_sha256")?)?;
    link(
        store,
        worker,
        "ordering.json",
        text(&top, "ordering_sha256")?,
    )?;
    let tetra_extended =
        backend == "experimental-rust-tetra-v1" && top.get("summary_sha256").is_some();
    let names: &[&str] = match backend {
        "experimental-rust-tetra-v1" if tetra_extended => {
            &["displacement", "reaction", "strain", "stress"]
        }
        "experimental-rust-tetra-v1" => &["displacement", "strain", "stress"],
        "experimental-rust-hex8-block-v1" => &["displacement", "reaction", "strain", "stress"],
        _ => return Err("RESEARCH_BACKEND_UNSUPPORTED".into()),
    };
    if backend == "experimental-rust-hex8-block-v1" || tetra_extended {
        link(store, worker, "summary.json", text(&top, "summary_sha256")?)?;
    }
    for name in names {
        let ent = &top["chunked_fields"][name];
        let hash = text(ent, "sha256")?;
        let fname = format!("{name}.manifest.json");
        if text(ent, "file")? != fname {
            return Err("RESEARCH_EXPORT_INVALID".into());
        }
        let bytes = store.read(hash)?;
        let f: FieldManifest = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        f.validate()?;
        link(store, worker, &fname, hash)?;
        for (i, c) in f.chunks.iter().enumerate() {
            link(store, worker, &format!("{name}-{i:06}.bin"), &c.sha256)?;
        }
    }
    Ok(())
}
/// Copy content-addressed artifacts and publish manifest last; existing destinations are refused.
pub fn write_bundle(
    dest: &Path,
    source: &Store,
    revision: &Revision,
    result: &Value,
    base: &str,
    attempt: &str,
    backend: &str,
) -> Result<(), String> {
    fs::create_dir(dest).map_err(|e| format!("RESEARCH_EXPORT_DESTINATION: {e}"))?;
    let output = (|| {
        let blobs = Store::open(&dest.join("blobs"))?;
        fs::create_dir(dest.join("worker")).map_err(|e| e.to_string())?;
        let arts: Vec<Artifact> = serde_json::from_value(result["receipt"]["artifacts"].clone())
            .map_err(|e| e.to_string())?;
        let mut hashes = BTreeSet::new();
        for a in &arts {
            if source.read(&a.digest)?.len() as u64 != a.bytes {
                return Err("RESEARCH_EXPORT_SIZE".into());
            }
            hashes.insert(a.digest.clone());
        }
        for a in [&revision.source, &revision.surface, &revision.face_map] {
            if source.read(&a.digest)?.len() as u64 != a.bytes {
                return Err("RESEARCH_EXPORT_SIZE".into());
            }
            hashes.insert(a.digest.clone());
        }
        hashes.insert(base.into());
        hashes.insert(attempt.into());
        for h in &hashes {
            let b = source.read(h)?;
            blobs.put("research_export_blob", "application/octet-stream", &b)?;
        }
        let tops: Vec<_> = arts
            .iter()
            .filter(|a| a.role == "research_worker_manifest")
            .collect();
        if tops.len() != 1 {
            return Err("RESEARCH_EXPORT_MANIFEST".into());
        }
        materialize(&blobs, &dest.join("worker"), backend, &tops[0].digest)?;
        let manifest = json!({"schema_version":1,"kind":"experimental_research_analysis","qualification":"research_only_unqualified","revision":revision,"result":result,"base_input_sha256":base,"attempt_input_sha256":attempt,"backend":backend,"blob_digests":hashes});
        verify_value(dest, &manifest)?;
        File::open(dest.join("worker"))
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        File::open(dest.join("blobs"))
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        let pending = dest.join(".manifest.pending");
        write(&pending, &canonical(&manifest)?)?;
        fs::hard_link(&pending, dest.join("manifest.json")).map_err(|e| e.to_string())?;
        fs::remove_file(pending).map_err(|e| e.to_string())?;
        File::open(dest)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        Ok(())
    })();
    if output.is_err() {
        let _ = fs::remove_dir_all(dest);
    }
    output
}
/// Verify only; never repairs missing files or modifies the bundle.
pub fn verify_bundle(root: &Path) -> Result<Value, String> {
    let bytes = gendesign_analysis::worker_input::read_file_no_symlink(
        &root.join("manifest.json"),
        gendesign_contracts::MAX_ARTIFACT as u64,
        "RESEARCH_EXPORT_MANIFEST",
    )?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    verify_value(root, &v)?;
    Ok(v)
}
pub(crate) fn verify_value(root: &Path, v: &Value) -> Result<(), String> {
    if v["schema_version"] != 1
        || v["kind"] != "experimental_research_analysis"
        || v["qualification"] != "research_only_unqualified"
        || v["result"]["qualification"] != "research_only_unqualified"
    {
        return Err("RESEARCH_EXPORT_IDENTITY".into());
    }
    let revision: Revision =
        serde_json::from_value(v["revision"].clone()).map_err(|e| e.to_string())?;
    revision.study.validate()?;
    let result = &v["result"];
    if let Some(observation) = result.get("worker_path_observation") {
        gendesign_contracts::worker_observation::validate(observation)?;
    }
    if result
        .get("evidence_scope")
        .is_some_and(|scope| *scope != crate::research_input_scope())
    {
        return Err("RESEARCH_EXPORT_SCOPE_INVALID".into());
    }
    if revision.schema_version != 1
        || result["schema_version"] != 1
        || result["revision_id"] != revision.revision_id
        || result["job_id"]
            .as_str()
            .is_none_or(|x| !gendesign_contracts::valid_id(x))
        || result["generation"].as_u64().is_none_or(|n| n == 0)
    {
        return Err("RESEARCH_EXPORT_IDENTITY".into());
    }
    let hashes: Vec<String> =
        serde_json::from_value(v["blob_digests"].clone()).map_err(|e| e.to_string())?;
    let set: BTreeSet<_> = hashes.iter().cloned().collect();
    if set.len() != hashes.len() {
        return Err("RESEARCH_EXPORT_INVALID".into());
    }
    let store = Store {
        root: root.join("blobs"),
    };
    for hash in &hashes {
        store.read(hash)?;
    }
    for a in [&revision.source, &revision.surface, &revision.face_map] {
        if !set.contains(&a.digest) || store.read(&a.digest)?.len() as u64 != a.bytes {
            return Err("RESEARCH_EXPORT_IDENTITY".into());
        }
    }
    let base = text(v, "base_input_sha256")?;
    let attempt = text(v, "attempt_input_sha256")?;
    if !set.contains(base) || !set.contains(attempt) {
        return Err("RESEARCH_EXPORT_IDENTITY".into());
    }
    let b: Value = serde_json::from_slice(&store.read(base)?).map_err(|e| e.to_string())?;
    let mut a: Value = serde_json::from_slice(&store.read(attempt)?).map_err(|e| e.to_string())?;
    if b["schema_version"] != 1
        || b["revision_id"] != revision.revision_id
        || b["source_surface_sha256"] != revision.surface.digest
        || b["process_sha256"] != digest(&canonical(&revision.study.process_profile)?)
        || b["experimental_unqualified"] != true
        || a["attempt"]["job_id"] != result["job_id"]
        || a["attempt"]["generation"] != result["generation"]
    {
        return Err("RESEARCH_EXPORT_IDENTITY".into());
    }
    a.as_object_mut()
        .ok_or("RESEARCH_EXPORT_INVALID")?
        .remove("attempt");
    if canonical(&a)? != canonical(&b)? {
        return Err("RESEARCH_EXPORT_IDENTITY".into());
    }
    let count = b["case"]["mesh"]["cells"][0]
        .as_array()
        .ok_or("RESEARCH_EXPORT_INVALID")?
        .len();
    let backend = match count {
        4 => "experimental-rust-tetra-v1",
        8 => "experimental-rust-hex8-block-v1",
        _ => return Err("RESEARCH_EXPORT_INVALID".into()),
    };
    if text(v, "backend")? != backend {
        return Err("RESEARCH_EXPORT_IDENTITY".into());
    }
    let receipt = research_field_import::verify_for_backend(
        &root.join("worker"),
        &revision.revision_id,
        attempt,
        &revision.surface.digest,
        &digest(&canonical(&revision.study.process_profile)?),
        backend,
    )?;
    let mesh_digest = match backend {
        "experimental-rust-tetra-v1" => {
            let case: gendesign_analysis::tetra::TetraCase =
                serde_json::from_value(b["case"].clone()).map_err(|_| "RESEARCH_EXPORT_INVALID")?;
            digest(&serde_json::to_vec(&case.mesh).map_err(|e| e.to_string())?)
        }
        "experimental-rust-hex8-block-v1" => {
            let case: gendesign_analysis::fem::ElasticCase =
                serde_json::from_value(b["case"].clone()).map_err(|_| "RESEARCH_EXPORT_INVALID")?;
            digest(&serde_json::to_vec(&case.mesh).map_err(|e| e.to_string())?)
        }
        _ => return Err("RESEARCH_EXPORT_INVALID".into()),
    };
    research_field_import::require_input_mesh(&receipt, &mesh_digest)?;
    if canonical(&receipt)? != canonical(&result["receipt"])? {
        return Err("RESEARCH_EXPORT_RECEIPT_MISMATCH".into());
    }
    let arts: Vec<Artifact> =
        serde_json::from_value(receipt["artifacts"].clone()).map_err(|e| e.to_string())?;
    for a in arts {
        if !set.contains(&a.digest) || store.read(&a.digest)?.len() as u64 != a.bytes {
            return Err("RESEARCH_EXPORT_IDENTITY".into());
        }
    }
    Ok(())
}
