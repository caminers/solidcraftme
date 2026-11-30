//! Verification and content-addressed import of the standalone Tet4 and Hex8 research output.
//! This does not authorize a job, establish mesh quality, or publish a service result.
use crate::Store;
use gendesign_contracts::{Artifact, MAX_ARTIFACT, digest, field::FieldManifest, valid_digest};
use serde_json::{Value, json};
use std::path::Path;

pub(crate) fn valid_optional_energy_balance(v: &Value) -> bool {
    match (v.get("constraint_work_j"), v.get("energy_balance_error_j")) {
        (None, None) => true,
        (Some(c), Some(e)) => {
            let values = [
                v["strain_energy_j"].as_f64(),
                v["applied_work_j"].as_f64(),
                c.as_f64(),
                e.as_f64(),
            ];
            if values.iter().any(|x| x.is_none_or(|y| !y.is_finite())) {
                return false;
            }
            let [Some(energy), Some(work), Some(constraint), Some(error)] = values else {
                return false;
            };
            let expected = 2.0 * energy - work - constraint;
            let scale = (2.0 * energy)
                .abs()
                .max(work.abs())
                .max(constraint.abs())
                .max(1e-30);
            expected.is_finite() && (error - expected).abs() <= 1e-12 * scale
        }
        _ => false,
    }
}
fn read_file(dir: &Path, name: &str) -> Result<Vec<u8>, String> {
    gendesign_analysis::worker_input::read_file_no_symlink(
        &dir.join(name),
        MAX_ARTIFACT as u64,
        "RESEARCH_FILE_INVALID",
    )
}
fn checked(dir: &Path, name: &str, expected: &str) -> Result<Vec<u8>, String> {
    if !valid_digest(expected) {
        return Err("RESEARCH_DIGEST_INVALID".into());
    }
    let b = read_file(dir, name)?;
    if digest(&b) != expected {
        return Err("RESEARCH_DIGEST_MISMATCH".into());
    }
    Ok(b)
}
fn string<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| "RESEARCH_MANIFEST_INVALID".into())
}
/// Bind a verified output mesh to the serialized mesh from the frozen input.
pub fn require_input_mesh(receipt: &Value, expected_digest: &str) -> Result<(), String> {
    let artifacts = receipt["artifacts"]
        .as_array()
        .ok_or("RESEARCH_MESH_IDENTITY")?;
    let mut meshes = artifacts.iter().filter(|a| a["role"] == "research_mesh");
    if !valid_digest(expected_digest)
        || meshes.next().and_then(|a| a["digest"].as_str()) != Some(expected_digest)
        || meshes.next().is_some()
    {
        return Err("RESEARCH_MESH_IDENTITY".into());
    }
    Ok(())
}
/// Import verified blobs. Caller must separately authorize and fence any eventual result publication.
/// Expected identifiers must come from the owning job, not the worker's output.
pub fn import(
    store: &Store,
    dir: &Path,
    revision: &str,
    input_sha: &str,
    surface_sha: &str,
    process_sha: &str,
) -> Result<Value, String> {
    import_for_backend(
        store,
        dir,
        revision,
        input_sha,
        surface_sha,
        process_sha,
        "experimental-rust-tetra-v1",
    )
}
/// Backend is chosen from the frozen input, never from the worker's claim.
pub fn import_for_backend(
    store: &Store,
    dir: &Path,
    revision: &str,
    input_sha: &str,
    surface_sha: &str,
    process_sha: &str,
    backend: &str,
) -> Result<Value, String> {
    verify_impl(
        Some(store),
        dir,
        revision,
        input_sha,
        surface_sha,
        process_sha,
        backend,
        "experimental-case-1",
        false,
    )
}
/// Verify the worker files without modifying a store.
pub fn verify_for_backend(
    dir: &Path,
    revision: &str,
    input_sha: &str,
    surface_sha: &str,
    process_sha: &str,
    backend: &str,
) -> Result<Value, String> {
    verify_impl(
        None,
        dir,
        revision,
        input_sha,
        surface_sha,
        process_sha,
        backend,
        "experimental-case-1",
        false,
    )
}
/// Expected identities for a named research Hex8 case, supplied by its owner.
/// This checks one case only; it does not verify or publish a whole study.
pub struct NamedHexIdentity<'a> {
    pub revision: &'a str,
    pub input_sha: &'a str,
    pub surface_sha: &'a str,
    pub process_sha: &'a str,
    pub case_id: &'a str,
}

/// Verify a named child without importing or publishing its artifacts.
/// The expected values must be derived from trusted frozen input.
pub fn verify_named_hex(dir: &Path, identity: &NamedHexIdentity<'_>) -> Result<Value, String> {
    named_hex_impl(None, dir, identity)
}

/// Stage verified named-case blobs; no references or job result are published.
pub(crate) fn import_named_hex(
    store: &Store,
    dir: &Path,
    identity: &NamedHexIdentity<'_>,
) -> Result<Value, String> {
    named_hex_impl(Some(store), dir, identity)
}

