//! Self-reported research boundary provenance. Consistency is not authentication.
use crate::{canonical, digest, valid_digest};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

/// A request either embeds its exact mesh or references the study mesh by hash.
/// The two representations are mutually exclusive, including explicit nulls.
fn request_mesh_matches(request: &Value, mesh_hash: &str) -> Result<bool, String> {
    match (request.get("mesh"), request.get("mesh_ref_sha256")) {
        (Some(mesh), None) => Ok(mesh.is_object() && digest(&canonical(mesh)?) == mesh_hash),
        (None, Some(reference)) => Ok(reference.as_str() == Some(mesh_hash)),
        _ => Ok(false),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoundaryEvidence {
    pub case_name: String,
    pub load_case_name: String,
    pub support_case_name: String,
    pub face_map_sha256: String,
    pub mesh_sha256: String,
    pub load_mesh_faces_sha256: String,
    pub support_mesh_faces_sha256: String,
    pub load_request_sha256: String,
    pub support_request_sha256: String,
    pub forces_sha256: String,
    pub constraints_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load_request: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support_request: Option<Value>,
    /// Optional measured per-triangle areas, checked against replay by the service.
    #[serde(
        default,
        deserialize_with = "deserialize_source_coverage",
        skip_serializing_if = "Option::is_none"
    )]
    pub load_source_triangle_coverage: Option<Vec<Value>>,
    #[serde(
        default,
        deserialize_with = "deserialize_source_coverage",
        skip_serializing_if = "Option::is_none"
    )]
    pub support_source_triangle_coverage: Option<Vec<Value>>,
}

fn deserialize_source_coverage<'de, D>(deserializer: D) -> Result<Option<Vec<Value>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Vec::<Value>::deserialize(deserializer).map(Some)
}

/// Absence is supported; an explicit null is invalid rather than silently absent.
pub fn deserialize_present<'de, D>(
    deserializer: D,
) -> Result<Option<Vec<BoundaryEvidence>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Vec::<BoundaryEvidence>::deserialize(deserializer).map(Some)
}

