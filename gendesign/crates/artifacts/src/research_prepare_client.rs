//! Verify and save a non-admitting research input from the service.
use gendesign_analysis::{OrthotropicElastic, fem::HexMesh};
use gendesign_contracts::{
    MAX_ARTIFACT, Request, ResearchPreparation, canonical, digest, id, valid_digest, valid_id,
};
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::Path,
};

/// Preparation, boundary derivation and frozen-input submission validate the full
/// bounded mesh before returning a result.
/// Native clients run these calls away from the window thread. Keep the response
/// wait finite without mistaking valid large-mesh work for a 30-second failure.
/// This changes observation time only, not mesh, payload, worker or solve limits.
pub fn response_timeout(request: &Request) -> std::time::Duration {
    let seconds = match request {
        Request::AnalysisCheckInputs { .. }
        | Request::AnalysisRegister { .. }
        | Request::AnalysisExportDescriptor { .. }
        | Request::ResearchPrepareMulti { .. }
        | Request::ResearchRectilinearFaces { .. }
        | Request::ResearchSubmitMulti { .. } => 180,
        _ => 30,
    };
    std::time::Duration::from_secs(seconds)
}

// Compare complete values, allowing omitted optional nulls and equivalent numeric encodings.
fn contains(expected: &Value, actual: &Value) -> bool {
    match (expected, actual) {
        (Value::Object(a), Value::Object(b)) => {
            a.iter()
                .filter(|(_, v)| !v.is_null())
                .all(|(k, v)| b.get(k).is_some_and(|x| contains(v, x)))
                && b.iter()
                    .filter(|(_, v)| !v.is_null())
                    .all(|(k, v)| a.get(k).is_some_and(|x| contains(x, v)))
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| contains(x, y))
        }
        (Value::Number(a), Value::Number(b)) => {
            if a == b {
                true
            } else if (a.is_i64() || a.is_u64()) && (b.is_i64() || b.is_u64()) {
                false
            } else {
                let exact_integer = |n: &serde_json::Number| {
                    n.as_i64()
                        .map(|v| v.unsigned_abs() <= 9_007_199_254_740_992)
                        .or_else(|| n.as_u64().map(|v| v <= 9_007_199_254_740_992))
                        .unwrap_or(true)
                };
                exact_integer(a)
                    && exact_integer(b)
                    && a.as_f64().zip(b.as_f64()).is_some_and(|(x, y)| x == y)
            }
        }
        _ => expected == actual,
    }
}

/// Apply an explicit host selection without silently changing a file-declared policy.
pub fn select_mesh_policy(
    file_policy: &mut Option<gendesign_contracts::research_mesh_policy::ResearchMeshScreenPolicy>,
    tolerance_m: Option<f64>,
) -> Result<(), String> {
    if let Some(tolerance) = tolerance_m {
        let selected = gendesign_contracts::research_mesh_policy::ResearchMeshScreenPolicy {
            schema_version: 1,
            near_node_tolerance_m: tolerance,
            require_rectilinear_partition: false,
            require_cell_injectivity: false,
        };
        selected.validate()?;
        if let Some(existing) = file_policy.as_ref() {
            existing.validate()?;
            if existing.schema_version != selected.schema_version
                || existing.near_node_tolerance_m != selected.near_node_tolerance_m
            {
                return Err("PREPARE_CLIENT_MESH_POLICY_CONFLICT".into());
            }
        } else {
            *file_policy = Some(selected);
        }
    }
    Ok(())
}

/// Strengthen an existing policy when explicitly requested by the host.
pub fn require_rectilinear_policy(
    policy: &mut Option<gendesign_contracts::research_mesh_policy::ResearchMeshScreenPolicy>,
    required: bool,
) -> Result<(), String> {
    if required {
        let selected = policy
            .as_mut()
            .ok_or("PREPARE_CLIENT_MESH_POLICY_REQUIRED")?;
        selected.validate()?;
        selected.require_rectilinear_partition = true;
    }
    Ok(())
}