fn named_hex_impl(
    store: Option<&Store>,
    dir: &Path,
    identity: &NamedHexIdentity<'_>,
) -> Result<Value, String> {
    if identity.case_id.is_empty()
        || identity.case_id.len() > 128
        || identity.case_id.trim() != identity.case_id
        || identity.case_id.chars().any(char::is_control)
    {
        return Err("RESEARCH_CASE_ID_INVALID".into());
    }
    verify_impl(
        store,
        dir,
        identity.revision,
        identity.input_sha,
        identity.surface_sha,
        identity.process_sha,
        "experimental-rust-hex8-block-v1",
        identity.case_id,
        true,
    )
}

fn artifact(
    store: Option<&Store>,
    role: &str,
    media_type: &str,
    bytes: &[u8],
) -> Result<Artifact, String> {
    if bytes.is_empty() || bytes.len() > MAX_ARTIFACT {
        return Err("ARTIFACT_SIZE_LIMIT".into());
    }
    match store {
        Some(s) => s.put(role, media_type, bytes),
        None => Ok(Artifact {
            digest: digest(bytes),
            role: role.into(),
            media_type: media_type.into(),
            bytes: bytes.len() as u64,
        }),
    }
}
#[allow(clippy::too_many_arguments)]
fn verify_impl(
    store: Option<&Store>,
    dir: &Path,
    revision: &str,
    input_sha: &str,
    surface_sha: &str,
    process_sha: &str,
    backend: &str,
    case_id: &str,
    require_case_id: bool,
) -> Result<Value, String> {
    let hex = match backend {
        "experimental-rust-tetra-v1" => false,
        "experimental-rust-hex8-block-v1" => true,
        _ => return Err("RESEARCH_BACKEND_UNSUPPORTED".into()),
    };
    let raw = read_file(dir, "manifest.json")?;
    let top: Value = serde_json::from_slice(&raw).map_err(|_| "RESEARCH_MANIFEST_INVALID")?;
    if top["schema_version"] != 1
        || string(&top, "revision_id")? != revision
        || string(&top, "input_sha256")? != input_sha
        || string(&top, "source_surface_sha256")? != surface_sha
        || string(&top, "process_sha256")? != process_sha
        || top["backend"] != backend
        || top["numerical_evidence"] != "unqualified"
        || top["geometry_mapping"] != "unqualified"
        || top["physical_evidence"] != "not_run"
        || top["calibration"] != "unverified"
        || (require_case_id && top["case_id"].as_str() != Some(case_id))
        || (top.get("case_id").is_some() && top["case_id"].as_str() != Some(case_id))
    {
        return Err("RESEARCH_IDENTITY_MISMATCH".into());
    }
    for expected in [input_sha, surface_sha, process_sha] {
        if !valid_digest(expected) {
            return Err("RESEARCH_DIGEST_INVALID".into());
        }
    }
    let mesh_hash = string(&top, "mesh_sha256")?;
    let ordering_hash = string(&top, "ordering_sha256")?;
    let mesh = checked(dir, "mesh.json", mesh_hash)?;
    let ordering = checked(dir, "ordering.json", ordering_hash)?;
    let m: Value = serde_json::from_slice(&mesh).map_err(|_| "RESEARCH_MESH_INVALID")?;
    let nodes = m["nodes_m"].as_array().ok_or("RESEARCH_MESH_INVALID")?;
    let cells = m["cells"].as_array().ok_or("RESEARCH_MESH_INVALID")?;
    if nodes.is_empty()
        || cells.is_empty()
        || nodes.iter().any(|n| {
            n.as_array().is_none_or(|a| {
                a.len() != 3 || a.iter().any(|x| x.as_f64().is_none_or(|v| !v.is_finite()))
            })
        })
        || cells.iter().any(|c| {
            c.as_array().is_none_or(|a| {
                a.len() != if hex { 8 } else { 4 }
                    || a.iter()
                        .any(|x| x.as_u64().is_none_or(|i| i >= nodes.len() as u64))
            })
        })
    {
        return Err("RESEARCH_MESH_INVALID".into());
    }
    let expected_order = if hex {
        json!({"schema_version":1,"mesh_format":"hex8_mesh_json_v1","node_records":"nodes_m array order, zero-based","integration_point_records":"cells array order; x then y then z nested loops, each coordinate [-1/sqrt(3),+1/sqrt(3)]","coordinates":"part frame, metres","cell_node_indices":"zero-based indices into nodes_m"})
    } else {
        json!({"schema_version":1,"mesh_format":"tetra_mesh_json_v1","node_records":"nodes_m array order, zero-based","integration_point_records":"cells array order, one constant-strain point at tetrahedron centroid per cell","coordinates":"part frame, metres","cell_node_indices":"zero-based indices into nodes_m"})
    };
    let order_value: Value =
        serde_json::from_slice(&ordering).map_err(|_| "RESEARCH_ORDERING_INVALID")?;
    if order_value != expected_order {
        return Err("RESEARCH_ORDERING_INVALID".into());
    }
    let mut blobs: Vec<Artifact> = Vec::new();
    blobs.push(artifact(store, "research_mesh", "application/json", &mesh)?);
    blobs.push(artifact(
        store,
        "research_ordering",
        "application/json",
        &ordering,
    )?);
    let tetra_extended = !hex && top.get("summary_sha256").is_some();
    if !hex && tetra_extended != top["chunked_fields"].get("reaction").is_some() {
        return Err("RESEARCH_SUMMARY_INVALID".into());
    }
    if hex || tetra_extended {
        let summary = checked(dir, "summary.json", string(&top, "summary_sha256")?)?;
        let v: Value = serde_json::from_slice(&summary).map_err(|_| "RESEARCH_SUMMARY_INVALID")?;
        if v["schema_version"] != 1
            || !valid_optional_energy_balance(&v)
            || v["free_relative_residual"]
                .as_f64()
                .is_none_or(|x| !x.is_finite() || x < 0. || x > 1e-8)
            || ["strain_energy_j", "applied_work_j"]
                .iter()
                .any(|key| v[*key].as_f64().is_none_or(|x| !x.is_finite()))
            || ["force_imbalance_n", "moment_imbalance_nm"]
                .iter()
                .any(|key| {
                    v[*key].as_array().is_none_or(|a| {
                        a.len() != 3 || a.iter().any(|x| x.as_f64().is_none_or(|v| !v.is_finite()))
                    })
                })
            || v["iterations"].as_u64().is_none()
        {
            return Err("RESEARCH_SUMMARY_INVALID".into());
        }
        blobs.push(artifact(
            store,
            "research_summary",
            "application/json",
            &summary,
        )?);
    }
    let names: &[&str] = if hex || tetra_extended {
        &["displacement", "reaction", "strain", "stress"]
    } else {
        &["displacement", "strain", "stress"]
    };
    for &name in names {
        let entry = &top["chunked_fields"][name];
        let file = format!("{name}.manifest.json");
        if string(entry, "file")? != file {
            return Err("RESEARCH_FIELD_NAME_INVALID".into());
        }
        let bytes = checked(dir, &file, string(entry, "sha256")?)?;
        let field: FieldManifest =
            serde_json::from_slice(&bytes).map_err(|_| "RESEARCH_FIELD_INVALID")?;
        field.validate()?;
        let manifest_value: Value =
            serde_json::from_slice(&bytes).map_err(|_| "RESEARCH_FIELD_INVALID")?;
        let count = if name == "displacement" || name == "reaction" {
            nodes.len()
        } else if hex {
            cells.len().checked_mul(8).ok_or("RESEARCH_FIELD_INVALID")?
        } else {
            cells.len()
        };
        if field.mesh_sha256 != mesh_hash
            || field.ordering_sha256 != ordering_hash
            || field.case_id != case_id
            || manifest_value["quantity"] != name
            || field.record_count != count as u64
        {
            return Err("RESEARCH_FIELD_IDENTITY_MISMATCH".into());
        }
        for (i, _) in field.chunks.iter().enumerate() {
            let chunk = read_file(dir, &format!("{name}-{i:06}.bin"))?;
            field.verify_chunk(i, &chunk)?;
            blobs.push(artifact(
                store,
                "research_field_chunk",
                "application/octet-stream",
                &chunk,
            )?);
        }
        blobs.push(artifact(
            store,
            "research_field_manifest",
            "application/json",
            &bytes,
        )?);
    }
    blobs.push(artifact(
        store,
        "research_worker_manifest",
        "application/json",
        &raw,
    )?);
    Ok(
        json!({"schema_version":1,"status":"verified_research_blobs_not_published","revision_id":revision,"input_sha256":input_sha,"artifacts":blobs}),
    )
}

