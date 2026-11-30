//! Read-only field inspection for verified but unqualified research bundles.
use gendesign_contracts::{MAX_ARTIFACT, digest, field::FieldManifest};
use serde_json::{Value, json};
use std::io::{BufWriter, Write};
use std::{fs, path::Path};

pub(crate) fn read_record(
    field: &FieldManifest,
    record: u64,
    components: usize,
    mut read: impl FnMut(usize) -> Result<Vec<u8>, String>,
) -> Result<Vec<f64>, String> {
    field.validate()?;
    let (index, chunk) = field
        .chunks
        .iter()
        .enumerate()
        .find(|(_, c)| record >= c.start_record && record - c.start_record < c.record_count)
        .ok_or("RESEARCH_RECORD_OUT_OF_RANGE")?;
    let bytes = read(index)?;
    field.verify_chunk(index, &bytes)?;
    let offset = ((record - chunk.start_record) as usize)
        .checked_mul(components * 8)
        .ok_or("RESEARCH_RECORD_OUT_OF_RANGE")?;
    let end = offset
        .checked_add(components * 8)
        .ok_or("RESEARCH_RECORD_OUT_OF_RANGE")?;
    let slice = bytes
        .get(offset..end)
        .ok_or("RESEARCH_RECORD_OUT_OF_RANGE")?;
    Ok(slice
        .as_chunks::<8>()
        .0
        .iter()
        .map(|b| f64::from_le_bytes(*b))
        .collect())
}

pub(crate) fn mesh_entity(
    mesh: &Value,
    ordering: &Value,
    location: &gendesign_contracts::field::Location,
    record: u64,
) -> Result<Value, String> {
    use gendesign_contracts::field::Location;
    let nodes = mesh["nodes_m"].as_array().ok_or("RESEARCH_MESH_INVALID")?;
    let cells = mesh["cells"].as_array().ok_or("RESEARCH_MESH_INVALID")?;
    let index = usize::try_from(record).map_err(|_| "RESEARCH_RECORD_OUT_OF_RANGE")?;
    match location {
        Location::Node => {
            if ordering["node_records"] != "nodes_m array order, zero-based" {
                return Err("RESEARCH_ORDERING_UNSUPPORTED".into());
            }
            let coordinates = nodes.get(index).ok_or("RESEARCH_RECORD_OUT_OF_RANGE")?;
            Ok(json!({"kind":"mesh_node","node_index":index,"coordinates_m":coordinates}))
        }
        Location::IntegrationPoint => {
            let (cell_index, natural, weights) = match ordering["mesh_format"].as_str() {
                Some("hex8_mesh_json_v1")
                    if ordering["integration_point_records"]
                        == "cells array order; x then y then z nested loops, each coordinate [-1/sqrt(3),+1/sqrt(3)]" =>
                {
                    let g = 1.0 / 3.0_f64.sqrt();
                    let i = index % 8;
                    let p = [
                        if i & 4 == 0 { -g } else { g },
                        if i & 2 == 0 { -g } else { g },
                        if i & 1 == 0 { -g } else { g },
                    ];
                    let signs = [
                        [-1., -1., -1.],
                        [1., -1., -1.],
                        [1., 1., -1.],
                        [-1., 1., -1.],
                        [-1., -1., 1.],
                        [1., -1., 1.],
                        [1., 1., 1.],
                        [-1., 1., 1.],
                    ];
                    let weights = signs
                        .iter()
                        .map(|s| {
                            (1.0 + s[0] * p[0]) * (1.0 + s[1] * p[1]) * (1.0 + s[2] * p[2]) / 8.0
                        })
                        .collect::<Vec<_>>();
                    (index / 8, json!(p), weights)
                }
                Some("tetra_mesh_json_v1")
                    if ordering["integration_point_records"]
                        == "cells array order, one constant-strain point at tetrahedron centroid per cell" =>
                {
                    (index, json!([0.25, 0.25, 0.25, 0.25]), vec![0.25; 4])
                }
                _ => return Err("RESEARCH_ORDERING_UNSUPPORTED".into()),
            };
            let cell = cells
                .get(cell_index)
                .ok_or("RESEARCH_RECORD_OUT_OF_RANGE")?;
            let indices = cell
                .as_array()
                .filter(|v| v.len() == weights.len())
                .ok_or("RESEARCH_MESH_INVALID")?;
            let mut position = [0.0_f64; 3];
            for (node, weight) in indices.iter().zip(weights) {
                let index = node
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or("RESEARCH_MESH_INVALID")?;
                let coordinate = nodes
                    .get(index)
                    .and_then(Value::as_array)
                    .filter(|v| v.len() == 3)
                    .ok_or("RESEARCH_MESH_INVALID")?;
                for k in 0..3 {
                    position[k] += weight
                        * coordinate[k]
                            .as_f64()
                            .filter(|v| v.is_finite())
                            .ok_or("RESEARCH_MESH_INVALID")?;
                }
            }
            if !position.iter().all(|v| v.is_finite()) {
                return Err("RESEARCH_MESH_INVALID".into());
            }
            let coordinates_kind = if ordering["mesh_format"] == "hex8_mesh_json_v1" {
                "hex8_reference_xyz"
            } else {
                "tetra_barycentric"
            };
            Ok(
                json!({"kind":"mesh_integration_point","cell_index":cell_index,"cell_node_indices":cell,"reference_coordinates":natural,"reference_coordinates_kind":coordinates_kind,"coordinates_m":position}),
            )
        }
    }
}

// Read the manifest once: the identity reported to callers must refer to
// precisely the bytes whose parsed value was checked against the bundle.
fn verified_manifest(root: &Path) -> Result<(Value, String), String> {
    let raw = gendesign_analysis::worker_input::read_file_no_symlink(
        &root.join("manifest.json"),
        MAX_ARTIFACT as u64,
        "RESEARCH_EXPORT_INVALID",
    )?;
    let manifest: Value = serde_json::from_slice(&raw).map_err(|_| "RESEARCH_EXPORT_INVALID")?;
    match manifest["kind"].as_str() {
        Some("experimental_research_analysis") => {
            crate::research_bundle::verify_value(root, &manifest)?
        }
        Some("experimental_research_multicase") => {
            crate::research_multicase_bundle::verify_value(root, &manifest)?
        }
        _ => return Err("RESEARCH_EXPORT_UNSUPPORTED".into()),
    }
    Ok((manifest, digest(&raw)))
}