/// Check case identities and content hashes; does not establish origin of claims.
pub fn validate_boundary_evidence(
    evidence: &[BoundaryEvidence],
    study: &Value,
) -> Result<(), String> {
    let cases = study["cases"]
        .as_array()
        .ok_or("BOUNDARY_EVIDENCE_INVALID")?;
    if evidence.is_empty() || evidence.len() > cases.len() {
        return Err("BOUNDARY_EVIDENCE_INVALID".into());
    }
    let mesh_hash = digest(&canonical(&study["mesh"])?);
    let mut names = BTreeSet::new();
    for e in evidence {
        if [
            &e.face_map_sha256,
            &e.mesh_sha256,
            &e.load_mesh_faces_sha256,
            &e.support_mesh_faces_sha256,
            &e.load_request_sha256,
            &e.support_request_sha256,
            &e.forces_sha256,
            &e.constraints_sha256,
        ]
        .iter()
        .any(|h| !valid_digest(h))
            || e.case_name.trim().is_empty()
            || e.load_case_name.trim().is_empty()
            || e.support_case_name.trim().is_empty()
            || !names.insert(&e.case_name)
            || e.mesh_sha256 != mesh_hash
        {
            return Err("BOUNDARY_EVIDENCE_INVALID".into());
        }
        match (&e.load_request, &e.support_request) {
            (None, None)
                if e.load_source_triangle_coverage.is_none()
                    && e.support_source_triangle_coverage.is_none() => {}
            (Some(load), Some(support)) => {
                if !load.is_object()
                    || !support.is_object()
                    || load["schema_version"] != 1
                    || support["schema_version"] != 1
                    || load["load_case_name"].as_str() != Some(&e.load_case_name)
                    || support["support_case_name"].as_str() != Some(&e.support_case_name)
                    || !load["mesh_faces"].is_array()
                    || !support["mesh_faces"].is_array()
                    || digest(&canonical(load)?) != e.load_request_sha256
                    || digest(&canonical(support)?) != e.support_request_sha256
                    || !request_mesh_matches(load, &mesh_hash)?
                    || !request_mesh_matches(support, &mesh_hash)?
                    || digest(&canonical(&load["mesh_faces"])?) != e.load_mesh_faces_sha256
                    || digest(&canonical(&support["mesh_faces"])?) != e.support_mesh_faces_sha256
                {
                    return Err("BOUNDARY_EVIDENCE_REQUEST_MISMATCH".into());
                }
            }
            _ => return Err("BOUNDARY_EVIDENCE_REQUEST_INCOMPLETE".into()),
        }
        for coverage in [
            &e.load_source_triangle_coverage,
            &e.support_source_triangle_coverage,
        ]
        .into_iter()
        .flatten()
        {
            if coverage.is_empty()
                || coverage.len() > 100_000
                || coverage.iter().any(|v| !v.is_object())
            {
                return Err("BOUNDARY_EVIDENCE_SOURCE_COVERAGE_INVALID".into());
            }
        }
        let mut matches = cases
            .iter()
            .filter(|c| c["name"].as_str() == Some(e.case_name.as_str()));
        let case = matches.next().ok_or("BOUNDARY_EVIDENCE_CASE_MISSING")?;
        if matches.next().is_some()
            || !case["forces"].is_array()
            || !case["constraints"].is_array()
            || digest(&canonical(&case["forces"])?) != e.forces_sha256
            || digest(&canonical(&case["constraints"])?) != e.constraints_sha256
        {
            return Err("BOUNDARY_EVIDENCE_CASE_MISMATCH".into());
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn binds_claims_to_case_and_rejects_tampering() {
        let study =
            json!({"mesh":{"nodes_m":[]},"cases":[{"name":"a","forces":[1],"constraints":[2]}]});
        let h = "a".repeat(64);
        let e = BoundaryEvidence {
            case_name: "a".into(),
            load_case_name: "load".into(),
            support_case_name: "support".into(),
            face_map_sha256: h.clone(),
            mesh_sha256: digest(&canonical(&study["mesh"]).unwrap()),
            load_mesh_faces_sha256: h.clone(),
            support_mesh_faces_sha256: h.clone(),
            load_request_sha256: h.clone(),
            support_request_sha256: h,
            forces_sha256: digest(&canonical(&study["cases"][0]["forces"]).unwrap()),
            constraints_sha256: digest(&canonical(&study["cases"][0]["constraints"]).unwrap()),
            load_request: None,
            support_request: None,
            load_source_triangle_coverage: None,
            support_source_triangle_coverage: None,
        };
        assert!(validate_boundary_evidence(std::slice::from_ref(&e), &study).is_ok());
        let mut changed = study.clone();
        changed["cases"][0]["forces"][0] = json!(3);
        assert!(validate_boundary_evidence(std::slice::from_ref(&e), &changed).is_err());
        assert!(validate_boundary_evidence(&[e.clone(), e], &study).is_err());
        let mut witnessed = BoundaryEvidence {
            case_name: "a".into(),
            load_case_name: "load".into(),
            support_case_name: "support".into(),
            face_map_sha256: "a".repeat(64),
            mesh_sha256: digest(&canonical(&study["mesh"]).unwrap()),
            load_mesh_faces_sha256: String::new(),
            support_mesh_faces_sha256: String::new(),
            load_request_sha256: String::new(),
            support_request_sha256: String::new(),
            forces_sha256: digest(&canonical(&study["cases"][0]["forces"]).unwrap()),
            constraints_sha256: digest(&canonical(&study["cases"][0]["constraints"]).unwrap()),
            load_request: Some(
                json!({"schema_version":1,"load_case_name":"load","mesh":study["mesh"],"mesh_faces":[[0,1,2,3]]}),
            ),
            support_request: Some(
                json!({"schema_version":1,"support_case_name":"support","mesh":study["mesh"],"mesh_faces":[[0,1,2,3]]}),
            ),
            load_source_triangle_coverage: None,
            support_source_triangle_coverage: None,
        };
        let load = witnessed.load_request.as_ref().unwrap();
        let support = witnessed.support_request.as_ref().unwrap();
        witnessed.load_request_sha256 = digest(&canonical(load).unwrap());
        witnessed.support_request_sha256 = digest(&canonical(support).unwrap());
        witnessed.load_mesh_faces_sha256 = digest(&canonical(&load["mesh_faces"]).unwrap());
        witnessed.support_mesh_faces_sha256 = digest(&canonical(&support["mesh_faces"]).unwrap());
        assert!(validate_boundary_evidence(&[witnessed.clone()], &study).is_ok());
        let mut compact = witnessed.clone();
        for request in [&mut compact.load_request, &mut compact.support_request] {
            let object = request.as_mut().unwrap().as_object_mut().unwrap();
            object.remove("mesh");
            object.insert("mesh_ref_sha256".into(), json!(compact.mesh_sha256));
        }
        compact.load_request_sha256 =
            digest(&canonical(compact.load_request.as_ref().unwrap()).unwrap());
        compact.support_request_sha256 =
            digest(&canonical(compact.support_request.as_ref().unwrap()).unwrap());
        assert!(validate_boundary_evidence(&[compact.clone()], &study).is_ok());
        let mut wrong_reference = compact.clone();
        wrong_reference.load_request.as_mut().unwrap()["mesh_ref_sha256"] = json!("0".repeat(64));
        wrong_reference.load_request_sha256 =
            digest(&canonical(wrong_reference.load_request.as_ref().unwrap()).unwrap());
        assert_eq!(
            validate_boundary_evidence(&[wrong_reference], &study).unwrap_err(),
            "BOUNDARY_EVIDENCE_REQUEST_MISMATCH"
        );
        let mut both = compact;
        both.support_request.as_mut().unwrap()["mesh"] = study["mesh"].clone();
        both.support_request_sha256 =
            digest(&canonical(both.support_request.as_ref().unwrap()).unwrap());
        assert_eq!(
            validate_boundary_evidence(&[both], &study).unwrap_err(),
            "BOUNDARY_EVIDENCE_REQUEST_MISMATCH"
        );
        let mut null_coverage = serde_json::to_value(&witnessed).unwrap();
        null_coverage["support_source_triangle_coverage"] = Value::Null;
        assert!(serde_json::from_value::<BoundaryEvidence>(null_coverage).is_err());
        let mut empty_coverage = witnessed.clone();
        empty_coverage.support_source_triangle_coverage = Some(vec![]);
        assert_eq!(
            validate_boundary_evidence(&[empty_coverage], &study).unwrap_err(),
            "BOUNDARY_EVIDENCE_SOURCE_COVERAGE_INVALID"
        );
        // Even a self-consistent rehash of a different request mesh must not
        // attach its node-indexed boundary results to the study mesh.
        let mut wrong_mesh = witnessed.clone();
        let changed_request = wrong_mesh.load_request.as_mut().unwrap();
        changed_request["mesh"]["nodes_m"] = json!([[1, 2, 3]]);
        wrong_mesh.load_request_sha256 = digest(&canonical(changed_request).unwrap());
        assert_eq!(
            validate_boundary_evidence(&[wrong_mesh], &study).unwrap_err(),
            "BOUNDARY_EVIDENCE_REQUEST_MISMATCH"
        );
        witnessed.load_request.as_mut().unwrap()["mesh_faces"][0][0] = json!(99);
        assert!(validate_boundary_evidence(&[witnessed.clone()], &study).is_err());
        witnessed.load_request = None;
        assert!(validate_boundary_evidence(&[witnessed], &study).is_err());
        assert!(validate_boundary_evidence(&[], &study).is_err());
    }
}

/// Require a complete, replayable boundary record for every analysis case.
/// This verifies record structure and hashes, not the physical transfer.
pub fn require_complete_replay(evidence: &[BoundaryEvidence], study: &Value) -> Result<(), String> {
    validate_boundary_evidence(evidence, study)?;
    let cases = study["cases"]
        .as_array()
        .ok_or("BOUNDARY_EVIDENCE_INVALID")?;
    if evidence.len() != cases.len()
        || evidence
            .iter()
            .any(|entry| entry.load_request.is_none() || entry.support_request.is_none())
    {
        return Err("BOUNDARY_EVIDENCE_REPLAY_INCOMPLETE".into());
    }
    Ok(())
}

/// Require each recorded load and support region to bind to the selected object.
/// Replaying their physical transfer remains the service's responsibility.
pub fn require_cuboid_object_bindings(
    evidence: &[BoundaryEvidence],
    study: &Value,
    face_map: &Value,
    object_id: u64,
) -> Result<(), String> {
    let cases = study["load_cases"]
        .as_array()
        .ok_or("BOUNDARY_EVIDENCE_STUDY_INVALID")?;
    let regions = study["regions"]
        .as_array()
        .ok_or("BOUNDARY_EVIDENCE_STUDY_INVALID")?;
    let bindings = face_map["bindings"]
        .as_array()
        .ok_or("BOUNDARY_EVIDENCE_MAP_INVALID")?;
    for entry in evidence {
        for name in [&entry.load_case_name, &entry.support_case_name] {
            let matched: Vec<_> = cases.iter().filter(|case| case["name"] == *name).collect();
            if matched.len() != 1 {
                return Err("BOUNDARY_EVIDENCE_CASE_AMBIGUOUS".into());
            }
            let region_name = matched[0]["region"]
                .as_str()
                .ok_or("BOUNDARY_EVIDENCE_REGION_INVALID")?;
            let matched: Vec<_> = regions
                .iter()
                .filter(|region| region["name"] == region_name)
                .collect();
            if matched.len() != 1 {
                return Err("BOUNDARY_EVIDENCE_REGION_INVALID".into());
            }
            let region = matched[0];
            let matched: Vec<_> = bindings
                .iter()
                .filter(|binding| {
                    binding["body"] == region["body"]
                        && binding["face"] == region["face"]
                        && binding["exact"] == true
                })
                .collect();
            if matched.len() != 1 || matched[0]["object_id"].as_u64() != Some(object_id) {
                return Err("BOUNDARY_EVIDENCE_OBJECT_MISMATCH".into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod complete_replay_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn object_binding_rejects_wrong_or_ambiguous_regions() {
        let entry: BoundaryEvidence = serde_json::from_value(json!({
            "case_name":"service","load_case_name":"load","support_case_name":"fixed",
            "face_map_sha256":"a","mesh_sha256":"b","load_mesh_faces_sha256":"c",
            "support_mesh_faces_sha256":"d","load_request_sha256":"e","support_request_sha256":"f",
            "forces_sha256":"g","constraints_sha256":"h"
        }))
        .unwrap();
        let study = json!({"load_cases":[{"name":"load","region":"l"},{"name":"fixed","region":"s"}],
            "regions":[{"name":"l","body":"body","face":"one"},{"name":"s","body":"body","face":"two"}]});
        let map = json!({"bindings":[{"body":"body","face":"one","exact":true,"object_id":2},
                                      {"body":"body","face":"two","exact":true,"object_id":2}]});
        assert!(
            require_cuboid_object_bindings(std::slice::from_ref(&entry), &study, &map, 2).is_ok()
        );
        let mut wrong = map.clone();
        wrong["bindings"][1]["object_id"] = json!(3);
        assert_eq!(
            require_cuboid_object_bindings(std::slice::from_ref(&entry), &study, &wrong, 2)
                .unwrap_err(),
            "BOUNDARY_EVIDENCE_OBJECT_MISMATCH"
        );
        let mut ambiguous = study.clone();
        ambiguous["load_cases"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name":"load","region":"l"}));
        assert_eq!(
            require_cuboid_object_bindings(&[entry], &ambiguous, &map, 2).unwrap_err(),
            "BOUNDARY_EVIDENCE_CASE_AMBIGUOUS"
        );
    }
}
