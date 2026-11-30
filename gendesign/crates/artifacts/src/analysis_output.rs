//! Snapshot, verify and stage versioned Hex8 output; this never publishes a run.
use crate::Store;
use gendesign_analysis::{
    analysis_worker::{parse_document, read_inputs, write_new},
    multicase::HexStudy,
};
use gendesign_contracts::{
    Artifact, MAX_ANALYSIS_ARTIFACT,
    analysis_contract::{AnalysisCaseManifest, AnalysisWorkerOutput, CaseEvidence, parse_artifact},
    canonical, digest,
    field::{FieldManifest, Location, Quantity},
};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

#[cfg(test)]
#[path = "analysis_output_tests.rs"]
mod tests;

struct Snapshot(PathBuf);
impl Drop for Snapshot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Snapshot {
    fn new(store: &Store) -> Result<Self, String> {
        let path = store
            .root
            .join(format!(".analysis-verify-{}", gendesign_contracts::id()));
        let builder = {
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                let mut builder = fs::DirBuilder::new();
                builder.mode(0o700);
                builder
            }
            #[cfg(not(unix))]
            {
                fs::DirBuilder::new()
            }
        };
        builder.create(&path).map_err(|e| e.to_string())?;
        Ok(Self(path))
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Summary {
    schema_version: u32,
    free_relative_residual: f64,
    force_imbalance_n: [f64; 3],
    moment_imbalance_nm: [f64; 3],
    strain_energy_j: f64,
    applied_work_j: f64,
    constraint_work_j: f64,
    energy_balance_error_j: f64,
    iterations: u64,
}
fn summary(bytes: &[u8]) -> Result<(), String> {
    let s: Summary = parse_document(bytes, "analysis_numerical_summary")?;
    let value: serde_json::Value = parse_document(bytes, "analysis_numerical_summary")?;
    if s.schema_version != 1
        || s.iterations > 20000
        || !s.free_relative_residual.is_finite()
        || !(0.0..=1e-8).contains(&s.free_relative_residual)
        || s.strain_energy_j < 0.0
        || [
            s.strain_energy_j,
            s.applied_work_j,
            s.constraint_work_j,
            s.energy_balance_error_j,
        ]
        .iter()
        .any(|v| !v.is_finite())
        || s.force_imbalance_n
            .iter()
            .chain(&s.moment_imbalance_nm)
            .any(|v| !v.is_finite())
        || !crate::research_field_import::valid_optional_energy_balance(&value)
    {
        return Err("ANALYSIS_NUMERICAL_SUMMARY_INVALID".into());
    }
    Ok(())
}
fn directory(path: &Path) -> Result<(), String> {
    if !fs::symlink_metadata(path)
        .map_err(|e| e.to_string())?
        .is_dir()
    {
        return Err("ANALYSIS_OUTPUT_DIRECTORY_INVALID".into());
    }
    Ok(())
}
fn file(path: &Path) -> Result<Vec<u8>, String> {
    gendesign_analysis::worker_input::read_file_no_symlink(
        path,
        MAX_ANALYSIS_ARTIFACT as u64,
        "ANALYSIS_OUTPUT_FILE_INVALID",
    )
}
fn exact_set(path: &Path, expected: &BTreeSet<String>) -> Result<(), String> {
    let actual = fs::read_dir(path)
        .map_err(|e| e.to_string())?
        .map(|e| {
            e.map_err(|e| e.to_string()).and_then(|e| {
                e.file_name()
                    .into_string()
                    .map_err(|_| "ANALYSIS_OUTPUT_NAME_INVALID".into())
            })
        })
        .collect::<Result<BTreeSet<_>, String>>()?;
    if &actual != expected {
        return Err("ANALYSIS_OUTPUT_FILE_SET_MISMATCH".into());
    }
    Ok(())
}
struct Pending {
    path: PathBuf,
    role: String,
    media: &'static str,
    artifact: Artifact,
}
fn copy(
    snapshot: &Path,
    source: &Path,
    name: &str,
    role: &str,
    media: &'static str,
    expected: Option<&str>,
    pending: &mut Vec<Pending>,
) -> Result<Vec<u8>, String> {
    let bytes = file(&source.join(name))?;
    let hash = digest(&bytes);
    if expected.is_some_and(|v| v != hash) {
        return Err("ANALYSIS_OUTPUT_DIGEST_MISMATCH".into());
    }
    let path = snapshot.join(name);
    write_new(&path, &bytes)?;
    pending.push(Pending {
        path,
        role: role.into(),
        media,
        artifact: Artifact {
            digest: hash,
            bytes: bytes.len() as u64,
            role: role.into(),
            media_type: media.into(),
        },
    });
    Ok(bytes)
}
pub struct VerifiedWorkerOutput {
    pub output: Artifact,
    pub cases: Vec<CaseEvidence>,
    pub artifacts: Vec<Artifact>,
}
/// The caller must reap the trusted worker first. Only the new private snapshot
/// is used by numerical checks and import, never mutable original files again.
pub fn verify_and_import(
    store: &Store,
    input_dir: &Path,
    output_dir: &Path,
) -> Result<VerifiedWorkerOutput, String> {
    let gendesign_analysis::analysis_worker::WorkerInputs {
        order,
        order_bytes,
        request,
        revision,
        input,
        ..
    } = read_inputs(input_dir)?;
    let study: HexStudy = parse_artifact(&request.input, &input, "analysis_input")?;
    directory(output_dir)?;
    let raw = file(&output_dir.join("manifest.json"))?;
    let output: AnalysisWorkerOutput = parse_document(&raw, "analysis_worker_output")?;
    output.bind_native_input(&request, &revision)?;
    if output.schema_version != 1
        || output.work_order_sha256 != digest(&order_bytes)
        || output.run_id != order.run_id
        || output.generation != order.generation
        || output.request_sha256 != order.request_sha256
        || output.cases.len() != request.cases.len()
    {
        return Err("ANALYSIS_WORKER_OUTPUT_BINDING_INVALID".into());
    }
    let snapshot = Snapshot::new(store)?;
    let mut pending = Vec::new();
    copy(
        &snapshot.0,
        output_dir,
        "manifest.json",
        "analysis_worker_output",
        "application/json",
        Some(&digest(&raw)),
        &mut pending,
    )?;
    let mut expected_root = BTreeSet::from(["manifest.json".to_owned()]);
    let mut evidence = Vec::new();
    let mesh_bytes = serde_json::to_vec(&study.mesh).map_err(|e| e.to_string())?;
    let ordering_bytes = gendesign_analysis::field_output::ordering_bytes()?;
    for (index, (entry, case)) in output.cases.iter().zip(&study.cases).enumerate() {
        let name = format!("case-{index:04}");
        if entry.name != case.name || entry.directory != name {
            return Err("ANALYSIS_OUTPUT_CASE_ORDER_MISMATCH".into());
        }
        expected_root.insert(name.clone());
        let original = output_dir.join(&name);
        directory(&original)?;
        let target = snapshot.0.join(&name);
        fs::create_dir(&target).map_err(|e| e.to_string())?;
        let bytes = copy(
            &target,
            &original,
            "manifest.json",
            "analysis_case_manifest",
            "application/json",
            Some(&entry.manifest_sha256),
            &mut pending,
        )?;
        let child: AnalysisCaseManifest = parse_document(&bytes, "analysis_case_manifest")?;
        if child.schema_version != 1
            || child.case_name != case.name
            || child.mesh_sha256 != request.mesh_sha256
            || child.ordering_sha256 != digest(&ordering_bytes)
            || child.chunked_fields.len() != 4
        {
            return Err("ANALYSIS_OUTPUT_CASE_BINDING_INVALID".into());
        }
        if copy(
            &target,
            &original,
            "mesh.json",
            "analysis_mesh",
            "application/json",
            Some(&request.mesh_sha256),
            &mut pending,
        )? != mesh_bytes
        {
            return Err("ANALYSIS_OUTPUT_MESH_MISMATCH".into());
        }
        if copy(
            &target,
            &original,
            "ordering.json",
            "analysis_ordering",
            "application/json",
            Some(&child.ordering_sha256),
            &mut pending,
        )? != ordering_bytes
        {
            return Err("ANALYSIS_OUTPUT_ORDERING_MISMATCH".into());
        }
        let bytes = copy(
            &target,
            &original,
            "summary.json",
            "analysis_numerical_summary",
            "application/json",
            Some(&child.summary_sha256),
            &mut pending,
        )?;
        summary(&bytes)?;
        let summary_artifact = pending
            .last()
            .ok_or("ANALYSIS_SNAPSHOT_INVALID")?
            .artifact
            .clone();
        let mut expected = BTreeSet::from([
            "manifest.json".into(),
            "mesh.json".into(),
            "ordering.json".into(),
            "summary.json".into(),
        ]);
        let mut manifests = std::collections::BTreeMap::new();
        for (field, components, quantity, location, count) in [
            (
                "displacement",
                3,
                Quantity::Displacement,
                Location::Node,
                study.mesh.nodes_m.len(),
            ),
            (
                "reaction",
                3,
                Quantity::Reaction,
                Location::Node,
                study.mesh.nodes_m.len(),
            ),
            (
                "strain",
                6,
                Quantity::Strain,
                Location::IntegrationPoint,
                study.mesh.cells.len() * 8,
            ),
            (
                "stress",
                6,
                Quantity::Stress,
                Location::IntegrationPoint,
                study.mesh.cells.len() * 8,
            ),
        ] {
            let descriptor = child
                .chunked_fields
                .get(field)
                .ok_or("ANALYSIS_OUTPUT_FIELD_MISSING")?;
            let filename = format!("{field}.manifest.json");
            if descriptor.file != filename {
                return Err("ANALYSIS_OUTPUT_FIELD_NAME_INVALID".into());
            }
            expected.insert(filename.clone());
            let role = format!("analysis_{field}_manifest");
            let bytes = copy(
                &target,
                &original,
                &filename,
                &role,
                "application/json",
                Some(&descriptor.sha256),
                &mut pending,
            )?;
            let manifest_artifact = pending
                .last()
                .ok_or("ANALYSIS_SNAPSHOT_INVALID")?
                .artifact
                .clone();
            let manifest: FieldManifest = parse_document(&bytes, &role)?;
            manifest.validate()?;
            if manifest.mesh_sha256 != request.mesh_sha256
                || manifest.ordering_sha256 != child.ordering_sha256
                || manifest.case_id != case.name
                || manifest.record_count != count as u64
                || canonical(&manifest.quantity)? != canonical(&quantity)?
                || canonical(&manifest.location)? != canonical(&location)?
            {
                return Err("ANALYSIS_OUTPUT_FIELD_BINDING_INVALID".into());
            }
            let per_chunk = (1024 * 1024) / (components * 8);
            if manifest.chunks.len() != count.div_ceil(per_chunk) {
                return Err("ANALYSIS_OUTPUT_CHUNK_LAYOUT_INVALID".into());
            }
            for (i, chunk) in manifest.chunks.iter().enumerate() {
                if chunk.start_record != (i * per_chunk) as u64
                    || chunk.record_count != (count - i * per_chunk).min(per_chunk) as u64
                {
                    return Err("ANALYSIS_OUTPUT_CHUNK_LAYOUT_INVALID".into());
                }
                let filename = format!("{field}-{i:06}.bin");
                expected.insert(filename.clone());
                let bytes = copy(
                    &target,
                    &original,
                    &filename,
                    "analysis_field_chunk",
                    "application/octet-stream",
                    Some(&chunk.sha256),
                    &mut pending,
                )?;
                manifest.verify_chunk(i, &bytes)?;
            }
            manifests.insert(field.to_owned(), manifest_artifact);
        }
        exact_set(&original, &expected)?;
        let global = crate::research_multicase::verify_case_numerics(&target, &study, case)?;
        let receipt = canonical(
            &json!({"schema_version":1,"run_id":order.run_id,"generation":order.generation,"request_sha256":order.request_sha256,"work_order_sha256":output.work_order_sha256,"case_name":case.name,"mesh_sha256":request.mesh_sha256,"fields":manifests,"summary":summary_artifact,"global_equilibrium":global,"checks":["displacement_strain","constitutive_stress","integrated_residual_and_reaction","integrated_energy","work","global_equilibrium"],"analysis_admitted":false,"qualification":"numerical_consistency_only"}),
        )?;
        let path = target.join("numerical-receipt.json");
        write_new(&path, &receipt)?;
        let numerical_receipt = Artifact {
            digest: digest(&receipt),
            bytes: receipt.len() as u64,
            role: "analysis_numerical_receipt".into(),
            media_type: "application/json".into(),
        };
        pending.push(Pending {
            path,
            role: numerical_receipt.role.clone(),
            media: "application/json",
            artifact: numerical_receipt.clone(),
        });
        let get = |name: &str| {
            manifests
                .get(name)
                .cloned()
                .ok_or("ANALYSIS_OUTPUT_FIELD_MISSING")
        };
        evidence.push(CaseEvidence {
            case_name: case.name.clone(),
            mesh_sha256: request.mesh_sha256.clone(),
            displacement: get("displacement")?,
            strain: get("strain")?,
            stress: get("stress")?,
            numerical_receipt,
        });
    }
    exact_set(output_dir, &expected_root)?;
    let mut artifacts = Vec::new();
    for item in pending {
        let bytes = file(&item.path)?;
        if digest(&bytes) != item.artifact.digest {
            return Err("ANALYSIS_SNAPSHOT_CHANGED".into());
        }
        artifacts.push(store.put_limited(&item.role, item.media, &bytes, MAX_ANALYSIS_ARTIFACT)?);
    }
    let output = artifacts
        .first()
        .cloned()
        .ok_or("ANALYSIS_OUTPUT_MISSING")?;
    Ok(VerifiedWorkerOutput {
        output,
        cases: evidence,
        artifacts,
    })
}