// Recheck the exact bytes consumed after bundle verification against the saved
// case receipt. This narrows replacement races but does not snapshot the tree.
fn worker_read(
    manifest: &Value,
    case: &str,
    worker: &Path,
    name: &str,
    role: &str,
) -> Result<Vec<u8>, String> {
    let receipt = match manifest["kind"].as_str() {
        Some("experimental_research_analysis") => &manifest["result"]["receipt"],
        Some("experimental_research_multicase") => {
            let matches: Vec<_> = manifest["result"]["receipt"]["cases"]
                .as_array()
                .ok_or("RESEARCH_CASE_INVALID")?
                .iter()
                .filter(|entry| entry["case_id"].as_str() == Some(case))
                .collect();
            if matches.len() != 1 {
                return Err("RESEARCH_CASE_NOT_UNIQUE".into());
            }
            &matches[0]["receipt"]
        }
        _ => return Err("RESEARCH_EXPORT_UNSUPPORTED".into()),
    };
    let bytes = gendesign_analysis::worker_input::read_file_no_symlink(
        &worker.join(name),
        MAX_ARTIFACT as u64,
        "RESEARCH_FILE_INVALID",
    )?;
    let hash = digest(&bytes);
    if !receipt["artifacts"]
        .as_array()
        .ok_or("RESEARCH_RECEIPT_INVALID")?
        .iter()
        .any(|artifact| {
            artifact["role"] == role
                && artifact["digest"] == hash
                && artifact["bytes"].as_u64() == Some(bytes.len() as u64)
        })
    {
        return Err("RESEARCH_CONSUMED_ARTIFACT_MISMATCH".into());
    }
    Ok(bytes)
}

fn verified_case(root: &Path, case: &str) -> Result<(Value, std::path::PathBuf, String), String> {
    let (manifest, manifest_hash) = verified_manifest(root)?;
    let worker = match manifest["kind"].as_str() {
        Some("experimental_research_analysis") => root.join("worker"),
        Some("experimental_research_multicase") => {
            let cases = manifest["result"]["receipt"]["cases"]
                .as_array()
                .ok_or("RESEARCH_CASE_INVALID")?;
            let matched: Vec<_> = cases
                .iter()
                .enumerate()
                .filter(|(_, c)| c["case_id"].as_str() == Some(case))
                .collect();
            if matched.len() != 1 {
                return Err("RESEARCH_CASE_NOT_UNIQUE".into());
            }
            root.join("worker")
                .join(format!("case-{:03}", matched[0].0))
        }
        _ => return Err("RESEARCH_EXPORT_UNSUPPORTED".into()),
    };
    let displacement: FieldManifest = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        "displacement.manifest.json",
        "research_field_manifest",
    )?)
    .map_err(|e| e.to_string())?;
    displacement.validate()?;
    if displacement.case_id != case {
        return Err("RESEARCH_CASE_MISMATCH".into());
    }
    Ok((manifest, worker, manifest_hash))
}

/// Export the undeformed mesh and exact nodal displacement samples as VTK XML.
/// This visualization derivative does not qualify or replace the original bundle.
pub fn export_displacement_vtu(
    root: &Path,
    case: &str,
    destination: &Path,
) -> Result<Value, String> {
    use gendesign_contracts::field::{Location, Quantity};
    let (manifest, worker, manifest_hash) = verified_case(root, case)?;
    let field: FieldManifest = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        "displacement.manifest.json",
        "research_field_manifest",
    )?)
    .map_err(|e| e.to_string())?;
    field.validate()?;
    if field.case_id != case
        || !matches!(field.quantity, Quantity::Displacement)
        || !matches!(field.location, Location::Node)
    {
        return Err("RESEARCH_FIELD_MISMATCH".into());
    }
    let mesh: Value = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        "mesh.json",
        "research_mesh",
    )?)
    .map_err(|e| e.to_string())?;
    let ordering: Value = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        "ordering.json",
        "research_ordering",
    )?)
    .map_err(|e| e.to_string())?;
    if ordering["node_records"] != "nodes_m array order, zero-based" {
        return Err("RESEARCH_ORDERING_UNSUPPORTED".into());
    }
    let (width, vtk_type) = match ordering["mesh_format"].as_str() {
        Some("hex8_mesh_json_v1") => (8, 12),
        Some("tetra_mesh_json_v1") => (4, 10),
        _ => return Err("RESEARCH_ORDERING_UNSUPPORTED".into()),
    };
    let nodes = mesh["nodes_m"].as_array().ok_or("RESEARCH_MESH_INVALID")?;
    let cells = mesh["cells"].as_array().ok_or("RESEARCH_MESH_INVALID")?;
    if nodes.len() as u64 != field.record_count
        || nodes.is_empty()
        || nodes.len() > 135_000
        || cells.is_empty()
        || cells.len() > 120_000
    {
        return Err("RESEARCH_MESH_INVALID".into());
    }
    // Write privately in the destination directory, then atomically create the
    // destination link. Existing destinations are never replaced.
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temporary = parent.join(format!(".gendesign-vtu-{}.tmp", gendesign_contracts::id()));
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|e| e.to_string())?;
    let write_result = (|| -> Result<(), String> {
        let mut out = BufWriter::new(file);
        writeln!(out,"<?xml version=\"1.0\"?><VTKFile type=\"UnstructuredGrid\" version=\"0.1\" byte_order=\"LittleEndian\"><UnstructuredGrid>").map_err(|e|e.to_string())?;
        writeln!(out,"<!-- Research only; coordinates and displacement in metres; not a CAD, strength, or safety qualification. Bundle SHA-256: {manifest_hash} -->").map_err(|e|e.to_string())?;
        writeln!(out,"<Piece NumberOfPoints=\"{}\" NumberOfCells=\"{}\"><Points><DataArray type=\"Float64\" NumberOfComponents=\"3\" format=\"ascii\">",nodes.len(),cells.len()).map_err(|e|e.to_string())?;
        for node in nodes {
            let coords = node
                .as_array()
                .filter(|a| a.len() == 3)
                .ok_or("RESEARCH_MESH_INVALID")?;
            for x in coords {
                let n = x
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .ok_or("RESEARCH_MESH_INVALID")?;
                write!(out, "{n:.17e} ").map_err(|e| e.to_string())?;
            }
            writeln!(out).map_err(|e| e.to_string())?;
        }
        writeln!(out,"</DataArray></Points><Cells><DataArray type=\"Int64\" Name=\"connectivity\" format=\"ascii\">").map_err(|e|e.to_string())?;
        for cell in cells {
            let indices = cell
                .as_array()
                .filter(|a| a.len() == width)
                .ok_or("RESEARCH_MESH_INVALID")?;
            for x in indices {
                let n = x
                    .as_u64()
                    .filter(|n| *n < nodes.len() as u64)
                    .ok_or("RESEARCH_MESH_INVALID")?;
                write!(out, "{n} ").map_err(|e| e.to_string())?;
            }
            writeln!(out).map_err(|e| e.to_string())?;
        }
        writeln!(
            out,
            "</DataArray><DataArray type=\"Int64\" Name=\"offsets\" format=\"ascii\">"
        )
        .map_err(|e| e.to_string())?;
        for i in 1..=cells.len() {
            writeln!(out, "{}", i * width).map_err(|e| e.to_string())?;
        }
        writeln!(
            out,
            "</DataArray><DataArray type=\"UInt8\" Name=\"types\" format=\"ascii\">"
        )
        .map_err(|e| e.to_string())?;
        for _ in cells {
            writeln!(out, "{vtk_type}").map_err(|e| e.to_string())?;
        }
        writeln!(out,"</DataArray></Cells><PointData Vectors=\"displacement_m\"><DataArray type=\"Float64\" Name=\"displacement_m\" NumberOfComponents=\"3\" format=\"ascii\">").map_err(|e|e.to_string())?;
        for (i, _) in field.chunks.iter().enumerate() {
            let bytes = worker_read(
                &manifest,
                case,
                &worker,
                &format!("displacement-{i:06}.bin"),
                "research_field_chunk",
            )?;
            field.verify_chunk(i, &bytes)?;
            for value in bytes.as_chunks::<8>().0 {
                write!(out, "{:.17e} ", f64::from_le_bytes(*value)).map_err(|e| e.to_string())?;
            }
            writeln!(out).map_err(|e| e.to_string())?;
        }
        writeln!(
            out,
            "</DataArray></PointData></Piece></UnstructuredGrid></VTKFile>"
        )
        .map_err(|e| e.to_string())?;
        out.flush().map_err(|e| e.to_string())?;
        fs::hard_link(&temporary, destination).map_err(|e| e.to_string())?;
        Ok(())
    })();
    let _ = fs::remove_file(&temporary);
    write_result?;
    let output = fs::read(destination).map_err(|e| e.to_string())?;
    Ok(
        json!({"status":"exported_research_only","analysis_admitted":false,"bundle_manifest_sha256":manifest_hash,"revision_id":manifest["revision"]["revision_id"],"case_id":case,"mesh_sha256":field.mesh_sha256,"ordering_sha256":field.ordering_sha256,"output_sha256":digest(&output),"output_bytes":output.len(),"points":nodes.len(),"cells":cells.len(),"limitations":["visualization derivative; original bundle is authoritative","coordinates and displacements are metres","no stress, deformed geometry, CAD selection or physical qualification","integrity is not authentication; concurrent modification unsupported"]}),
    )
}

