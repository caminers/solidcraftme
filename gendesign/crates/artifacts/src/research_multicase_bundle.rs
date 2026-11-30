//! Portable research multi-case evidence. Integrity is not engineering validation.
use crate::{Store, research_bundle, research_multicase};
use gendesign_contracts::{
    Artifact, MAX_ARTIFACT, Revision, canonical, digest, valid_digest, valid_id,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::Write,
    path::Path,
};
fn str_at<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key].as_str().ok_or("MULTI_EXPORT_INVALID".into())
}
fn artifacts(v: &Value) -> Result<Vec<Artifact>, String> {
    let mut all: Vec<Artifact> = serde_json::from_value(v["receipt"]["study_artifacts"].clone())
        .map_err(|e| e.to_string())?;
    for c in v["receipt"]["cases"]
        .as_array()
        .ok_or("MULTI_EXPORT_INVALID")?
    {
        let mut a: Vec<Artifact> =
            serde_json::from_value(c["receipt"]["artifacts"].clone()).map_err(|e| e.to_string())?;
        all.append(&mut a);
    }
    Ok(all)
}
/// Identify all blobs required to reconstruct a multi-case export. Hashes are
/// verified when read; this list alone is not a bundle verification.
pub fn export_blob_digests(
    revision: &Revision,
    result: &Value,
    base: &str,
    attempt: &str,
) -> Result<Vec<String>, String> {
    let mut hashes = BTreeSet::new();
    for artifact in
        artifacts(result)?
            .iter()
            .chain([&revision.source, &revision.surface, &revision.face_map])
    {
        if !valid_digest(&artifact.digest)
            || artifact.bytes == 0
            || artifact.bytes > MAX_ARTIFACT as u64
        {
            return Err("MULTI_EXPORT_INVALID".into());
        }
        hashes.insert(artifact.digest.clone());
    }
    for hash in [base, attempt] {
        if !valid_digest(hash) {
            return Err("MULTI_EXPORT_INVALID".into());
        }
        hashes.insert(hash.into());
    }
    if hashes.len() > 100_000 {
        return Err("MULTI_EXPORT_LIMIT".into());
    }
    Ok(hashes.into_iter().collect())
}
fn link(store: &Store, path: &Path, digest: &str) -> Result<(), String> {
    store.read(digest)?;
    fs::hard_link(store.path(digest)?, path).map_err(|e| e.to_string())
}
fn construct(store: &Store, worker: &Path, outer_hash: &str) -> Result<(), String> {
    let raw = store.read(outer_hash)?;
    let outer: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    link(store, &worker.join("manifest.json"), outer_hash)?;
    for (i, c) in outer["cases"]
        .as_array()
        .ok_or("MULTI_EXPORT_INVALID")?
        .iter()
        .enumerate()
    {
        let input = format!("case-{i:03}.input.json");
        let sub = format!("case-{i:03}");
        if str_at(c, "input_file")? != input || str_at(c, "directory")? != sub {
            return Err("MULTI_EXPORT_INVALID".into());
        }
        link(store, &worker.join(&input), str_at(c, "input_sha256")?)?;
        let dir = worker.join(sub);
        fs::create_dir(&dir).map_err(|e| e.to_string())?;
        research_bundle::materialize(
            store,
            &dir,
            "experimental-rust-hex8-block-v1",
            str_at(c, "manifest_sha256")?,
        )?;
        File::open(dir)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
/// Export exact stored blobs into a new directory; manifest is written last.
pub fn write_bundle(
    dest: &Path,
    source: &Store,
    revision: &Revision,
    result: &Value,
    base: &str,
    attempt: &str,
) -> Result<(), String> {
    write_bundle_with_surface_records(dest, source, revision, result, base, attempt, &[])
}

/// Export with explicitly selected diagnostic records from the same revision.
pub fn write_bundle_with_surface_records(
    dest: &Path,
    source: &Store,
    revision: &Revision,
    result: &Value,
    base: &str,
    attempt: &str,
    surface_records: &[String],
) -> Result<(), String> {
    if surface_records.len() > 128
        || surface_records.iter().any(|h| !valid_digest(h))
        || surface_records.iter().collect::<BTreeSet<_>>().len() != surface_records.len()
    {
        return Err("SURFACE_PAIR_EXPORT_SELECTION_INVALID".into());
    }
    fs::create_dir(dest).map_err(|e| format!("MULTI_EXPORT_DESTINATION: {e}"))?;
    let output = (|| {
        let blobs = Store::open(&dest.join("blobs"))?;
        let worker = dest.join("worker");
        fs::create_dir(&worker).map_err(|e| e.to_string())?;
        let mut hashes = BTreeSet::new();
        for a in artifacts(result)?.iter().chain([
            &revision.source,
            &revision.surface,
            &revision.face_map,
        ]) {
            if source.read(&a.digest)?.len() as u64 != a.bytes {
                return Err("MULTI_EXPORT_SIZE".into());
            }
            hashes.insert(a.digest.clone());
        }
        hashes.insert(base.into());
        hashes.insert(attempt.into());
        hashes.extend(surface_records.iter().cloned());
        for h in &hashes {
            blobs.put(
                "research_export_blob",
                "application/octet-stream",
                &source.read(h)?,
            )?;
        }
        let outer = str_at(&result["receipt"], "outer_manifest_sha256")?;
        construct(&blobs, &worker, outer)?;
        let mut manifest = json!({"schema_version":1,"kind":"experimental_research_multicase","qualification":"research_only_unqualified","revision":revision,"result":result,"base_input_sha256":base,"attempt_input_sha256":attempt,"blob_digests":hashes});
        if !surface_records.is_empty() {
            manifest["surface_pair_records"] = json!(surface_records);
        }
        verify_value(dest, &manifest)?;
        File::open(&worker)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        File::open(dest.join("blobs"))
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        let pending = dest.join(".manifest.pending");
        let mut f = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&pending)
            .map_err(|e| e.to_string())?;
        f.write_all(&canonical(&manifest)?)
            .and_then(|_| f.sync_all())
            .map_err(|e| e.to_string())?;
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
/// Verify a saved bundle without modification.
pub fn verify_bundle(root: &Path) -> Result<Value, String> {
    let bytes = gendesign_analysis::worker_input::read_file_no_symlink(
        &root.join("manifest.json"),
        gendesign_contracts::MAX_ARTIFACT as u64,
        "MULTI_EXPORT_INVALID",
    )?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    verify_value(root, &v)?;
    Ok(v)
}
pub(crate) fn verify_value(root: &Path, v: &Value) -> Result<(), String> {
    if v["schema_version"] != 1
        || v["kind"] != "experimental_research_multicase"
        || v["qualification"] != "research_only_unqualified"
        || v["result"]["qualification"] != "research_only_unqualified"
    {
        return Err("MULTI_EXPORT_IDENTITY".into());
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
        return Err("MULTI_EXPORT_SCOPE_INVALID".into());
    }
    if revision.schema_version != 1
        || result["schema_version"] != 1
        || result["revision_id"] != revision.revision_id
        || result["job_id"].as_str().is_none_or(|x| !valid_id(x))
        || result["generation"].as_u64().is_none_or(|x| x == 0)
    {
        return Err("MULTI_EXPORT_IDENTITY".into());
    }
    let hashes: Vec<String> =
        serde_json::from_value(v["blob_digests"].clone()).map_err(|e| e.to_string())?;
    let set: BTreeSet<_> = hashes.iter().cloned().collect();
    if set.len() != hashes.len() {
        return Err("MULTI_EXPORT_INVALID".into());
    }
    let store = Store {
        root: root.join("blobs"),
    };
    for h in &hashes {
        store.read(h)?;
    }
    if let Some(records) = v.get("surface_pair_records") {
        let selected: Vec<String> =
            serde_json::from_value(records.clone()).map_err(|_| "SURFACE_PAIR_EXPORT_INVALID")?;
        if selected.is_empty()
            || selected.len() > 128
            || selected.iter().collect::<BTreeSet<_>>().len() != selected.len()
        {
            return Err("SURFACE_PAIR_EXPORT_INVALID".into());
        }
        let face_map: Value = serde_json::from_slice(&store.read(&revision.face_map.digest)?)
            .map_err(|_| "SURFACE_PAIR_EXPORT_INVALID")?;
        let bindings = face_map["bindings"]
            .as_array()
            .ok_or("SURFACE_PAIR_EXPORT_INVALID")?;
        for hash in selected {
            if !set.contains(&hash) {
                return Err("SURFACE_PAIR_EXPORT_INVALID".into());
            }
            let raw = store.read(&hash)?;
            let record: Value =
                serde_json::from_slice(&raw).map_err(|_| "SURFACE_PAIR_EXPORT_INVALID")?;
            if canonical(&record)? != raw {
                return Err("SURFACE_PAIR_EXPORT_INVALID".into());
            }
            let result = &record["result"];
            let object = result["object_id"]
                .as_u64()
                .ok_or("SURFACE_PAIR_EXPORT_INVALID")?;
            let diagnostic = &result["diagnostic"];
            let budget = result["work_budget"]
                .as_u64()
                .filter(|v| (1..=40_000_000).contains(v));
            let triangles = diagnostic["triangle_count"]
                .as_u64()
                .filter(|v| (1..=100_000).contains(v));
            let candidates = diagnostic["aabb_candidate_pairs"]
                .as_u64()
                .filter(|v| *v <= 1_000_000);
            let first_valid = diagnostic["first_intersections"]
                .as_array()
                .is_some_and(|v| {
                    v.len() <= 25
                        && diagnostic["intersecting_pairs"]
                            .as_u64()
                            .is_some_and(|n| v.len() as u64 <= n)
                        && v.iter().all(|pair| {
                            pair.as_array().is_some_and(|p| {
                                p.len() == 2
                                    && p[0]
                                        .as_u64()
                                        .zip(p[1].as_u64())
                                        .zip(triangles)
                                        .is_some_and(|((a, b), n)| a < b && b < n)
                            })
                        })
                });
            if record["schema_version"] != 1
                || record["kind"] != "research_surface_pair_diagnostic"
                || record["algorithm"] != "exact_dyadic_surface_pairs_v1"
                || record["weld_tolerance_m"].as_f64() != Some(1e-9)
                || record["service_version"]
                    .as_str()
                    .is_none_or(|s| s.is_empty() || s.len() > 128)
                || result["schema_version"] != 1
                || result.get("record_sha256").is_some()
                || result["project_id"] != revision.study.project_id
                || result["revision_id"] != revision.revision_id
                || result["source_surface_sha256"] != revision.surface.digest
                || result["face_map_sha256"] != revision.face_map.digest
                || result["analysis_admitted"] != false
                || result["qualification"] != "research_only_unqualified"
                || diagnostic["analysis_ready"] != false
                || diagnostic["qualification"] != "research_only_exact_parsed_binary64"
                || diagnostic["broad_phase"] != "spatial_hierarchy"
                || budget.is_none()
                || diagnostic["work_limit"].as_u64() != budget
                || diagnostic["sweep_visits"]
                    .as_u64()
                    .zip(budget)
                    .is_none_or(|(n, b)| n > b)
                || triangles.is_none()
                || candidates.is_none()
                || diagnostic["shared_pairs"]
                    .as_u64()
                    .zip(candidates)
                    .is_none_or(|(n, c)| n > c)
                || diagnostic["intersecting_pairs"]
                    .as_u64()
                    .zip(candidates)
                    .is_none_or(|(n, c)| n > c)
                || !first_valid
                || result["inspection_sha256"]
                    .as_str()
                    .is_none_or(|v| !valid_digest(v))
                || !bindings
                    .iter()
                    .any(|b| b["object_id"].as_u64() == Some(object) && b["exact"] == true)
            {
                return Err("SURFACE_PAIR_EXPORT_IDENTITY".into());
            }
        }
    }
    for a in
        artifacts(result)?
            .iter()
            .chain([&revision.source, &revision.surface, &revision.face_map])
    {
        if !set.contains(&a.digest) || store.read(&a.digest)?.len() as u64 != a.bytes {
            return Err("MULTI_EXPORT_IDENTITY".into());
        }
    }
    let base = str_at(v, "base_input_sha256")?;
    let attempt = str_at(v, "attempt_input_sha256")?;
    if !set.contains(base) || !set.contains(attempt) {
        return Err("MULTI_EXPORT_IDENTITY".into());
    }
    let mut expected: BTreeSet<String> = export_blob_digests(&revision, result, base, attempt)?
        .into_iter()
        .collect();
    if let Some(records) = v.get("surface_pair_records") {
        let selected: Vec<String> =
            serde_json::from_value(records.clone()).map_err(|_| "SURFACE_PAIR_EXPORT_INVALID")?;
        expected.extend(selected);
    }
    if set != expected {
        return Err("MULTI_EXPORT_BLOB_LIST_MISMATCH".into());
    }
    let b: Value = serde_json::from_slice(&store.read(base)?).map_err(|e| e.to_string())?;
    if let Some(raw_guard) = b.get("captured_cuboid_guard") {
        let guard: gendesign_contracts::research_cuboid_guard::CapturedCuboidGuard =
            serde_json::from_value(raw_guard.clone())
                .map_err(|_| "RESEARCH_CUBOID_GUARD_INVALID")?;
        let face_map: Value = serde_json::from_slice(&store.read(&revision.face_map.digest)?)
            .map_err(|_| "RESEARCH_CUBOID_GUARD_MAP_INVALID")?;
        if guard.require_complete_boundary_replay {
            let evidence: Vec<gendesign_contracts::research_boundary::BoundaryEvidence> =
                serde_json::from_value(
                    b.get("boundary_evidence")
                        .cloned()
                        .ok_or("BOUNDARY_EVIDENCE_REPLAY_INCOMPLETE")?,
                )
                .map_err(|_| "BOUNDARY_EVIDENCE_INVALID")?;
            gendesign_contracts::research_boundary::require_complete_replay(
                &evidence,
                &b["study"],
            )?;
            gendesign_contracts::research_boundary::require_cuboid_object_bindings(
                &evidence,
                &v["revision"]["study"],
                &face_map,
                guard.object_id,
            )?;
        }
        if !face_map["bindings"].as_array().is_some_and(|bindings| {
            bindings.iter().any(|binding| {
                binding["object_id"].as_u64() == Some(guard.object_id) && binding["exact"] == true
            })
        }) {
            return Err("RESEARCH_CUBOID_GUARD_OBJECT_NOT_BOUND".into());
        }
    }
    if let Some(evidence) = b.get("boundary_evidence") {
        let records: Vec<gendesign_contracts::research_boundary::BoundaryEvidence> =
            serde_json::from_value(evidence.clone()).map_err(|e| e.to_string())?;
        gendesign_contracts::research_boundary::validate_boundary_evidence(&records, &b["study"])?;
        if records
            .iter()
            .any(|e| e.face_map_sha256 != revision.face_map.digest)
        {
            return Err("BOUNDARY_EVIDENCE_FACE_MAP_MISMATCH".into());
        }
    }
    let attempt_bytes = store.read(attempt)?;
    let mut a: Value = serde_json::from_slice(&attempt_bytes).map_err(|e| e.to_string())?;
    if b["schema_version"] != 1
        || b["revision_id"] != revision.revision_id
        || b["source_surface_sha256"] != revision.surface.digest
        || b["process_sha256"] != digest(&canonical(&revision.study.process_profile)?)
        || b["experimental_unqualified"] != true
        || a["attempt"]["job_id"] != result["job_id"]
        || a["attempt"]["generation"] != result["generation"]
    {
        return Err("MULTI_EXPORT_IDENTITY".into());
    }
    a.as_object_mut()
        .ok_or("MULTI_EXPORT_INVALID")?
        .remove("attempt");
    if canonical(&a)? != canonical(&b)? {
        return Err("MULTI_EXPORT_IDENTITY".into());
    }
    let verified = research_multicase::verify(&root.join("worker"), &attempt_bytes, attempt)?;
    // Older stored receipts predate the global-equilibrium report. They still
    // must pass the current verification; only the absent derived field is
    // omitted from comparison. A present report must match exactly.
    let recorded_cases = result["receipt"]["cases"]
        .as_array()
        .ok_or("MULTI_EXPORT_RECEIPT_MISMATCH")?;
    let mut comparable_cases = verified["cases"].clone();
    let computed_cases = comparable_cases
        .as_array_mut()
        .ok_or("MULTI_EXPORT_RECEIPT_MISMATCH")?;
    if computed_cases.len() != recorded_cases.len() {
        return Err("MULTI_EXPORT_RECEIPT_MISMATCH".into());
    }
    for (computed, recorded) in computed_cases.iter_mut().zip(recorded_cases) {
        if recorded.get("global_equilibrium").is_none() {
            computed
                .as_object_mut()
                .ok_or("MULTI_EXPORT_RECEIPT_MISMATCH")?
                .remove("global_equilibrium");
        }
    }
    if verified["outer_manifest_sha256"] != result["receipt"]["outer_manifest_sha256"]
        || canonical(&comparable_cases)? != canonical(&result["receipt"]["cases"])?
    {
        return Err("MULTI_EXPORT_RECEIPT_MISMATCH".into());
    }
    let outer_hash = str_at(&verified, "outer_manifest_sha256")?;
    let outer_bytes = store.read(outer_hash)?;
    let outer: Value = serde_json::from_slice(&outer_bytes).map_err(|e| e.to_string())?;
    let mut expected = vec![
        Artifact {
            digest: digest(&attempt_bytes),
            role: "research_study_input".into(),
            media_type: "application/json".into(),
            bytes: attempt_bytes.len() as u64,
        },
        Artifact {
            digest: digest(&outer_bytes),
            role: "research_study_manifest".into(),
            media_type: "application/json".into(),
            bytes: outer_bytes.len() as u64,
        },
    ];
    for entry in outer["cases"].as_array().ok_or("MULTI_EXPORT_INVALID")? {
        let hash = str_at(entry, "input_sha256")?;
        let bytes = store.read(hash)?;
        expected.push(Artifact {
            digest: hash.into(),
            role: "research_case_input".into(),
            media_type: "application/json".into(),
            bytes: bytes.len() as u64,
        });
    }
    if canonical(&serde_json::to_value(expected).map_err(|e| e.to_string())?)?
        != canonical(&result["receipt"]["study_artifacts"])?
    {
        return Err("MULTI_EXPORT_RECEIPT_MISMATCH".into());
    }
    Ok(())
}
