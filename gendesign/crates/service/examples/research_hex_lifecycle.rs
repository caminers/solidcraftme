//! Exercise service admission on an existing exact Stage 1 export, without sockets.
use gendesign_contracts::{Capture, Request, Revision, Upload};
use gendesign_service::Service;
use std::{env, fs, path::PathBuf};
fn copy_tree(source: &std::path::Path, dest: &std::path::Path) -> Result<(), String> {
    fs::create_dir(dest).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(source).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let target = dest.join(entry.file_name());
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
fn run() -> Result<(), String> {
    let mut a = env::args().skip(1);
    let root = PathBuf::from(a.next().ok_or("export directory required")?);
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let revision: Revision =
        serde_json::from_value(manifest["revision"].clone()).map_err(|e| e.to_string())?;
    let c = Capture {
        study: revision.study,
        host_commit: revision.host_commit,
        source: Upload {
            media_type: "application/vnd.solidcraft+json".into(),
            bytes: fs::read(root.join("source.solidcraft")).map_err(|e| e.to_string())?,
        },
        surface: Upload {
            media_type: "model/3mf".into(),
            bytes: fs::read(root.join("engineering-surface.3mf")).map_err(|e| e.to_string())?,
        },
        face_map: serde_json::from_slice(
            &fs::read(root.join("face-map.json")).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?,
        geometry_fingerprint: revision.geometry_fingerprint,
        source_units: revision.source_units,
        source_to_analysis_scale: revision.source_to_analysis_scale,
    };
    let project = c.study.project_id.clone();
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let service = Service::open(dir.path())?;
    let result = service.handle(Request::Capture {
        capture: Box::new(c),
    })?;
    let id = result["revision_id"]
        .as_str()
        .ok_or("revision missing")?
        .to_string();
    let preflight = service.handle(Request::AnalysisPreflight {
        project_id: project.clone(),
        revision_id: id.clone(),
        material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
    })?;
    let case_file = PathBuf::from(a.next().ok_or("tetra fixture required")?);
    let worker = PathBuf::from(a.next().ok_or("worker executable required")?);
    let field_cli = a.next().map(PathBuf::from);
    let fixture: serde_json::Value =
        serde_json::from_slice(&fs::read(case_file).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let mut input = gendesign_contracts::canonical(
        &serde_json::json!({"schema_version":1,"revision_id":id,"source_surface_sha256":preflight["surface_sha256"],"process_sha256":preflight["process_sha256"],"experimental_unqualified":true,"case":fixture}),
    )?;
    // The original input bytes need not already be canonical; preserve them exactly.
    input.push(10);
    let execute = |job: &str, index: &str| -> Result<(u64, PathBuf), String> {
        let attempt = service.research_start(&project, job)?;
        let generation = attempt["generation"].as_u64().ok_or("generation")?;
        let hash = attempt["attempt_sha256"].as_str().ok_or("attempt digest")?;
        let path = dir.path().join(format!("input-{index}.json"));
        fs::write(&path, service.store.read(hash)?).map_err(|e| e.to_string())?;
        let output = dir.path().join(format!("result-{index}"));
        let status = std::process::Command::new(&worker)
            .arg(&path)
            .arg(&output)
            .output()
            .map_err(|e| e.to_string())?;
        if !status.status.success() {
            return Err(String::from_utf8_lossy(&status.stderr).into_owned());
        }
        Ok((generation, output))
    };
    let job = service.research_submit(&project, &id, &input)?;
    let (old, old_dir) = execute(&job, "old")?;
    let manifest_path = old_dir.join("manifest.json");
    let original_manifest = fs::read(&manifest_path).map_err(|e| e.to_string())?;
    let mut forged: serde_json::Value =
        serde_json::from_slice(&original_manifest).map_err(|e| e.to_string())?;
    forged["backend"] = "experimental-rust-tetra-v1".into();
    fs::write(
        &manifest_path,
        serde_json::to_vec(&forged).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if service
        .research_publish(&project, &job, old, &old_dir)
        .is_ok()
    {
        return Err("BACKEND_MISMATCH_PUBLISHED".into());
    }
    fs::write(&manifest_path, &original_manifest).map_err(|e| e.to_string())?;
    // Rehash a different mesh and all field references, preserving every other
    // worker identity. Publication must bind the mesh to the frozen input.
    let mesh_path = old_dir.join("mesh.json");
    let original_mesh = fs::read(&mesh_path).map_err(|e| e.to_string())?;
    let mut mesh: serde_json::Value =
        serde_json::from_slice(&original_mesh).map_err(|e| e.to_string())?;
    let x = mesh["nodes_m"][0][0].as_f64().ok_or("mesh coordinate")?;
    mesh["nodes_m"][0][0] = serde_json::json!(x + 0.01);
    let altered_mesh = serde_json::to_vec(&mesh).map_err(|e| e.to_string())?;
    let altered_digest = gendesign_contracts::digest(&altered_mesh);
    fs::write(&mesh_path, &altered_mesh).map_err(|e| e.to_string())?;
    let mut changed_manifest: serde_json::Value =
        serde_json::from_slice(&original_manifest).map_err(|e| e.to_string())?;
    changed_manifest["mesh_sha256"] = altered_digest.clone().into();
    let mut saved_fields = Vec::new();
    for name in ["displacement", "reaction", "strain", "stress"] {
        let path = old_dir.join(format!("{name}.manifest.json"));
        let original = fs::read(&path).map_err(|e| e.to_string())?;
        let mut field: serde_json::Value =
            serde_json::from_slice(&original).map_err(|e| e.to_string())?;
        field["mesh_sha256"] = altered_digest.clone().into();
        let bytes = serde_json::to_vec(&field).map_err(|e| e.to_string())?;
        fs::write(&path, &bytes).map_err(|e| e.to_string())?;
        changed_manifest["chunked_fields"][name]["sha256"] =
            gendesign_contracts::digest(&bytes).into();
        saved_fields.push((path, original));
    }
    fs::write(
        &manifest_path,
        serde_json::to_vec(&changed_manifest).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let refusal = service.research_publish(&project, &job, old, &old_dir);
    fs::write(&mesh_path, original_mesh).map_err(|e| e.to_string())?;
    for (path, bytes) in saved_fields {
        fs::write(path, bytes).map_err(|e| e.to_string())?;
    }
    fs::write(&manifest_path, &original_manifest).map_err(|e| e.to_string())?;
    if refusal.err().as_deref() != Some("RESEARCH_MESH_IDENTITY") {
        return Err("REHASHED_WRONG_MESH_NOT_REFUSED".into());
    }
    let chunk = old_dir.join("stress-000000.bin");
    let original = fs::read(&chunk).map_err(|e| e.to_string())?;
    let mut corrupted = original.clone();
    corrupted[0] ^= 1;
    fs::write(&chunk, &corrupted).map_err(|e| e.to_string())?;
    if service
        .research_publish(&project, &job, old, &old_dir)
        .is_ok()
    {
        return Err("CORRUPTION_PUBLISHED".into());
    }
    let earlier_chunk =
        fs::read(old_dir.join("displacement-000000.bin")).map_err(|e| e.to_string())?;
    if service
        .handle(Request::Artifact {
            project_id: project.clone(),
            digest: gendesign_contracts::digest(&earlier_chunk),
        })
        .is_ok()
    {
        return Err("FAILED_IMPORT_BLOB_VISIBLE".into());
    }
    fs::write(&chunk, &original).map_err(|e| e.to_string())?;
    service.recover()?;
    if service
        .research_publish(&project, &job, old, &old_dir)
        .is_ok()
    {
        return Err("RECOVERED_ATTEMPT_PUBLISHED".into());
    }
    service.research_retry(&project, &job)?;
    let (current, new_dir) = execute(&job, "new")?;
    if current <= old
        || service
            .research_publish(&project, &job, current, &old_dir)
            .is_ok()
    {
        return Err("OLD_OUTPUT_REPLAYED".into());
    }
    let result = service.research_publish(&project, &job, current, &new_dir)?;
    if result["qualification"] != "research_only_unqualified"
        || service
            .research_publish(&project, &job, current, &new_dir)
            .is_ok()
    {
        return Err("PUBLICATION_INVARIANT".into());
    }
    let artifacts = result["receipt"]["artifacts"]
        .as_array()
        .ok_or("artifacts")?;
    if !artifacts.iter().any(|a| a["role"] == "research_summary") {
        return Err("SUMMARY_MISSING".into());
    }
    let digest = artifacts[0]["digest"].as_str().ok_or("digest")?;
    service.handle(Request::Artifact {
        project_id: project.clone(),
        digest: digest.into(),
    })?;
    if service
        .handle(Request::Artifact {
            project_id: gendesign_contracts::id(),
            digest: digest.into(),
        })
        .is_ok()
    {
        return Err("PROJECT_ISOLATION".into());
    }
    let bundle = dir.path().join("research-export");
    service.research_export(&project, &job, &bundle)?;
    let exported = gendesign_artifacts::research_bundle::verify_bundle(&bundle)?;
    if let Some(path) = env::var_os("GENDESIGN_TEST_BUNDLE_COPY") {
        copy_tree(&bundle, &PathBuf::from(path))?;
    }
    if exported["result"]["job_id"] != job
        || exported["revision"]["revision_id"] != id
        || exported["result"]["evidence_scope"] != gendesign_artifacts::research_input_scope()
    {
        return Err("EXPORT_IDENTITY_FAILED".into());
    }
    if let Some(cli) = &field_cli {
        let call = |case: &str, field: &str, record: &str| {
            std::process::Command::new(cli)
                .arg("inspect-research-field")
                .arg(&bundle)
                .arg(case)
                .arg(field)
                .arg(record)
                .output()
                .map_err(|e| e.to_string())
        };
        let response = call("experimental-case-1", "displacement", "0")?;
        let value: serde_json::Value =
            serde_json::from_slice(&response.stdout).map_err(|e| e.to_string())?;
        if !response.status.success()
            || value["units"] != "m"
            || value["values"].as_array().is_none_or(|v| v.len() != 3)
            || value["values"] != serde_json::json!([0., 0., 0.])
            || !call("experimental-case-1", "stress", "0")?.status.success()
            || call("wrong-case", "displacement", "0")?.status.success()
            || call("experimental-case-1", "displacement", "999")?
                .status
                .success()
        {
            return Err("FIELD_CLI_INSPECTION_INVALID".into());
        }
    }
    let manifest_path = bundle.join("manifest.json");
    let original_manifest = fs::read(&manifest_path).map_err(|e| e.to_string())?;
    let mut modified: serde_json::Value =
        serde_json::from_slice(&original_manifest).map_err(|e| e.to_string())?;
    modified["result"]["evidence_scope"]["material_to_process_profile"] =
        serde_json::json!("verified");
    fs::write(
        &manifest_path,
        serde_json::to_vec(&modified).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if gendesign_artifacts::research_bundle::verify_bundle(&bundle).is_ok() {
        return Err("FALSE_SCOPE_ACCEPTED".into());
    }
    modified["result"]
        .as_object_mut()
        .ok_or("INVALID_RESULT")?
        .remove("evidence_scope");
    fs::write(
        &manifest_path,
        serde_json::to_vec(&modified).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    gendesign_artifacts::research_bundle::verify_bundle(&bundle)?;
    fs::write(&manifest_path, original_manifest).map_err(|e| e.to_string())?;
    let original_digest = exported["base_input_sha256"]
        .as_str()
        .ok_or("INPUT_HASH_MISSING")?;
    if fs::read(bundle.join("blobs").join(original_digest)).map_err(|e| e.to_string())? != input {
        return Err("EXPORT_INPUT_CHANGED".into());
    }
    if service.research_export(&project, &job, &bundle).is_ok()
        || service
            .research_export(
                &gendesign_contracts::id(),
                &job,
                &dir.path().join("other-export"),
            )
            .is_ok()
    {
        return Err("EXPORT_SCOPE_FAILED".into());
    }
    let corrupt = bundle.join("worker/stress-000000.bin");
    let mut data = fs::read(&corrupt).map_err(|e| e.to_string())?;
    data[0] ^= 1;
    fs::write(&corrupt, data).map_err(|e| e.to_string())?;
    if gendesign_artifacts::research_bundle::verify_bundle(&bundle).is_ok() {
        return Err("EXPORT_CORRUPTION_ACCEPTED".into());
    }
    if let Some(cli) = &field_cli
        && std::process::Command::new(cli)
            .arg("inspect-research-field")
            .arg(&bundle)
            .args(["experimental-case-1", "displacement", "0"])
            .status()
            .map_err(|e| e.to_string())?
            .success()
    {
        return Err("FIELD_CLI_CORRUPTION_ACCEPTED".into());
    }
    println!(
        "{}",
        serde_json::json!({"backend_mismatch_refused":true,"rehashed_wrong_mesh_refused":true,"corruption_refused":true,"failed_import_blobs_hidden":true,"recovery_invalidates_attempt":true,"replay_refused":true,"current_published":true,"duplicate_refused":true,"project_isolation":true,"export_verified":true,"export_corruption_refused":true,"export_overwrite_refused":true,"scope_claim_tampering_refused":true,"legacy_scope_missing_accepted":true,"artifacts":artifacts.len(),"qualification":"research_only_unqualified"})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