/// Export sampled integration-point values as a VTK vertex cloud.
pub fn export_integration_vtu(
    root: &Path,
    case: &str,
    quantity: &str,
    destination: &Path,
) -> Result<Value, String> {
    use gendesign_contracts::field::{Location, Quantity};
    if !matches!(quantity, "stress" | "strain") {
        return Err("RESEARCH_FIELD_UNSUPPORTED".into());
    }
    let (manifest, worker, manifest_hash) = verified_case(root, case)?;
    let field: FieldManifest = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        &format!("{quantity}.manifest.json"),
        "research_field_manifest",
    )?)
    .map_err(|e| e.to_string())?;
    field.validate()?;
    if field.case_id != case
        || !matches!(field.location, Location::IntegrationPoint)
        || !matches!(
            (quantity, &field.quantity),
            ("stress", Quantity::Stress) | ("strain", Quantity::Strain)
        )
        || field.record_count > 960_000
    {
        return Err("RESEARCH_FIELD_MISMATCH".into());
    }
    let mesh: Value = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        "mesh.json",
        "research_mesh",
    )?)
    .map_err(|e| e.to_string())?;
    let ordering: Value = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        "ordering.json",
        "research_ordering",
    )?)
    .map_err(|e| e.to_string())?;
    let count = field.record_count;
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temporary = parent.join(format!(".gendesign-vtu-{}.tmp", gendesign_contracts::id()));
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|e| e.to_string())?;
    let write_result = (|| -> Result<(), String> {
        let mut out = BufWriter::new(file);
        writeln!(out,"<?xml version=\"1.0\"?><VTKFile type=\"UnstructuredGrid\" version=\"0.1\" byte_order=\"LittleEndian\"><UnstructuredGrid>").map_err(|e|e.to_string())?;
        writeln!(out,"<!-- Research only; integration-point samples, not continuous fields; source bundle SHA-256: {manifest_hash} -->").map_err(|e|e.to_string())?;
        writeln!(out,"<Piece NumberOfPoints=\"{count}\" NumberOfCells=\"{count}\"><Points><DataArray type=\"Float64\" NumberOfComponents=\"3\" format=\"ascii\">").map_err(|e|e.to_string())?;
        for i in 0..count {
            let entity = mesh_entity(&mesh, &ordering, &field.location, i)?;
            let coords = entity["coordinates_m"]
                .as_array()
                .ok_or("RESEARCH_MESH_INVALID")?;
            for value in coords {
                let n = value
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .ok_or("RESEARCH_MESH_INVALID")?;
                write!(out, "{n:.17e} ").map_err(|e| e.to_string())?;
            }
            writeln!(out).map_err(|e| e.to_string())?;
        }
        writeln!(out,"</DataArray></Points><Cells><DataArray type=\"Int64\" Name=\"connectivity\" format=\"ascii\">").map_err(|e|e.to_string())?;
        for i in 0..count {
            writeln!(out, "{i}").map_err(|e| e.to_string())?;
        }
        writeln!(
            out,
            "</DataArray><DataArray type=\"Int64\" Name=\"offsets\" format=\"ascii\">"
        )
        .map_err(|e| e.to_string())?;
        for i in 1..=count {
            writeln!(out, "{i}").map_err(|e| e.to_string())?;
        }
        writeln!(
            out,
            "</DataArray><DataArray type=\"UInt8\" Name=\"types\" format=\"ascii\">"
        )
        .map_err(|e| e.to_string())?;
        for _ in 0..count {
            writeln!(out, "1").map_err(|e| e.to_string())?;
        }
        writeln!(out,"</DataArray></Cells><PointData><DataArray type=\"Float64\" Name=\"{quantity}\" NumberOfComponents=\"6\" format=\"ascii\">").map_err(|e|e.to_string())?;
        for (i, _) in field.chunks.iter().enumerate() {
            let bytes = worker_read(
                &manifest,
                case,
                &worker,
                &format!("{quantity}-{i:06}.bin"),
                "research_field_chunk",
            )?;
            field.verify_chunk(i, &bytes)?;
            for value in bytes.as_chunks::<8>().0 {
                write!(out, "{:.17e} ", f64::from_le_bytes(*value)).map_err(|e| e.to_string())?;
            }
            writeln!(out).map_err(|e| e.to_string())?;
        }
        writeln!(
            out,
            "</DataArray></PointData></Piece></UnstructuredGrid></VTKFile>"
        )
        .map_err(|e| e.to_string())?;
        out.flush().map_err(|e| e.to_string())?;
        fs::hard_link(&temporary, destination).map_err(|e| e.to_string())?;
        Ok(())
    })();
    let _ = fs::remove_file(&temporary);
    write_result?;
    let output = fs::read(destination).map_err(|e| e.to_string())?;
    Ok(
        json!({"status":"exported_research_only","analysis_admitted":false,"bundle_manifest_sha256":manifest_hash,"revision_id":manifest["revision"]["revision_id"],"case_id":case,"mesh_sha256":field.mesh_sha256,"ordering_sha256":field.ordering_sha256,"quantity":quantity,"points":count,"output_sha256":digest(&output),"output_bytes":output.len(),"component_convention":if quantity=="stress" {"xx, yy, zz, xy, yz, zx; tensor shear, Pa"} else {"xx, yy, zz, xy, yz, zx; engineering shear, dimensionless"},"limitations":["integration-point vertex cloud, not nodes, extrapolated fields or continuum bounds","no CAD, material, strength or failure qualification","integrity is not authentication; concurrent modification unsupported"]}),
    )
}

