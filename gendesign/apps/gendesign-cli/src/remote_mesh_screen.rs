//! Validate scope and internal consistency of an unqualified service mesh screen.
use gendesign_contracts::valid_digest;
use serde_json::Value;

pub fn validate(value: &Value, project: &str, job: &str, tolerance: f64) -> Result<bool, String> {
    let invalid = || "RESEARCH_MESH_SCREEN_RESPONSE_INVALID".to_string();
    let topology = &value["topology"];
    let near = &value["near_nodes"];
    let jac = &value["result"];
    let nodes = topology["nodes"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or_else(invalid)?;
    let cells = topology["cells"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or_else(invalid)?;
    let positive = jac["strictly_positive_cells"]
        .as_u64()
        .ok_or_else(invalid)?;
    let inconclusive = jac["inconclusive_cells"].as_u64().ok_or_else(invalid)?;
    let coincident = topology["exact_coincident_extra_nodes"]
        .as_u64()
        .ok_or_else(invalid)?;
    let exact = near["exact_pairs"].as_u64().ok_or_else(invalid)?;
    let nonzero = near["nonzero_pairs_within_tolerance"]
        .as_u64()
        .ok_or_else(invalid)?;
    let combinatorial = topology["combinatorial_checks_passed"]
        .as_bool()
        .ok_or_else(invalid)?;
    let passed =
        combinatorial && coincident == 0 && exact == 0 && nonzero == 0 && inconclusive == 0;
    if value["project_id"].as_str() != Some(project)
        || value["job_id"].as_str() != Some(job)
        || near["tolerance_m"].as_f64() != Some(tolerance)
        || near["node_count"].as_u64() != Some(nodes)
        || jac["cells"].as_u64() != Some(cells)
        || positive.checked_add(inconclusive) != Some(cells)
        || value["analysis_admitted"] != false
        || value["qualification"] != "research_only_unqualified"
        || value["screen_passed"].as_bool() != Some(passed)
        || ["input_sha256", "mesh_sha256", "mesh_bytes_sha256"]
            .iter()
            .any(|k| value[*k].as_str().is_none_or(|x| !valid_digest(x)))
        || value["mesh_sha256"] != value["mesh_bytes_sha256"]
    {
        return Err(invalid());
    }
    Ok(passed)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn rejects_wrong_job_and_inconsistent_pass() {
        let mut v = json!({"project_id":"p","job_id":"j","input_sha256":"1".repeat(64),"mesh_sha256":"2".repeat(64),"mesh_bytes_sha256":"2".repeat(64),"analysis_admitted":false,"qualification":"research_only_unqualified","screen_passed":true,"topology":{"nodes":8,"cells":1,"combinatorial_checks_passed":true,"exact_coincident_extra_nodes":0},"near_nodes":{"tolerance_m":1e-9,"node_count":8,"exact_pairs":0,"nonzero_pairs_within_tolerance":0},"result":{"cells":1,"strictly_positive_cells":1,"inconclusive_cells":0}});
        assert!(validate(&v, "p", "j", 1e-9).unwrap());
        assert!(validate(&v, "p", "other", 1e-9).is_err());
        v["near_nodes"]["exact_pairs"] = json!(1);
        assert!(validate(&v, "p", "j", 1e-9).is_err());
        v["screen_passed"] = json!(false);
        assert!(!validate(&v, "p", "j", 1e-9).unwrap());
        v["result"]["cells"] = json!(2);
        assert!(validate(&v, "p", "j", 1e-9).is_err());
    }
}
