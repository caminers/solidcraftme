//! Saved run identity and status-envelope consistency. This does not admit engineering analysis.
use crate::analysis_contract::{AnalysisRun, parse_artifact};
use crate::{Artifact, canonical, valid_digest, valid_id};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisSelection {
    pub schema_version: u32,
    pub project_id: String,
    pub study_id: String,
    pub run_id: String,
    pub request_sha256: String,
}
impl AnalysisSelection {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1
            || !valid_id(&self.project_id)
            || !valid_id(&self.study_id)
            || !valid_id(&self.run_id)
            || !valid_digest(&self.request_sha256)
        {
            return Err("ANALYSIS_SELECTION_INVALID".into());
        }
        Ok(())
    }
    /// Check a local service response's identities/head descriptor, not historical
    /// blob bytes, execution authenticity, numerical fields or engineering validity.
    pub fn from_status(
        value: &Value,
        project: &str,
        study: &str,
    ) -> Result<(Self, AnalysisRun), String> {
        let run: AnalysisRun =
            serde_json::from_value(value["run"].clone()).map_err(|e| e.to_string())?;
        run.validate()?;
        let selection = Self {
            schema_version: 1,
            project_id: run.project_id.clone(),
            study_id: run.study_id.clone(),
            run_id: run.run_id.clone(),
            request_sha256: run.request_sha256.clone(),
        };
        selection.validate()?;
        let request: Artifact =
            serde_json::from_value(value["request"].clone()).map_err(|e| e.to_string())?;
        let head: Artifact =
            serde_json::from_value(value["run_record"].clone()).map_err(|e| e.to_string())?;
        let history: Vec<Artifact> =
            serde_json::from_value(value["history"].clone()).map_err(|e| e.to_string())?;
        let _: AnalysisRun = parse_artifact(&head, &canonical(&run)?, "analysis_run_record")?;
        let mut seen = std::collections::BTreeSet::new();
        if project != selection.project_id
            || study != selection.study_id
            || value["schema_version"] != 1
            || value["analysis_admitted"] != false
            || value["qualification"] != "not_evaluated"
            || value["purpose"] != "numerical_verification"
            || value["solver"] != "rust_hex8_v1"
            || request.digest != selection.request_sha256
            || request.role != "analysis_request"
            || request.media_type != "application/json"
            || request.bytes == 0
            || request.bytes > 262144
            || history.is_empty()
            || history.len() > 512
            || history
                .last()
                .is_none_or(|a| canonical(a).ok() != canonical(&head).ok())
            || history.iter().any(|a| {
                !valid_digest(&a.digest)
                    || !seen.insert(a.digest.clone())
                    || a.bytes == 0
                    || a.bytes > crate::MAX_ARTIFACT as u64
                    || a.role != "analysis_run_record"
                    || a.media_type != "application/json"
            })
        {
            return Err("ANALYSIS_STATUS_BINDING_INVALID".into());
        }
        Ok((selection, run))
    }
    pub fn bind_summary(&self, value: &Value) -> Result<(), String> {
        self.validate()?;
        if value["project_id"] != self.project_id
            || value["study_id"] != self.study_id
            || value["run_id"] != self.run_id
            || value["request_sha256"] != self.request_sha256
            || value["analysis_admitted"] != false
            || value["source_authenticated"] != false
            || value["qualification"] != "numerical_consistency_only"
            || value["verified"] != true
            || value["bundle_manifest_sha256"]
                .as_str()
                .is_none_or(|h| !valid_digest(h))
        {
            return Err("ANALYSIS_SUMMARY_BINDING_INVALID".into());
        }
        Ok(())
    }
}
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn status_head_scope_and_saved_selection_are_exact() {
        let f: Value =
            serde_json::from_str(include_str!("../testdata/analysis-execution.json")).unwrap();
        let bytes = canonical(&f["run"]).unwrap();
        let head = Artifact {
            digest: crate::digest(&bytes),
            bytes: bytes.len() as u64,
            role: "analysis_run_record".into(),
            media_type: "application/json".into(),
        };
        let v = json!({"schema_version":1,"analysis_admitted":false,"qualification":"not_evaluated","purpose":"numerical_verification","solver":"rust_hex8_v1","run":f["run"],"request":f["evidence"]["request"],"run_record":head,"history":[head]});
        let project = f["run"]["project_id"].as_str().unwrap();
        let study = f["run"]["study_id"].as_str().unwrap();
        let (selection, _) = AnalysisSelection::from_status(&v, project, study).unwrap();
        selection.validate().unwrap();
        assert!(AnalysisSelection::from_status(&v, &crate::id(), study).is_err());
        for (field, value) in [
            ("analysis_admitted", json!(true)),
            ("purpose", json!("engineering_prediction")),
            ("qualification", json!("qualified")),
            ("history", json!([])),
        ] {
            let mut bad = v.clone();
            bad[field] = value;
            assert!(AnalysisSelection::from_status(&bad, project, study).is_err());
        }
        let mut bad = v.clone();
        bad["run"]["generation"] = json!(2);
        assert!(AnalysisSelection::from_status(&bad, project, study).is_err());
        let mut bad = v;
        bad["request"]["digest"] = json!("f".repeat(64));
        assert!(AnalysisSelection::from_status(&bad, project, study).is_err());
    }
    #[test]
    fn summary_cannot_change_selected_request_or_admission() {
        let s = AnalysisSelection {
            schema_version: 1,
            project_id: crate::id(),
            study_id: crate::id(),
            run_id: crate::id(),
            request_sha256: "a".repeat(64),
        };
        let v = json!({"project_id":s.project_id,"study_id":s.study_id,"run_id":s.run_id,"request_sha256":s.request_sha256,"verified":true,"analysis_admitted":false,"source_authenticated":false,"qualification":"numerical_consistency_only","bundle_manifest_sha256":"b".repeat(64)});
        s.bind_summary(&v).unwrap();
        for (field, value) in [
            ("run_id", json!(crate::id())),
            ("request_sha256", json!("f".repeat(64))),
            ("analysis_admitted", json!(true)),
            ("source_authenticated", json!(true)),
        ] {
            let mut bad = v.clone();
            bad[field] = value;
            assert!(s.bind_summary(&bad).is_err());
        }
    }
}