pub fn summary(root: &Path, case: &str) -> Result<Value, String> {
    let (manifest, worker, manifest_hash) = verified_case(root, case)?;
    let top: Value = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        "manifest.json",
        "research_worker_manifest",
    )?)
    .map_err(|e| e.to_string())?;
    let expected = top["summary_sha256"]
        .as_str()
        .ok_or("RESEARCH_SUMMARY_UNAVAILABLE")?;
    let raw = worker_read(&manifest, case, &worker, "summary.json", "research_summary")?;
    if digest(&raw) != expected {
        return Err("RESEARCH_SUMMARY_CORRUPT".into());
    }
    let summary: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    // Report only the policy in the verified frozen input; no host selection or
    // mutable preparation file can stand in for the policy used by this job.
    let (mesh_policy_status, mesh_screen_policy, cuboid_guard_status, cuboid_guard) = if manifest["kind"]
        == "experimental_research_multicase"
    {
        let input_hash = manifest["base_input_sha256"]
            .as_str()
            .ok_or("RESEARCH_EXPORT_INVALID")?;
        let store = crate::Store::open(&root.join("blobs"))?;
        let input: Value = serde_json::from_slice(&store.read(input_hash)?)
            .map_err(|_| "RESEARCH_INPUT_INVALID")?;
        let (policy_status, policy_value) = match input.get("mesh_screen_policy") {
            None => ("not_required", Value::Null),
            Some(value) => {
                let policy: gendesign_contracts::research_mesh_policy::ResearchMeshScreenPolicy =
                    serde_json::from_value(value.clone())
                        .map_err(|_| "RESEARCH_MESH_POLICY_INVALID")?;
                policy.validate()?;
                ("required", value.clone())
            }
        };
        let (guard_status, guard_value) = match input.get("captured_cuboid_guard") {
            None => ("not_declared", Value::Null),
            Some(value) => {
                let object_id = value["object_id"]
                    .as_u64()
                    .ok_or("RESEARCH_CUBOID_GUARD_INVALID")?;
                let complete = value
                    .get("require_complete_boundary_replay")
                    .map_or(Some(false), Value::as_bool)
                    .ok_or("RESEARCH_CUBOID_GUARD_INVALID")?;
                (
                    "declared",
                    json!({"object_id":object_id, "surface_sha256":input["source_surface_sha256"], "require_complete_boundary_replay":complete}),
                )
            }
        };
        (policy_status, policy_value, guard_status, guard_value)
    } else {
        (
            "legacy_not_available",
            Value::Null,
            "legacy_not_available",
            Value::Null,
        )
    };
    let worker_observation = manifest["result"].get("worker_path_observation").cloned();
    let worker_observation_status = match worker_observation
        .as_ref()
        .and_then(|v| v["status"].as_str())
    {
        Some("observed_prelaunch_path") => "observed_prelaunch_path",
        Some("sealed_elf_snapshot") => "sealed_elf_snapshot",
        Some("unavailable") => "unavailable",
        None => "not_recorded",
        _ => return Err("WORKER_OBSERVATION_INVALID".into()),
    };
    Ok(
        json!({"worker_observation_status":worker_observation_status,"worker_path_observation":worker_observation,"mesh_policy_status":mesh_policy_status,"mesh_screen_policy":mesh_screen_policy,"cuboid_guard_status":cuboid_guard_status,"cuboid_guard":cuboid_guard,"bundle_manifest_sha256":manifest_hash,"revision_id":manifest["revision"]["revision_id"],"project_id":manifest["revision"]["study"]["project_id"],"study_id":manifest["revision"]["study"]["study_id"],"job_id":manifest["result"]["job_id"],"case_id":case,"summary_sha256":expected,"summary":summary,"units":{"force_imbalance_n":"N","moment_imbalance_nm":"N m","strain_energy_j":"J","applied_work_j":"J","constraint_work_j":"J","energy_balance_error_j":"J"},"work_semantics":"final force dot displacement; not time-integrated work","analysis_admitted":false,"qualification":"research_only_unqualified","limitations":["bundle integrity is not authentication","concurrent bundle modifications unsupported","not CAD or material qualification"]}),
    )
}