/// Strengthen an existing research policy with the individual-cell check.
pub fn require_cell_injectivity_policy(
    policy: &mut Option<gendesign_contracts::research_mesh_policy::ResearchMeshScreenPolicy>,
    required: bool,
) -> Result<(), String> {
    if required {
        let selected = policy
            .as_mut()
            .ok_or("PREPARE_CLIENT_MESH_POLICY_REQUIRED")?;
        selected.validate()?;
        selected.require_cell_injectivity = true;
    }
    Ok(())
}

/// Read a bounded preparation file before making any service request.
pub fn read_preparation(path: &Path) -> Result<ResearchPreparation, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(MAX_ARTIFACT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.is_empty() || bytes.len() > MAX_ARTIFACT {
        return Err("PREPARE_CLIENT_INPUT_LIMIT".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

/// Service claims are not authenticated or engineering qualification. The destination
/// directory must not be modified concurrently and must support hard links.
pub fn prepare_to_file<F>(
    project: &str,
    revision: &str,
    preparation: ResearchPreparation,
    destination: &Path,
    send: F,
) -> Result<Value, String>
where
    F: FnOnce(&Request) -> Result<Value, String>,
{
    if !valid_id(project)
        || !valid_id(revision)
        || preparation.schema_version != 1
        || preparation.cases.is_empty()
        || preparation.cases.len() > 64
    {
        return Err("PREPARE_CLIENT_INPUT_INVALID".into());
    }
    if let Some(policy) = &preparation.mesh_screen_policy {
        policy.validate()?;
    }
    let expected_mesh: HexMesh =
        serde_json::from_value(serde_json::to_value(&preparation.mesh).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let expected_material: OrthotropicElastic =
        serde_json::from_value(preparation.material.clone()).map_err(|e| e.to_string())?;
    expected_material.local_stiffness()?;
    let req = Request::ResearchPrepareMulti {
        project_id: project.into(),
        revision_id: revision.into(),
        preparation: Box::new(preparation.clone()),
    };
    if canonical(&req)?.len() > gendesign_contracts::MAX_REQUEST {
        return Err("PREPARE_CLIENT_INPUT_LIMIT".into());
    }
    let reply = send(&req)?;
    let input = &reply["input"];
    if reply["project_id"] != project
        || reply["revision_id"] != revision
        || reply["status"] != "research_input_prepared"
        || reply["analysis_admitted"] != false
        || reply["qualification"] != "research_only_unqualified"
        || input["revision_id"] != revision
        || input["schema_version"] != 1
        || input["experimental_unqualified"] != true
        || ["source_surface_sha256", "process_sha256"]
            .iter()
            .any(|k| input[*k].as_str().is_none_or(|v| !valid_digest(v)))
    {
        return Err("PREPARE_CLIENT_RESPONSE_INVALID".into());
    }
    let expected_policy = preparation
        .mesh_screen_policy
        .as_ref()
        .map(serde_json::to_value)
        .transpose()
        .map_err(|e| e.to_string())?;
    if input.get("mesh_screen_policy") != expected_policy.as_ref() {
        return Err("PREPARE_CLIENT_RESPONSE_INVALID".into());
    }
    let mesh: HexMesh = serde_json::from_value(input["study"]["mesh"].clone())
        .map_err(|_| "PREPARE_CLIENT_RESPONSE_INVALID")?;
    let material: OrthotropicElastic = serde_json::from_value(input["study"]["material"].clone())
        .map_err(|_| "PREPARE_CLIENT_RESPONSE_INVALID")?;
    if canonical(&mesh)? != canonical(&expected_mesh)?
        || canonical(&material)? != canonical(&expected_material)?
    {
        return Err("PREPARE_CLIENT_RESPONSE_INVALID".into());
    }
    let evidence: Vec<gendesign_contracts::research_boundary::BoundaryEvidence> =
        serde_json::from_value(input["boundary_evidence"].clone())
            .map_err(|_| "PREPARE_CLIENT_RESPONSE_INVALID")?;
    gendesign_contracts::research_boundary::validate_boundary_evidence(&evidence, &input["study"])?;
    let cases = input["study"]["cases"]
        .as_array()
        .ok_or("PREPARE_CLIENT_RESPONSE_INVALID")?;
    if cases.len() != preparation.cases.len() || evidence.len() != cases.len() {
        return Err("PREPARE_CLIENT_RESPONSE_INVALID".into());
    }
    for (i, requested) in preparation.cases.iter().enumerate() {
        let record = &evidence[i];
        let without_mesh = |request: &Value| -> Option<Value> {
            let mut request = request.clone();
            request.as_object_mut()?.remove("mesh_ref_sha256");
            Some(request)
        };
        if cases[i]["name"] != requested.name
            || record.case_name != requested.name
            || record
                .load_request
                .as_ref()
                .and_then(without_mesh)
                .is_none_or(|v| !contains(&requested.load, &v))
            || record
                .support_request
                .as_ref()
                .and_then(without_mesh)
                .is_none_or(|v| !contains(&requested.support, &v))
        {
            return Err("PREPARE_CLIENT_RESPONSE_INVALID".into());
        }
    }
    let bytes = canonical(input)?;
    if bytes.len() > MAX_ARTIFACT || reply["input_sha256"] != digest(&bytes) {
        return Err("PREPARE_CLIENT_RESPONSE_INVALID".into());
    }
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if destination.file_name().is_none() {
        return Err("PREPARE_CLIENT_DESTINATION_INVALID".into());
    }
    let staging = parent.join(format!(".gendesign-input-{}.tmp", id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staging)
        .map_err(|e| e.to_string())?;
    let result: Result<(), String> = (|| {
        file.write_all(&bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        fs::hard_link(&staging, destination).map_err(|e| e.to_string())?;
        Ok(())
    })();
    let _ = fs::remove_file(&staging);
    result?;
    let material_comparison = reply
        .get("material_comparison")
        .cloned()
        .unwrap_or_else(|| json!({"status":"not_reported"}));
    Ok(
        json!({"project_id":project,"revision_id":revision,"input_sha256":digest(&bytes),"path":destination.to_string_lossy(),"mesh_screen_policy":expected_policy,"material_comparison":material_comparison,"analysis_admitted":false,"qualification":"research_only_unqualified","status":"research_input_file_created"}),
    )
}

#[cfg(test)]
mod tests {
    use super::contains;
    use serde_json::json;
    #[test]
    #[allow(clippy::unwrap_used)]
    fn selection_preserves_file_policy_and_rejects_conflicts() {
        let mut policy = None;
        assert!(super::require_rectilinear_policy(&mut policy, true).is_err());
        assert!(super::require_cell_injectivity_policy(&mut policy, true).is_err());
        super::select_mesh_policy(&mut policy, Some(1e-9)).unwrap();
        super::select_mesh_policy(&mut policy, Some(1e-9)).unwrap();
        assert_eq!(
            super::select_mesh_policy(&mut policy, Some(2e-9)).unwrap_err(),
            "PREPARE_CLIENT_MESH_POLICY_CONFLICT"
        );
        assert!(super::select_mesh_policy(&mut policy, Some(0.)).is_err());
        assert_eq!(policy.as_ref().unwrap().near_node_tolerance_m, 1e-9);
        super::require_rectilinear_policy(&mut policy, true).unwrap();
        super::select_mesh_policy(&mut policy, Some(1e-9)).unwrap();
        super::require_cell_injectivity_policy(&mut policy, true).unwrap();
        super::select_mesh_policy(&mut policy, Some(1e-9)).unwrap();
        let selected = policy.unwrap();
        assert!(selected.require_rectilinear_partition);
        assert!(selected.require_cell_injectivity);
    }
    #[test]
    fn supplied_parameters_must_match_without_losing_integer_precision() {
        assert!(contains(&json!({"x":1,"optional":null}), &json!({"x":1.0})));
        assert!(!contains(&json!({"x":1}), &json!({"x":1.0,"extra":true})));
        assert!(!contains(&json!({"x":1}), &json!({"x":2.0})));
        assert!(!contains(
            &json!(9007199254740992_u64),
            &json!(9007199254740993_u64)
        ));
        assert!(!contains(
            &json!(9007199254740993_u64),
            &json!(9007199254740992.0)
        ));
        assert!(!contains(&json!([1, 2]), &json!([1])));
    }
}
