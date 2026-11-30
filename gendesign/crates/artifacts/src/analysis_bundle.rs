//! Exact historical numerical export and independent, offline field verification.
use crate::Store;
use gendesign_analysis::analysis_worker::{parse_document, write_new};
use gendesign_contracts::{
    Artifact, MAX_ANALYSIS_ARTIFACT, Request,
    analysis_bundle::AnalysisBundle,
    analysis_contract::{
        AnalysisCaseManifest, AnalysisEvidence, AnalysisPurpose, AnalysisRequest, AnalysisRun,
        AnalysisWorkerOutput, RunState, parse_artifact, parse_request,
    },
    analysis_execution::{ExecutionRecord, SupervisedCase, SupervisionReceipt},
    canonical, digest,
    field::FieldManifest,
    valid_digest, valid_id,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const MAX_BLOBS: usize = 8192;
const MAX_TOTAL: u64 = 4 * 1024 * 1024 * 1024;
struct Reader<F> {
    read: F,
    blobs: BTreeMap<String, u64>,
}
impl<F: FnMut(&str) -> Result<Vec<u8>, String>> Reader<F> {
    fn bytes(&mut self, hash: &str) -> Result<Vec<u8>, String> {
        if !valid_digest(hash) {
            return Err("ANALYSIS_BUNDLE_DIGEST_INVALID".into());
        }
        let bytes = (self.read)(hash)?;
        if bytes.is_empty() || bytes.len() > MAX_ANALYSIS_ARTIFACT || digest(&bytes) != hash {
            return Err("ANALYSIS_BUNDLE_BLOB_CORRUPT".into());
        }
        self.blobs.insert(hash.into(), bytes.len() as u64);
        if self.blobs.len() > MAX_BLOBS || self.blobs.values().sum::<u64>() > MAX_TOTAL {
            return Err("ANALYSIS_BUNDLE_SIZE_LIMIT".into());
        }
        Ok(bytes)
    }
    fn artifact(&mut self, a: &Artifact) -> Result<Vec<u8>, String> {
        let bytes = self.bytes(&a.digest)?;
        if a.bytes != bytes.len() as u64 {
            return Err("ANALYSIS_BUNDLE_ARTIFACT_SIZE".into());
        }
        Ok(bytes)
    }
    fn json<T: DeserializeOwned>(&mut self, a: &Artifact, role: &str) -> Result<T, String> {
        parse_artifact(a, &self.artifact(a)?, role)
    }
    fn hash_json<T: DeserializeOwned>(&mut self, hash: &str, role: &str) -> Result<T, String> {
        parse_document(&self.bytes(hash)?, role)
    }
}
struct Graph {
    blobs: BTreeMap<String, u64>,
    files: BTreeMap<PathBuf, String>,
    inline: BTreeMap<PathBuf, Vec<u8>>,
    run: AnalysisRun,
    original_receipts: Vec<Artifact>,
    evidence: AnalysisEvidence,
    output: Artifact,
}
fn graph<F>(b: &AnalysisBundle, read: F) -> Result<Graph, String>
where
    F: FnMut(&str) -> Result<Vec<u8>, String>,
{
    if b.schema_version != 1
        || !valid_id(&b.project_id)
        || !valid_id(&b.run_id)
        || b.history.is_empty()
        || b.history.len() > 512
    {
        return Err("ANALYSIS_BUNDLE_IDENTITY_INVALID".into());
    }
    let mut r = Reader {
        read,
        blobs: BTreeMap::new(),
    };
    let request_bytes = r.artifact(&b.request)?;
    let request = parse_request(&request_bytes)?;
    let _: AnalysisRequest = parse_artifact(&b.request, &request_bytes, "analysis_request")?;
    if canonical(&request)? != request_bytes
        || request.purpose != AnalysisPurpose::NumericalVerification
        || request.project_id != b.project_id
    {
        return Err("ANALYSIS_BUNDLE_REQUEST_INVALID".into());
    }
    request.bind_revision(&b.revision)?;
    for a in [
        &request.input,
        &request.material_profile,
        &b.revision.source,
        &b.revision.surface,
        &b.revision.face_map,
    ]
    .into_iter()
    .chain(
        [
            &request.geometry_evidence,
            &request.material_evidence,
            &request.boundary_evidence,
        ]
        .into_iter()
        .flatten(),
    ) {
        r.artifact(a)?;
    }
    let mut previous: Option<AnalysisRun> = None;
    for a in &b.history {
        let run: AnalysisRun = r.json(a, "analysis_run_record")?;
        run.validate()?;
        if digest(&canonical(&run)?) != a.digest
            || run.project_id != b.project_id
            || run.run_id != b.run_id
            || run.study_id != request.study_id
            || run.request_sha256 != b.request.digest
        {
            return Err("ANALYSIS_BUNDLE_HISTORY_BINDING_INVALID".into());
        }
        if let Some(prior) = previous {
            prior.validate_successor(&run)?;
        } else if run.generation != 1 || !matches!(run.state, RunState::Queued) {
            return Err("ANALYSIS_BUNDLE_INITIAL_RECORD_INVALID".into());
        }
        if let RunState::Running { execution } | RunState::Completed { execution, .. } = &run.state
        {
            let plan: ExecutionRecord = r.json(execution, "analysis_execution_record")?;
            plan.bind_run(&request, &run, &r.artifact(&plan.work_order)?)?;
        }
        previous = Some(run);
    }
    let run = previous.ok_or("ANALYSIS_BUNDLE_HISTORY_MISSING")?;
    let RunState::Completed {
        execution,
        evidence,
    } = &run.state
    else {
        return Err("ANALYSIS_RUN_NOT_COMPLETED".into());
    };
    let evidence: AnalysisEvidence = r.json(evidence, "analysis_result_evidence")?;
    evidence.bind_completed(&request, &run)?;
    let plan: ExecutionRecord = r.json(execution, "analysis_execution_record")?;
    let mut files = BTreeMap::from([
        (
            PathBuf::from("input/request.json"),
            b.request.digest.clone(),
        ),
        (
            PathBuf::from("input/work-order.json"),
            plan.work_order.digest.clone(),
        ),
        (
            PathBuf::from("input/input.json"),
            request.input.digest.clone(),
        ),
        (
            PathBuf::from("input/material-profile.json"),
            request.material_profile.digest.clone(),
        ),
    ]);
    if gendesign_analysis::request_binding::needs_native_evidence(&request) {
        for (name, artifact) in [
            ("input/source-cad.json", Some(&b.revision.source)),
            ("input/face-map.json", Some(&b.revision.face_map)),
            (
                "input/geometry-evidence.json",
                request.geometry_evidence.as_ref(),
            ),
            (
                "input/boundary-evidence.json",
                request.boundary_evidence.as_ref(),
            ),
        ] {
            let artifact = artifact.ok_or("ANALYSIS_NATIVE_EVIDENCE_PAIR_REQUIRED")?;
            files.insert(PathBuf::from(name), artifact.digest.clone());
        }
    }
    let inline = BTreeMap::from([(
        PathBuf::from("input/revision.json"),
        canonical(&b.revision)?,
    )]);
    let mut common: Option<Artifact> = None;
    let mut original_receipts = Vec::new();
    let mut output_descriptor = None;
    for (i, case) in evidence.cases.iter().enumerate() {
        let wrapper: SupervisedCase =
            r.json(&case.numerical_receipt, "analysis_numerical_receipt")?;
        wrapper.bind_case(&request, &run, case)?;
        if let Some(a) = common.as_ref()
            && canonical(a)? != canonical(&wrapper.supervision)?
        {
            return Err("ANALYSIS_BUNDLE_SUPERVISION_MISMATCH".into());
        }
        common = Some(wrapper.supervision.clone());
        let supervision: SupervisionReceipt =
            r.json(&wrapper.supervision, "analysis_supervision_receipt")?;
        supervision.bind_execution(&plan, execution)?;
        let output: AnalysisWorkerOutput = r.json(&supervision.output, "analysis_worker_output")?;
        if output.schema_version != 1
            || output.run_id != run.run_id
            || output.generation != run.generation
            || output.request_sha256 != run.request_sha256
            || output.work_order_sha256 != plan.work_order.digest
            || output.cases.len() != evidence.cases.len()
            || output.cases[i].name != case.case_name
            || output.cases[i].directory != format!("case-{i:04}")
        {
            return Err("ANALYSIS_BUNDLE_OUTPUT_BINDING_INVALID".into());
        }
        files.insert(
            PathBuf::from("output/manifest.json"),
            supervision.output.digest.clone(),
        );
        output_descriptor = Some(supervision.output);
        let entry = &output.cases[i];
        let child: AnalysisCaseManifest =
            r.hash_json(&entry.manifest_sha256, "analysis_case_manifest")?;
        if child.schema_version != 1
            || child.case_name != case.case_name
            || child.mesh_sha256 != request.mesh_sha256
            || child.chunked_fields.len() != 4
        {
            return Err("ANALYSIS_BUNDLE_CASE_BINDING_INVALID".into());
        }
        let base = PathBuf::from("output").join(format!("case-{i:04}"));
        files.insert(base.join("manifest.json"), entry.manifest_sha256.clone());
        for (name, hash) in [
            ("mesh.json", &child.mesh_sha256),
            ("ordering.json", &child.ordering_sha256),
            ("summary.json", &child.summary_sha256),
        ] {
            r.bytes(hash)?;
            files.insert(base.join(name), hash.clone());
        }
        let original: Value = r.json(&wrapper.verification, "analysis_numerical_receipt")?;
        for field in ["displacement", "reaction", "strain", "stress"] {
            let d = child
                .chunked_fields
                .get(field)
                .ok_or("ANALYSIS_BUNDLE_FIELD_MISSING")?;
            if d.file != format!("{field}.manifest.json") {
                return Err("ANALYSIS_BUNDLE_FIELD_PATH_INVALID".into());
            }
            let manifest: FieldManifest = r.hash_json(&d.sha256, "analysis_field_manifest")?;
            manifest.validate()?;
            let a: Artifact = serde_json::from_value(original["fields"][field].clone())
                .map_err(|e| e.to_string())?;
            let expected = match field {
                "displacement" => Some(&case.displacement),
                "strain" => Some(&case.strain),
                "stress" => Some(&case.stress),
                _ => None,
            };
            if a.digest != d.sha256 || a.role != format!("analysis_{field}_manifest") {
                return Err("ANALYSIS_BUNDLE_FIELD_BINDING_INVALID".into());
            }
            if let Some(expected) = expected
                && canonical(expected)? != canonical(&a)?
            {
                return Err("ANALYSIS_BUNDLE_FIELD_BINDING_INVALID".into());
            }
            r.artifact(&a)?;
            files.insert(base.join(&d.file), d.sha256.clone());
            for (j, chunk) in manifest.chunks.iter().enumerate() {
                let bytes = r.bytes(&chunk.sha256)?;
                manifest.verify_chunk(j, &bytes)?;
                files.insert(
                    base.join(format!("{field}-{j:06}.bin")),
                    chunk.sha256.clone(),
                );
            }
        }
        // Numerical verification below recomputes the entire original receipt;
        // do not accept its checks, summary or equilibrium claims as evidence here.
        original_receipts.push(wrapper.verification);
    }
    Ok(Graph {
        blobs: r.blobs,
        files,
        inline,
        run,
        original_receipts,
        evidence,
        output: output_descriptor.ok_or("ANALYSIS_BUNDLE_OUTPUT_MISSING")?,
    })
}
/// Derive the exact closure without trusting a caller-supplied blob list.
/// The caller must enforce project ownership in `read`.
pub fn describe<F>(mut b: AnalysisBundle, read: F) -> Result<AnalysisBundle, String>
where
    F: FnMut(&str) -> Result<Vec<u8>, String>,
{
    b.blobs = graph(&b, read)?.blobs;
    Ok(b)
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!(
            "gendesign-analysis-bundle-{}",
            gendesign_contracts::id()
        ));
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
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn file(path: &Path) -> Result<Vec<u8>, String> {
    gendesign_analysis::worker_input::read_file_no_symlink(
        path,
        MAX_ANALYSIS_ARTIFACT as u64,
        "ANALYSIS_BUNDLE_FILE_INVALID",
    )
}
fn directory(path: &Path) -> Result<(), String> {
    if !fs::symlink_metadata(path)
        .map_err(|e| e.to_string())?
        .is_dir()
    {
        return Err("ANALYSIS_BUNDLE_DIRECTORY_INVALID".into());
    }
    Ok(())
}
fn exact(path: &Path, expected: BTreeSet<String>) -> Result<(), String> {
    let actual = fs::read_dir(path)
        .map_err(|e| e.to_string())?
        .map(|entry| {
            entry
                .map_err(|e| e.to_string())?
                .file_name()
                .into_string()
                .map_err(|_| "ANALYSIS_BUNDLE_FILENAME_INVALID".to_string())
        })
        .collect::<Result<BTreeSet<_>, String>>()?;
    if actual != expected {
        return Err("ANALYSIS_BUNDLE_FILE_SET_MISMATCH".into());
    }
    Ok(())
}
fn validate_index(b: &AnalysisBundle) -> Result<(), String> {
    if b.blobs.is_empty()
        || b.blobs.len() > MAX_BLOBS
        || b.blobs
            .values()
            .any(|n| *n == 0 || *n > MAX_ANALYSIS_ARTIFACT as u64)
        || b.blobs.values().sum::<u64>() > MAX_TOTAL
        || b.blobs.keys().any(|h| !valid_digest(h))
    {
        return Err("ANALYSIS_BUNDLE_INDEX_INVALID".into());
    }
    Ok(())
}
fn inspect_staged(
    b: &AnalysisBundle,
    store: &Store,
    scratch: &Path,
    selection: Option<(&str, &str, u64)>,
) -> Result<Value, String> {
    validate_index(b)?;
    let g = graph(b, |hash| store.read_limited(hash, MAX_ANALYSIS_ARTIFACT))?;
    if g.blobs != b.blobs {
        return Err("ANALYSIS_BUNDLE_BLOB_CLOSURE_MISMATCH".into());
    }
    let materialized = scratch.join("materialized");
    fs::create_dir(&materialized).map_err(|e| e.to_string())?;
    for (name, hash) in &g.files {
        let path = materialized.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        write_new(&path, &store.read_limited(hash, MAX_ANALYSIS_ARTIFACT)?)?;
    }
    for (name, bytes) in &g.inline {
        write_new(&materialized.join(name), bytes)?;
    }
    let checked = crate::analysis_output::verify_and_import(
        store,
        &materialized.join("input"),
        &materialized.join("output"),
    )?;
    if canonical(&checked.output)? != canonical(&g.output)?
        || checked.cases.len() != g.original_receipts.len()
    {
        return Err("ANALYSIS_BUNDLE_VERIFICATION_MISMATCH".into());
    }
    for ((fresh, original), case) in checked
        .cases
        .iter()
        .zip(&g.original_receipts)
        .zip(&g.evidence.cases)
    {
        if canonical(&fresh.numerical_receipt)? != canonical(original)?
            || canonical(&fresh.displacement)? != canonical(&case.displacement)?
            || canonical(&fresh.strain)? != canonical(&case.strain)?
            || canonical(&fresh.stress)? != canonical(&case.stress)?
        {
            return Err("ANALYSIS_BUNDLE_NUMERICAL_RECEIPT_MISMATCH".into());
        }
    }
    let mut result = json!({"schema_version":1,"bundle_manifest_sha256":digest(&canonical(b)?),"project_id":b.project_id,"run_id":b.run_id,
        "study_id":b.revision.study.study_id,"revision_id":b.revision.revision_id,
        "request_sha256":g.run.request_sha256,"generation":g.run.generation,"history_records":b.history.len(),"blob_count":b.blobs.len(),
        "case_names":g.evidence.cases.iter().map(|c|&c.case_name).collect::<Vec<_>>(),
        "verified":true,"numerical_checks":"recomputed_from_frozen_inputs_and_fields",
        "source_authenticated":false,"analysis_admitted":false,"qualification":"numerical_consistency_only"});
    if let Some((case, quantity, record)) = selection {
        let (components, units, convention) = match quantity {
            "displacement" => (3, "m", "x, y, z in part frame"),
            "reaction" => (3, "N", "x, y, z in part frame"),
            "stress" => (
                6,
                "Pa",
                "xx, yy, zz, xy, yz, zx; tensor shear in part frame",
            ),
            "strain" => (
                6,
                "dimensionless",
                "xx, yy, zz, xy, yz, zx; engineering shear in part frame",
            ),
            _ => return Err("ANALYSIS_FIELD_QUANTITY_INVALID".into()),
        };
        let index = g
            .evidence
            .cases
            .iter()
            .position(|c| c.case_name == case)
            .ok_or("ANALYSIS_FIELD_CASE_NOT_FOUND")?;
        let dir = materialized.join("output").join(format!("case-{index:04}"));
        let field: FieldManifest = parse_document(
            &file(&dir.join(format!("{quantity}.manifest.json")))?,
            "analysis_field_manifest",
        )?;
        let values = crate::research_inspection::read_record(&field, record, components, |i| {
            store.read_limited(&field.chunks[i].sha256, MAX_ANALYSIS_ARTIFACT)
        })?;
        let mesh: Value = parse_document(&file(&dir.join("mesh.json"))?, "analysis_mesh")?;
        let ordering: Value =
            parse_document(&file(&dir.join("ordering.json"))?, "analysis_ordering")?;
        let entity =
            crate::research_inspection::mesh_entity(&mesh, &ordering, &field.location, record)?;
        result["field"] = json!({"case_name":case,"quantity":quantity,"record_index":record,
            "mesh_entity":entity,"location":field.location,"values":values,"units":units,
            "component_convention":convention,"mesh_sha256":field.mesh_sha256,"ordering_sha256":field.ordering_sha256});
    }
    Ok(result)
}
/// Snapshot all declared bytes before graph and numerical verification; never trust a live service.
pub fn inspect(root: &Path) -> Result<Value, String> {
    inspect_selected(root, None)
}
/// Inspect one exact field sample only after full offline numerical verification.
pub fn inspect_field(
    root: &Path,
    case: &str,
    quantity: &str,
    record: u64,
) -> Result<Value, String> {
    if !["displacement", "reaction", "strain", "stress"].contains(&quantity) {
        return Err("ANALYSIS_FIELD_QUANTITY_INVALID".into());
    }
    inspect_selected(root, Some((case, quantity, record)))
}
fn inspect_selected(root: &Path, selection: Option<(&str, &str, u64)>) -> Result<Value, String> {
    directory(root)?;
    directory(&root.join("blobs"))?;
    exact(
        root,
        BTreeSet::from(["manifest.json".into(), "blobs".into()]),
    )?;
    let raw = file(&root.join("manifest.json"))?;
    let b: AnalysisBundle = parse_document(&raw, "analysis_bundle")?;
    if canonical(&b)? != raw {
        return Err("ANALYSIS_BUNDLE_MANIFEST_NOT_CANONICAL".into());
    }
    validate_index(&b)?;
    exact(&root.join("blobs"), b.blobs.keys().cloned().collect())?;
    let scratch = Scratch::new()?;
    let store = Store::open(&scratch.0.join("blobs"))?;
    for (hash, size) in &b.blobs {
        let bytes = file(&root.join("blobs").join(hash))?;
        if bytes.len() as u64 != *size || digest(&bytes) != *hash {
            return Err("ANALYSIS_BUNDLE_BLOB_CORRUPT".into());
        }
        store.put_limited(
            "analysis_bundle_blob",
            "application/octet-stream",
            &bytes,
            MAX_ANALYSIS_ARTIFACT,
        )?;
    }
    inspect_staged(&b, &store, &scratch.0, selection)
}
/// Download only a completed historical run, verify it, then publish a no-clobber bundle.
/// Blobs travel as JSON byte arrays through `Request::Artifact` (for socket clients).
pub fn export<F>(project: &str, run: &str, dest: &Path, request: F) -> Result<Value, String>
where
    F: FnMut(Request) -> Result<Value, String>,
{
    let request = std::cell::RefCell::new(request);
    export_with(
        project,
        run,
        dest,
        |r| (request.borrow_mut())(r),
        |hash| {
            let v = (request.borrow_mut())(Request::Artifact {
                project_id: project.into(),
                digest: hash.into(),
            })?;
            if v["digest"] != *hash {
                return Err("ANALYSIS_BUNDLE_DOWNLOAD_CORRUPT".into());
            }
            serde_json::from_value(v["bytes"].clone()).map_err(|e| e.to_string())
        },
    )
}
/// As `export`, but each blob's exact bytes come from `fetch` (for example an
/// in-process, ownership-checked store read) instead of a JSON byte array, so
/// peak memory per blob is proportional to that blob. The published bundle and
/// every integrity check are identical to `export`.
pub fn export_with<F, G>(
    project: &str,
    run: &str,
    dest: &Path,
    mut request: F,
    mut fetch: G,
) -> Result<Value, String>
where
    F: FnMut(Request) -> Result<Value, String>,
    G: FnMut(&str) -> Result<Vec<u8>, String>,
{
    if !valid_id(project) || !valid_id(run) {
        return Err("ANALYSIS_BUNDLE_IDENTITY_INVALID".into());
    }
    if fs::symlink_metadata(dest).is_ok() {
        return Err("ANALYSIS_BUNDLE_DESTINATION_EXISTS".into());
    }
    let value = request(Request::AnalysisExportDescriptor {
        project_id: project.into(),
        run_id: run.into(),
    })?;
    let b: AnalysisBundle = parse_document(&canonical(&value)?, "analysis_bundle")?;
    if b.project_id != project || b.run_id != run {
        return Err("ANALYSIS_BUNDLE_IDENTITY_INVALID".into());
    }
    validate_index(&b)?;
    let scratch = Scratch::new()?;
    let store = Store::open(&scratch.0.join("blobs"))?;
    for (hash, size) in &b.blobs {
        let bytes = fetch(hash)?;
        if bytes.len() as u64 != *size || digest(&bytes) != *hash {
            return Err("ANALYSIS_BUNDLE_DOWNLOAD_CORRUPT".into());
        }
        store.put_limited(
            "analysis_bundle_blob",
            "application/octet-stream",
            &bytes,
            MAX_ANALYSIS_ARTIFACT,
        )?;
    }
    let verified = inspect_staged(&b, &store, &scratch.0, None)?;
    fs::create_dir(dest).map_err(|e| format!("ANALYSIS_BUNDLE_DESTINATION: {e}"))?;
    let outcome = (|| {
        fs::create_dir(dest.join("blobs")).map_err(|e| e.to_string())?;
        for hash in b.blobs.keys() {
            write_new(
                &dest.join("blobs").join(hash),
                &store.read_limited(hash, MAX_ANALYSIS_ARTIFACT)?,
            )?;
        }
        fs::File::open(dest.join("blobs"))
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        write_new(&dest.join("manifest.json"), &canonical(&b)?)?;
        fs::File::open(dest)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        let parent = dest
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::File::open(parent)
            .and_then(|f| f.sync_all())
            .map_err(|e| e.to_string())?;
        Ok(verified)
    })();
    if outcome.is_err() {
        let _ = fs::remove_dir_all(dest);
    }
    outcome
}