/// Reconstruct the cuboid classification from verified bundle inputs.
pub fn cuboid_partition(root: &Path, object_id: u64) -> Result<Value, String> {
    let (manifest, manifest_hash) = verified_manifest(root)?;
    let store = crate::Store::open(&root.join("blobs"))?;
    let input_hash = manifest["base_input_sha256"]
        .as_str()
        .ok_or("RESEARCH_EXPORT_INVALID")?;
    let input: Value =
        serde_json::from_slice(&store.read(input_hash)?).map_err(|_| "RESEARCH_INPUT_INVALID")?;
    let mesh_value = if manifest["kind"] == "experimental_research_multicase" {
        &input["study"]["mesh"]
    } else {
        &input["case"]["mesh"]
    };
    let mesh: gendesign_analysis::fem::HexMesh =
        serde_json::from_value(mesh_value.clone()).map_err(|_| "RESEARCH_CUBOID_HEX_REQUIRED")?;
    let face_hash = manifest["revision"]["face_map"]["digest"]
        .as_str()
        .ok_or("RESEARCH_EXPORT_INVALID")?;
    let face_map: Value =
        serde_json::from_slice(&store.read(face_hash)?).map_err(|_| "RESEARCH_FACE_MAP_INVALID")?;
    if !face_map["bindings"].as_array().is_some_and(|entries| {
        entries
            .iter()
            .any(|entry| entry["object_id"].as_u64() == Some(object_id) && entry["exact"] == true)
    }) {
        return Err("RESEARCH_OBJECT_NOT_EXACTLY_BOUND".into());
    }
    let surface_hash = manifest["revision"]["surface"]["digest"]
        .as_str()
        .ok_or("RESEARCH_EXPORT_INVALID")?;
    let surface = store.read(surface_hash)?;
    let classification =
        match gendesign_analysis::rectilinear::match_cuboid_surface(&mesh, &surface, object_id) {
            Ok(result) => json!({"status":"matched_parsed_tessellation_only","report":result}),
            Err(reason) => json!({"status":"not_established","reason":reason}),
        };
    Ok(
        json!({"bundle_manifest_sha256":manifest_hash,"revision_id":manifest["revision"]["revision_id"],"project_id":manifest["revision"]["study"]["project_id"],"study_id":manifest["revision"]["study"]["study_id"],"job_id":manifest["result"]["job_id"],"input_sha256":input_hash,"mesh_sha256":digest(&gendesign_contracts::canonical(&mesh)?),"surface_sha256":surface_hash,"face_map_sha256":face_hash,"object_id":object_id,"classification":classification,"analysis_admitted":false,"qualification":"research_only_unqualified","limitations":["classification checks parsed tessellation and mesh, not exact native CAD","bundle integrity is not authentication; concurrent modification unsupported","no boundary-transfer, material, solver or physical qualification"]}),
    )
}

/// Screen the verified summary against explicit absolute vector-norm limits.
/// Passing is not analysis admission or a qualification decision.
pub fn equilibrium_screen(
    root: &Path,
    case: &str,
    force_limit_n: f64,
    moment_limit_nm: f64,
) -> Result<Value, String> {
    if !force_limit_n.is_finite()
        || force_limit_n <= 0.0
        || !moment_limit_nm.is_finite()
        || moment_limit_nm <= 0.0
    {
        return Err("EQUILIBRIUM_LIMIT_INVALID".into());
    }
    let report = summary(root, case)?;
    let norm = |key: &str| -> Result<f64, String> {
        let v = report["summary"][key]
            .as_array()
            .ok_or("EQUILIBRIUM_SUMMARY_INVALID")?;
        if v.len() != 3 {
            return Err("EQUILIBRIUM_SUMMARY_INVALID".into());
        }
        let mut n = 0.0_f64;
        for value in v {
            let x = value
                .as_f64()
                .filter(|x| x.is_finite())
                .ok_or("EQUILIBRIUM_SUMMARY_INVALID")?;
            n = n.hypot(x);
        }
        if !n.is_finite() {
            return Err("EQUILIBRIUM_SUMMARY_INVALID".into());
        }
        Ok(n)
    };
    let force = norm("force_imbalance_n")?;
    let moment = norm("moment_imbalance_nm")?;
    Ok(
        json!({"bundle_manifest_sha256":report["bundle_manifest_sha256"],"summary_sha256":report["summary_sha256"],"revision_id":report["revision_id"],"project_id":report["project_id"],"job_id":report["job_id"],"case_id":case,"force_imbalance_norm_n":force,"moment_imbalance_norm_nm":moment,"force_limit_n":force_limit_n,"moment_limit_nm":moment_limit_nm,"force_within_limit":force <= force_limit_n,"moment_within_limit":moment <= moment_limit_nm,"screen_passed":force <= force_limit_n && moment <= moment_limit_nm,"analysis_admitted":false,"qualification":"research_only_unqualified","limitations":["caller-supplied absolute limits do not establish qualification","moment is about the part-frame origin","bundle integrity is not authentication; concurrent changes unsupported","no CAD, material, load-transfer or solver qualification"]}),
    )
}

fn displacement_maximum(
    field: &FieldManifest,
    mut read: impl FnMut(usize) -> Result<Vec<u8>, String>,
) -> Result<(u64, [f64; 3], f64), String> {
    use gendesign_contracts::field::{Location, Quantity};
    field.validate()?;
    if !matches!(field.quantity, Quantity::Displacement)
        || !matches!(field.location, Location::Node)
    {
        return Err("RESEARCH_FIELD_MISMATCH".into());
    }
    let mut best: Option<(u64, [f64; 3], f64)> = None;
    for (index, chunk) in field.chunks.iter().enumerate() {
        let bytes = read(index)?;
        field.verify_chunk(index, &bytes)?;
        for (offset, record) in bytes.as_chunks::<24>().0.iter().enumerate() {
            let mut v = [0.0; 3];
            for (out, data) in v.iter_mut().zip(record.as_chunks::<8>().0) {
                *out = f64::from_le_bytes(*data);
            }
            let magnitude = v[0].hypot(v[1]).hypot(v[2]);
            if !magnitude.is_finite() {
                return Err("RESEARCH_DISPLACEMENT_MAGNITUDE_OVERFLOW".into());
            }
            if best
                .as_ref()
                .is_none_or(|(_, _, current)| magnitude > *current)
            {
                let record_index = chunk
                    .start_record
                    .checked_add(offset as u64)
                    .ok_or("RESEARCH_RECORD_OUT_OF_RANGE")?;
                best = Some((record_index, v, magnitude));
            }
        }
    }
    best.ok_or_else(|| "RESEARCH_FIELD_MISMATCH".into())
}

/// Largest nodal displacement on the exported mesh, not a CAD or safety assessment.
pub fn displacement_extrema(root: &Path, case: &str) -> Result<Value, String> {
    let (manifest, worker, manifest_hash) = verified_case(root, case)?;
    let field: FieldManifest = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        "displacement.manifest.json",
        "research_field_manifest",
    )?)
    .map_err(|e| e.to_string())?;
    if field.case_id != case {
        return Err("RESEARCH_CASE_MISMATCH".into());
    }
    let (record, vector, magnitude) = displacement_maximum(&field, |index| {
        worker_read(
            &manifest,
            case,
            &worker,
            &format!("displacement-{index:06}.bin"),
            "research_field_chunk",
        )
    })?;
    let ordering: Value = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        "ordering.json",
        "research_ordering",
    )?)
    .map_err(|e| e.to_string())?;
    let mesh: Value = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        "mesh.json",
        "research_mesh",
    )?)
    .map_err(|e| e.to_string())?;
    let entity = mesh_entity(&mesh, &ordering, &field.location, record)?;
    Ok(
        json!({"bundle_manifest_sha256":manifest_hash,"revision_id":manifest["revision"]["revision_id"],"project_id":manifest["revision"]["study"]["project_id"],"study_id":manifest["revision"]["study"]["study_id"],"job_id":manifest["result"]["job_id"],"case_id":case,"mesh_sha256":field.mesh_sha256,"ordering_sha256":field.ordering_sha256,"record_count":field.record_count,"record_index":record,"mesh_entity":entity,"displacement_m":vector,"magnitude_m":magnitude,"tie_rule":"first record in mesh order","analysis_admitted":false,"qualification":"research_only_unqualified","limitations":["nodal maximum on exported mesh; not a continuous-field maximum","mesh entity is not a CAD selection","bundle integrity is not authentication","concurrent bundle modifications unsupported","not CAD or material qualification"]}),
    )
}