#[cfg(test)]
mod energy_tests {
    use super::*;
    #[test]
    fn output_mesh_must_match_frozen_input() {
        let expected = digest(b"expected mesh");
        let other = digest(b"other mesh");
        let receipt = json!({"artifacts":[{"role":"research_mesh","digest":expected}]});
        assert!(require_input_mesh(&receipt, &expected).is_ok());
        assert!(require_input_mesh(&receipt, &other).is_err());
        let duplicate = json!({"artifacts":[{"role":"research_mesh","digest":expected},{"role":"research_mesh","digest":expected}]});
        assert!(require_input_mesh(&duplicate, &expected).is_err());
    }
    #[test]
    fn optional_energy_fields_are_paired_and_consistent() {
        let legacy = json!({"strain_energy_j":5.0,"applied_work_j":2.0});
        assert!(valid_optional_energy_balance(&legacy));
        let mut v = legacy.clone();
        v["constraint_work_j"] = json!(8.0);
        assert!(!valid_optional_energy_balance(&v));
        v["energy_balance_error_j"] = json!(0.0);
        assert!(valid_optional_energy_balance(&v));
        v["energy_balance_error_j"] = json!(1.0);
        assert!(!valid_optional_energy_balance(&v));
        v["energy_balance_error_j"] = Value::Null;
        assert!(!valid_optional_energy_balance(&v));
    }
}
