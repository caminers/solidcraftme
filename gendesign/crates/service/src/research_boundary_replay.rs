//! Replay retained research boundary requests from a verified bundle in an isolated store.
//! Bundle integrity and replay do not imply engineering acceptance or authenticity.
use crate::Service;
use gendesign_contracts::{Capture, Request, Revision, Upload, canonical};
use serde_json::{Value, json};
use std::path::Path;

fn replay_status(replayed: &[String], skipped: &[String]) -> &'static str {
    if replayed.is_empty() {
        "no_requests_replayed"
    } else if skipped.is_empty() {
        "all_cases_replayed"
    } else {
        "partial_replay"
    }
}

/// Verify a multi-case bundle and replay retained boundary requests in an isolated temporary service.
pub fn replay_research_boundaries(path: &Path) -> Result<Value, String> {
    let manifest = gendesign_artifacts::research_multicase_bundle::verify_bundle(path)?;
    let revision: Revision =
        serde_json::from_value(manifest["revision"].clone()).map_err(|e| e.to_string())?;
    let source = gendesign_artifacts::Store::open(&path.join("blobs"))?;
    let input_hash = manifest["base_input_sha256"]
        .as_str()
        .ok_or("input digest missing")?;
    let mut input: Value =
        serde_json::from_slice(&source.read(input_hash)?).map_err(|e| e.to_string())?;
    let cases = input["study"]["cases"].as_array().ok_or("cases missing")?;
    let names = cases
        .iter()
        .map(|c| {
            c["name"]
                .as_str()
                .map(str::to_string)
                .ok_or("case name missing")
        })
        .collect::<Result<Vec<_>, _>>()?;
    let replayed = input
        .get("boundary_evidence")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|e| e["load_request"].is_object() && e["support_request"].is_object())
        .map(|e| {
            e["case_name"]
                .as_str()
                .map(str::to_string)
                .ok_or("evidence case missing")
        })
        .collect::<Result<Vec<_>, _>>()?;
    let skipped: Vec<_> = names
        .iter()
        .filter(|n| !replayed.contains(n))
        .cloned()
        .collect();
    let replay_status = replay_status(&replayed, &skipped);
    if !replayed.is_empty() {
        let capture = Capture {
            study: revision.study.clone(),
            host_commit: revision.host_commit.clone(),
            source: Upload {
                media_type: revision.source.media_type.clone(),
                bytes: source.read(&revision.source.digest)?,
            },
            surface: Upload {
                media_type: revision.surface.media_type.clone(),
                bytes: source.read(&revision.surface.digest)?,
            },
            face_map: serde_json::from_slice(&source.read(&revision.face_map.digest)?)
                .map_err(|e| e.to_string())?,
            geometry_fingerprint: revision.geometry_fingerprint.clone(),
            source_units: revision.source_units.clone(),
            source_to_analysis_scale: revision.source_to_analysis_scale,
        };
        let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let service = Service::open(temp.path())?;
        let imported: Revision = serde_json::from_value(service.handle(Request::Capture {
            capture: Box::new(capture),
        })?)
        .map_err(|e| e.to_string())?;
        if imported.source.digest != revision.source.digest
            || imported.surface.digest != revision.surface.digest
            || imported.face_map.digest != revision.face_map.digest
            || canonical(&imported.study)? != canonical(&revision.study)?
        {
            return Err("REPLAY_IMPORTED_REVISION_MISMATCH".into());
        }
        input["revision_id"] = json!(imported.revision_id);
        service.research_submit_multi(
            &revision.study.project_id,
            &imported.revision_id,
            &canonical(&input)?,
        )?;
    }
    Ok(
        json!({"bundle_integrity":"verified", "original_revision_id":revision.revision_id,
        "input_sha256":input_hash, "replay_status":replay_status, "replayed_cases":replayed, "cases_without_requests":skipped,
        "replay_scope":"same_implementation_research_only", "qualification":"research_only_unqualified",
        "limitations":["bundle not authenticated", "mesh to CAD mapping unqualified", "no physical calibration", "bundle verification assumes no concurrent modification"]}),
    )
}