/// Eigenvalues of the symmetric Cauchy stress tensor, sorted descending.
/// This does not provide material strength, failure, or yield assessment.
pub fn principal_stresses(stress: [f64; 6]) -> Result<[f64; 3], String> {
    if stress.iter().any(|v| !v.is_finite()) {
        return Err("STRESS_NONFINITE".into());
    }
    let scale = stress.iter().map(|v| v.abs()).fold(0.0_f64, f64::max);
    if scale == 0. {
        return Ok([0.; 3]);
    }
    let s = stress.map(|x| x / scale);
    let mean = (s[0] + s[1] + s[2]) / 3.;
    let d = [s[0] - mean, s[1] - mean, s[2] - mean];
    let p = ((d.iter().map(|x| x * x).sum::<f64>()
        + 2. * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5]))
        / 6.)
        .sqrt();
    if p == 0. {
        return Ok([mean * scale; 3]);
    }
    let [a, b, c] = d.map(|x| x / p);
    let (xy, yz, zx) = (s[3] / p, s[4] / p, s[5] / p);
    let determinant = a * b * c + 2. * xy * yz * zx - a * yz * yz - b * zx * zx - c * xy * xy;
    let angle = (determinant / 2.).clamp(-1., 1.).acos() / 3.;
    let largest = mean + 2. * p * angle.cos();
    let smallest = mean + 2. * p * (angle + 2. * std::f64::consts::PI / 3.).cos();
    let middle = 3. * mean - largest - smallest;
    let result = [largest * scale, middle * scale, smallest * scale];
    if result.iter().any(|x| !x.is_finite()) {
        return Err("STRESS_INVARIANT_OVERFLOW".into());
    }
    Ok(result)
}

type StressExtremum = (u64, [f64; 6], [f64; 3]);

fn principal_extrema(
    field: &FieldManifest,
    mut read: impl FnMut(usize) -> Result<Vec<u8>, String>,
) -> Result<(StressExtremum, StressExtremum), String> {
    use gendesign_contracts::field::{Location, Quantity};
    field.validate()?;
    if !matches!(field.quantity, Quantity::Stress)
        || !matches!(field.location, Location::IntegrationPoint)
    {
        return Err("RESEARCH_FIELD_MISMATCH".into());
    }
    let (mut maximum, mut minimum): (Option<StressExtremum>, Option<StressExtremum>) = (None, None);
    for (index, chunk) in field.chunks.iter().enumerate() {
        let bytes = read(index)?;
        field.verify_chunk(index, &bytes)?;
        for (offset, record) in bytes.as_chunks::<48>().0.iter().enumerate() {
            let mut tensor = [0.0; 6];
            for (value, raw) in tensor.iter_mut().zip(record.as_chunks::<8>().0) {
                *value = f64::from_le_bytes(*raw);
            }
            let principal = principal_stresses(tensor)?;
            let position = chunk
                .start_record
                .checked_add(offset as u64)
                .ok_or("RESEARCH_RECORD_OUT_OF_RANGE")?;
            if maximum.as_ref().is_none_or(|v| principal[0] > v.2[0]) {
                maximum = Some((position, tensor, principal));
            }
            if minimum.as_ref().is_none_or(|v| principal[2] < v.2[2]) {
                minimum = Some((position, tensor, principal));
            }
        }
    }
    Ok((
        maximum.ok_or("RESEARCH_FIELD_MISMATCH")?,
        minimum.ok_or("RESEARCH_FIELD_MISMATCH")?,
    ))
}

/// Algebraic extrema among stored integration points, not a failure criterion.
pub fn stress_extrema(root: &Path, case: &str) -> Result<Value, String> {
    let (manifest, worker, manifest_hash) = verified_case(root, case)?;
    let field: FieldManifest = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        "stress.manifest.json",
        "research_field_manifest",
    )?)
    .map_err(|e| e.to_string())?;
    if field.case_id != case {
        return Err("RESEARCH_CASE_MISMATCH".into());
    }
    let (maximum, minimum) = principal_extrema(&field, |index| {
        worker_read(
            &manifest,
            case,
            &worker,
            &format!("stress-{index:06}.bin"),
            "research_field_chunk",
        )
    })?;
    let ordering: Value = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        "ordering.json",
        "research_ordering",
    )?)
    .map_err(|e| e.to_string())?;
    let mesh: Value = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        "mesh.json",
        "research_mesh",
    )?)
    .map_err(|e| e.to_string())?;
    let item = |value: StressExtremum| -> Result<Value, String> {
        Ok(
            json!({"record_index":value.0,"mesh_entity":mesh_entity(&mesh,&ordering,&field.location,value.0)?,"stress_pa":value.1,"principal_stress_pa":value.2}),
        )
    };
    Ok(
        json!({"bundle_manifest_sha256":manifest_hash,"revision_id":manifest["revision"]["revision_id"],"project_id":manifest["revision"]["study"]["project_id"],"study_id":manifest["revision"]["study"]["study_id"],"job_id":manifest["result"]["job_id"],"case_id":case,"mesh_sha256":field.mesh_sha256,"ordering_sha256":field.ordering_sha256,"record_count":field.record_count,"maximum_principal":item(maximum)?,"minimum_principal":item(minimum)?,"tie_rule":"first record in mesh order","analysis_admitted":false,"qualification":"research_only_unqualified","limitations":["extrema at stored integration points only, not continuous-field bounds","not a strength, yield or failure criterion","mesh locations are not CAD selections","bundle integrity is not authentication","concurrent bundle modifications unsupported","not CAD or material qualification"]}),
    )
}

pub fn inspect(root: &Path, case: &str, quantity: &str, record: u64) -> Result<Value, String> {
    let (manifest, worker, manifest_hash) = verified_case(root, case)?;
    let (components, units, convention) = match quantity {
        "displacement" => (3, "m", "part-frame x, y, z"),
        "reaction" => (3, "N", "part-frame x, y, z"),
        "stress" => (6, "Pa", "part-frame xx, yy, zz, xy, yz, zx; tensor shear"),
        "strain" => (
            6,
            "1",
            "part-frame xx, yy, zz, xy, yz, zx; engineering shear",
        ),
        _ => return Err("RESEARCH_FIELD_UNSUPPORTED".into()),
    };
    let field: FieldManifest = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        &format!("{quantity}.manifest.json"),
        "research_field_manifest",
    )?)
    .map_err(|e| e.to_string())?;
    field.validate()?;
    if field.case_id != case {
        return Err("RESEARCH_CASE_MISMATCH".into());
    }
    if serde_json::to_value(&field.quantity).map_err(|e| e.to_string())? != quantity {
        return Err("RESEARCH_FIELD_MISMATCH".into());
    }
    let values = read_record(&field, record, components, |index| {
        worker_read(
            &manifest,
            case,
            &worker,
            &format!("{quantity}-{index:06}.bin"),
            "research_field_chunk",
        )
    })?;
    let ordering: Value = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        "ordering.json",
        "research_ordering",
    )?)
    .map_err(|e| e.to_string())?;
    let mesh: Value = serde_json::from_slice(&worker_read(
        &manifest,
        case,
        &worker,
        "mesh.json",
        "research_mesh",
    )?)
    .map_err(|e| e.to_string())?;
    let entity = mesh_entity(&mesh, &ordering, &field.location, record)?;
    let mut result = json!({"bundle_manifest_sha256":manifest_hash,"revision_id":manifest["revision"]["revision_id"],"project_id":manifest["revision"]["study"]["project_id"],"study_id":manifest["revision"]["study"]["study_id"],"job_id":manifest["result"]["job_id"],"case_id":case,"quantity":quantity,"location":field.location,"record_index":record,"mesh_entity":entity,"values":values,"units":units,"component_convention":convention,"ordering":ordering,"mesh_sha256":field.mesh_sha256,"ordering_sha256":field.ordering_sha256,"analysis_admitted":false,"qualification":"research_only_unqualified","limitations":["bundle integrity is not authentication","concurrent bundle modifications unsupported","mesh entities are not CAD selections","no CAD or material qualification"]});
    if quantity == "stress" {
        let tensor: [f64; 6] = values.try_into().map_err(|_| "RESEARCH_FIELD_INVALID")?;
        match principal_stresses(tensor) {
            Ok(principal) => {
                result["principal_stress_pa"] = json!(principal);
                result["principal_stress_status"] = json!("computed");
            }
            Err(_) => {
                result["principal_stress_pa"] = Value::Null;
                result["principal_stress_status"] = json!("unavailable_numeric_overflow");
            }
        }
        result["principal_stress_note"] = json!(
            "tensor eigenvalues at this integration point, descending; not a strength or failure criterion"
        );
    }
    Ok(result)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use gendesign_contracts::field::{FieldChunk, Location, Quantity};
    #[test]
    fn consumed_worker_bytes_must_match_saved_case_receipt() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mesh.json");
        fs::write(&path, b"original").unwrap();
        let receipt = json!({"kind":"experimental_research_multicase","result":{"receipt":{"cases":[{"case_id":"case","receipt":{"artifacts":[{"role":"research_mesh","digest":digest(b"original"),"bytes":8}]}}]}}});
        assert_eq!(
            worker_read(&receipt, "case", dir.path(), "mesh.json", "research_mesh").unwrap(),
            b"original"
        );
        assert!(
            worker_read(
                &receipt,
                "case",
                dir.path(),
                "mesh.json",
                "research_ordering"
            )
            .is_err()
        );
        assert!(worker_read(&receipt, "wrong", dir.path(), "mesh.json", "research_mesh").is_err());
        fs::write(&path, b"replaced").unwrap();
        assert_eq!(
            worker_read(&receipt, "case", dir.path(), "mesh.json", "research_mesh").unwrap_err(),
            "RESEARCH_CONSUMED_ARTIFACT_MISMATCH"
        );
    }
    #[test]
    fn bundle_entrypoints_refuse_unbounded_and_symlinked_manifests() {
        let dir = tempfile::tempdir().unwrap();
        let manifest = dir.path().join("manifest.json");
        let file = fs::File::create(&manifest).unwrap();
        file.set_len(MAX_ARTIFACT as u64 + 1).unwrap();
        assert!(verified_manifest(dir.path()).is_err());
        assert!(crate::research_bundle::verify_bundle(dir.path()).is_err());
        assert!(crate::research_multicase_bundle::verify_bundle(dir.path()).is_err());
        drop(file);
        fs::remove_file(&manifest).unwrap();
        #[cfg(unix)]
        {
            let target = dir.path().join("target.json");
            fs::write(&target, b"{}").unwrap();
            std::os::unix::fs::symlink(target, &manifest).unwrap();
            assert!(verified_manifest(dir.path()).is_err());
            assert!(crate::research_bundle::verify_bundle(dir.path()).is_err());
            assert!(crate::research_multicase_bundle::verify_bundle(dir.path()).is_err());
        }
    }
    #[test]
    fn principal_stress_matches_known_tensors_and_refuses_overflow() {
        for (tensor, expected) in [
            ([5., 2., -3., 0., 0., 0.], [5., 2., -3.]),
            ([0., 0., 0., 7., 0., 0.], [7., 0., -7.]),
            ([3., 3., 3., 0., 0., 0.], [3., 3., 3.]),
            ([0.; 6], [0.; 3]),
        ] {
            for (a, b) in principal_stresses(tensor).unwrap().iter().zip(expected) {
                assert!((a - b).abs() < 1e-12);
            }
        }
        assert!(principal_stresses([f64::NAN, 0., 0., 0., 0., 0.]).is_err());
        assert!(principal_stresses([f64::MAX, f64::MAX, 0., f64::MAX, 0., 0.]).is_err());
    }
    #[test]
    fn stress_extrema_across_chunks_and_refuses_corruption() {
        let bytes = |v: &[f64]| v.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>();
        let chunks = [
            bytes(&[5., 2., -3., 0., 0., 0., 0., 0., 0., 7., 0., 0.]),
            bytes(&[5., 2., -3., 0., 0., 0.]),
        ];
        let field = FieldManifest {
            schema_version: 1,
            mesh_sha256: digest(b"mesh"),
            ordering_sha256: digest(b"order"),
            case_id: "case".into(),
            quantity: Quantity::Stress,
            location: Location::IntegrationPoint,
            record_count: 3,
            chunks: vec![
                FieldChunk {
                    start_record: 0,
                    record_count: 2,
                    sha256: digest(&chunks[0]),
                    bytes: chunks[0].len() as u64,
                },
                FieldChunk {
                    start_record: 2,
                    record_count: 1,
                    sha256: digest(&chunks[1]),
                    bytes: chunks[1].len() as u64,
                },
            ],
        };
        let (max, min) = principal_extrema(&field, |i| Ok(chunks[i].clone())).unwrap();
        assert_eq!(max.0, 1);
        assert_eq!(min.0, 1);
        assert!((max.2[0] - 7.).abs() < 1e-12 && (min.2[2] + 7.).abs() < 1e-12);
        assert!(principal_extrema(&field, |_| Ok(vec![0; 48])).is_err());
        let tie = [
            bytes(&[5., 2., -3., 0., 0., 0., 5., 2., -3., 0., 0., 0.]),
            chunks[1].clone(),
        ];
        let mut tied = field.clone();
        tied.chunks[0].sha256 = digest(&tie[0]);
        let (max, min) = principal_extrema(&tied, |i| Ok(tie[i].clone())).unwrap();
        assert_eq!(max.0, 0);
        assert_eq!(min.0, 0);
    }
    #[test]
    fn identifies_nodes_and_integration_points() {
        let mesh = json!({"nodes_m":[[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[0.,0.,1.],[1.,0.,1.],[1.,1.,1.],[0.,1.,1.]],"cells":[[0,1,2,3,4,5,6,7],[0,1,2,3,4,5,6,7]]});
        let ordering = json!({"node_records":"nodes_m array order, zero-based","mesh_format":"hex8_mesh_json_v1","integration_point_records":"cells array order; x then y then z nested loops, each coordinate [-1/sqrt(3),+1/sqrt(3)]"});
        assert_eq!(
            mesh_entity(&mesh, &ordering, &Location::Node, 1).unwrap()["coordinates_m"],
            json!([1., 0., 0.])
        );
        let g = 1.0 / 3.0_f64.sqrt();
        for i in 0..8 {
            let entity = mesh_entity(&mesh, &ordering, &Location::IntegrationPoint, 8 + i).unwrap();
            assert_eq!(entity["cell_index"], 1);
            assert_eq!(
                entity["reference_coordinates"],
                json!([
                    if i & 4 == 0 { -g } else { g },
                    if i & 2 == 0 { -g } else { g },
                    if i & 1 == 0 { -g } else { g }
                ])
            );
            let xyz = entity["coordinates_m"].as_array().unwrap();
            let expected = [
                if i & 4 == 0 {
                    (1.0 - g) / 2.0
                } else {
                    (1.0 + g) / 2.0
                },
                if i & 2 == 0 {
                    (1.0 - g) / 2.0
                } else {
                    (1.0 + g) / 2.0
                },
                if i & 1 == 0 {
                    (1.0 - g) / 2.0
                } else {
                    (1.0 + g) / 2.0
                },
            ];
            for k in 0..3 {
                assert!((xyz[k].as_f64().unwrap() - expected[k]).abs() < 1e-14);
            }
        }
        assert!(mesh_entity(&mesh, &ordering, &Location::IntegrationPoint, 16).is_err());
        let tetra = json!({"node_records":"nodes_m array order, zero-based","mesh_format":"tetra_mesh_json_v1","integration_point_records":"cells array order, one constant-strain point at tetrahedron centroid per cell"});
        let tetra_mesh =
            json!({"nodes_m":[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]],"cells":[[0,1,2,3]]});
        assert_eq!(
            mesh_entity(&tetra_mesh, &tetra, &Location::IntegrationPoint, 0).unwrap()["coordinates_m"],
            json!([0.25, 0.25, 0.25])
        );
        assert!(
            mesh_entity(
                &mesh,
                &json!({"mesh_format":"unknown"}),
                &Location::IntegrationPoint,
                0
            )
            .is_err()
        );
    }
    #[test]
    fn reads_across_chunks_and_refuses_corruption_and_out_of_range() {
        let bytes = |v: &[f64]| v.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>();
        let chunks = [bytes(&[1., 2., 3., 4., 5., 6.]), bytes(&[7., 8., 9.])];
        let field = FieldManifest {
            schema_version: 1,
            mesh_sha256: digest(b"mesh"),
            ordering_sha256: digest(b"order"),
            case_id: "case".into(),
            quantity: Quantity::Displacement,
            location: Location::Node,
            record_count: 3,
            chunks: vec![
                FieldChunk {
                    start_record: 0,
                    record_count: 2,
                    sha256: digest(&chunks[0]),
                    bytes: chunks[0].len() as u64,
                },
                FieldChunk {
                    start_record: 2,
                    record_count: 1,
                    sha256: digest(&chunks[1]),
                    bytes: chunks[1].len() as u64,
                },
            ],
        };
        assert_eq!(
            read_record(&field, 1, 3, |i| Ok(chunks[i].clone())).unwrap(),
            vec![4., 5., 6.]
        );
        assert_eq!(
            read_record(&field, 2, 3, |i| Ok(chunks[i].clone())).unwrap(),
            vec![7., 8., 9.]
        );
        assert!(read_record(&field, 3, 3, |i| Ok(chunks[i].clone())).is_err());
        assert!(read_record(&field, 2, 3, |_| Ok(vec![0; 24])).is_err());
        let (index, vector, magnitude) =
            displacement_maximum(&field, |i| Ok(chunks[i].clone())).unwrap();
        assert_eq!(index, 2);
        assert_eq!(vector, [7., 8., 9.]);
        assert!((magnitude - 194_f64.sqrt()).abs() < 1e-12);
        assert!(displacement_maximum(&field, |_| Ok(vec![0; 24])).is_err());
        let tied = [bytes(&[3., 4., 0., 0., 0., 0.]), bytes(&[0., 5., 0.])];
        let mut tied_field = field.clone();
        for (chunk, data) in tied_field.chunks.iter_mut().zip(&tied) {
            chunk.sha256 = digest(data);
        }
        assert_eq!(
            displacement_maximum(&tied_field, |i| Ok(tied[i].clone()))
                .unwrap()
                .0,
            0
        );
        let huge = [
            bytes(&[f64::MAX, f64::MAX, 0., 0., 0., 0.]),
            tied[1].clone(),
        ];
        tied_field.chunks[0].sha256 = digest(&huge[0]);
        assert_eq!(
            displacement_maximum(&tied_field, |i| Ok(huge[i].clone())).unwrap_err(),
            "RESEARCH_DISPLACEMENT_MAGNITUDE_OVERFLOW"
        );
    }
}