/// Combine a verified cuboid tessellation/mesh match and complete boundary replay.
/// This is a same-implementation research check, not CAD or physical qualification.
pub fn inspect_cuboid_boundary_chain(path: &Path, object_id: u64) -> Result<Value, String> {
    let cuboid = gendesign_artifacts::research_inspection::cuboid_partition(path, object_id)?;
    if cuboid["classification"]["status"] != "matched_parsed_tessellation_only" {
        return Err("CUBOID_CHAIN_SURFACE_MISMATCH".into());
    }
    let replay = replay_research_boundaries(path)?;
    if replay["replay_status"] != "all_cases_replayed"
        || replay["original_revision_id"] != cuboid["revision_id"]
        || replay["input_sha256"] != cuboid["input_sha256"]
    {
        return Err("CUBOID_CHAIN_REPLAY_INCOMPLETE".into());
    }
    let manifest = gendesign_artifacts::research_multicase_bundle::verify_bundle(path)?;
    let source = gendesign_artifacts::Store::open(&path.join("blobs"))?;
    let input_hash = manifest["base_input_sha256"]
        .as_str()
        .ok_or("CUBOID_CHAIN_INPUT_INVALID")?;
    let input: Value = serde_json::from_slice(&source.read(input_hash)?)
        .map_err(|_| "CUBOID_CHAIN_INPUT_INVALID")?;
    let map_hash = manifest["revision"]["face_map"]["digest"]
        .as_str()
        .ok_or("CUBOID_CHAIN_MAP_INVALID")?;
    let map: Value =
        serde_json::from_slice(&source.read(map_hash)?).map_err(|_| "CUBOID_CHAIN_MAP_INVALID")?;
    let bindings = map["bindings"]
        .as_array()
        .ok_or("CUBOID_CHAIN_MAP_INVALID")?;
    let study = &manifest["revision"]["study"];
    let cases = study["load_cases"]
        .as_array()
        .ok_or("CUBOID_CHAIN_STUDY_INVALID")?;
    let regions = study["regions"]
        .as_array()
        .ok_or("CUBOID_CHAIN_STUDY_INVALID")?;
    let evidence = input["boundary_evidence"]
        .as_array()
        .ok_or("CUBOID_CHAIN_REPLAY_INCOMPLETE")?;
    for entry in evidence {
        for field in ["load_case_name", "support_case_name"] {
            let name = entry[field].as_str().ok_or("CUBOID_CHAIN_CASE_INVALID")?;
            let found: Vec<_> = cases.iter().filter(|case| case["name"] == name).collect();
            if found.len() != 1 {
                return Err("CUBOID_CHAIN_CASE_INVALID".into());
            }
            let region_name = found[0]["region"]
                .as_str()
                .ok_or("CUBOID_CHAIN_REGION_INVALID")?;
            let found: Vec<_> = regions
                .iter()
                .filter(|region| region["name"] == region_name)
                .collect();
            if found.len() != 1 {
                return Err("CUBOID_CHAIN_REGION_INVALID".into());
            }
            let region = found[0];
            let matching: Vec<_> = bindings
                .iter()
                .filter(|binding| {
                    binding["body"] == region["body"]
                        && binding["face"] == region["face"]
                        && binding["exact"] == true
                })
                .collect();
            if matching.len() != 1 || matching[0]["object_id"].as_u64() != Some(object_id) {
                return Err("CUBOID_CHAIN_OBJECT_MISMATCH".into());
            }
        }
    }
    Ok(
        json!({"status":"captured_tessellation_and_all_boundary_requests_replayed", "project_id":cuboid["project_id"], "study_id":cuboid["study_id"], "revision_id":cuboid["revision_id"], "job_id":cuboid["job_id"], "object_id":object_id, "input_sha256":input_hash, "bundle_manifest_sha256":cuboid["bundle_manifest_sha256"], "cuboid":cuboid["classification"], "boundary_replay":replay, "analysis_admitted":false, "qualification":"research_only_unqualified", "limitations":["parsed tessellation is not an exact CAD fidelity certificate", "replay uses the same boundary implementation and caller-selected policies", "bundle integrity is not authentication", "no physical calibration or structural qualification", "concurrent bundle modification unsupported"]}),
    )
}

#[cfg(test)]
mod tests {
    use super::replay_status;

    #[test]
    fn reports_complete_partial_and_absent_replay_distinctly() {
        let one = vec!["case".to_string()];
        assert_eq!(replay_status(&[], &one), "no_requests_replayed");
        assert_eq!(replay_status(&one, &[]), "all_cases_replayed");
        assert_eq!(replay_status(&one, &one), "partial_replay");
    }
}
