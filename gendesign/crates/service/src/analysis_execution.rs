//! Strict local execution/result graph checks. These do not grant engineering admission.
use super::{Result, Service, err};
pub(super) use gendesign_contracts::analysis_execution::{
    AnalysisLimits, ExecutionRecord, SupervisedCase, SupervisionReceipt,
};
use gendesign_contracts::{
    Artifact,
    analysis_contract::{
        AnalysisEvidence, AnalysisRequest, AnalysisRun, AnalysisWorkerOutput, RunState,
        parse_artifact,
    },
    canonical, digest,
};
use rusqlite::Connection;
use serde_json::Value;

impl Service {
    pub(super) fn analysis_json<T: serde::de::DeserializeOwned>(
        &self,
        db: &Connection,
        project: &str,
        a: &Artifact,
        role: &str,
    ) -> Result<T> {
        let bytes = self.analysis_owned_bytes(db, project, a)?;
        parse_artifact(a, &bytes, role)
    }
    pub(super) fn analysis_check_execution(
        &self,
        db: &Connection,
        request: &AnalysisRequest,
        run: &AnalysisRun,
        a: &Artifact,
    ) -> Result<ExecutionRecord> {
        let record: ExecutionRecord =
            self.analysis_json(db, &run.project_id, a, "analysis_execution_record")?;
        let order_bytes = self.analysis_owned_bytes(db, &run.project_id, &record.work_order)?;
        record.bind_run(request, run, &order_bytes)?;
        Ok(record)
    }
    pub(super) fn analysis_check_completed(
        &self,
        db: &Connection,
        request: &AnalysisRequest,
        run: &AnalysisRun,
    ) -> Result<()> {
        let RunState::Completed {
            execution,
            evidence,
        } = &run.state
        else {
            return Err("ANALYSIS_RUN_NOT_COMPLETED".into());
        };
        let plan = self.analysis_check_execution(db, request, run, execution)?;
        let result: AnalysisEvidence =
            self.analysis_json(db, &run.project_id, evidence, "analysis_result_evidence")?;
        result.bind_completed(request, run)?;
        let input: gendesign_analysis::multicase::HexStudy =
            self.analysis_json(db, &run.project_id, &request.input, "analysis_input")?;
        let mut common_supervision = None;
        for (index, case) in result.cases.iter().enumerate() {
            let wrapper: SupervisedCase = self.analysis_json(
                db,
                &run.project_id,
                &case.numerical_receipt,
                "analysis_numerical_receipt",
            )?;
            wrapper.bind_case(request, run, case)?;
            if common_supervision
                .as_ref()
                .is_some_and(|h| h != &wrapper.supervision.digest)
            {
                return Err("ANALYSIS_SUPERVISION_MISMATCH".into());
            }
            common_supervision = Some(wrapper.supervision.digest.clone());
            let supervision: SupervisionReceipt = self.analysis_json(
                db,
                &run.project_id,
                &wrapper.supervision,
                "analysis_supervision_receipt",
            )?;
            supervision.bind_execution(&plan, execution)?;
            let output: AnalysisWorkerOutput = self.analysis_json(
                db,
                &run.project_id,
                &supervision.output,
                "analysis_worker_output",
            )?;
            if output.schema_version != 1
                || output.work_order_sha256 != plan.work_order.digest
                || output.run_id != run.run_id
                || output.generation != run.generation
                || output.request_sha256 != run.request_sha256
                || output.cases.len() != result.cases.len()
                || output.cases[index].name != case.case_name
            {
                return Err("ANALYSIS_OUTPUT_BINDING_INVALID".into());
            }
            let original: Value = self.analysis_json(
                db,
                &run.project_id,
                &wrapper.verification,
                "analysis_numerical_receipt",
            )?;
            if original["schema_version"] != 1
                || original["run_id"] != run.run_id
                || original["generation"] != run.generation
                || original["request_sha256"] != run.request_sha256
                || original["work_order_sha256"] != plan.work_order.digest
                || original["case_name"] != case.case_name
                || original["mesh_sha256"] != request.mesh_sha256
                || original["analysis_admitted"] != false
                || original["qualification"] != "numerical_consistency_only"
            {
                return Err("ANALYSIS_VERIFICATION_RECEIPT_INVALID".into());
            }
            let ordering = digest(&gendesign_analysis::field_output::ordering_bytes()?);
            for (name, count, quantity, expected) in [
                (
                    "displacement",
                    input.mesh.nodes_m.len(),
                    "displacement",
                    Some(&case.displacement),
                ),
                ("reaction", input.mesh.nodes_m.len(), "reaction", None),
                (
                    "strain",
                    input.mesh.cells.len() * 8,
                    "strain",
                    Some(&case.strain),
                ),
                (
                    "stress",
                    input.mesh.cells.len() * 8,
                    "stress",
                    Some(&case.stress),
                ),
            ] {
                let artifact: Artifact =
                    serde_json::from_value(original["fields"][name].clone()).map_err(err)?;
                if let Some(expected) = expected
                    && canonical(expected)? != canonical(&artifact)?
                {
                    return Err("ANALYSIS_FIELD_EVIDENCE_MISMATCH".into());
                }
                let field: gendesign_contracts::field::FieldManifest = self.analysis_json(
                    db,
                    &run.project_id,
                    &artifact,
                    &format!("analysis_{name}_manifest"),
                )?;
                field.validate()?;
                if field.mesh_sha256 != request.mesh_sha256
                    || field.ordering_sha256 != ordering
                    || field.case_id != case.case_name
                    || field.record_count != count as u64
                    || serde_json::to_value(&field.quantity).map_err(err)? != quantity
                {
                    return Err("ANALYSIS_FIELD_EVIDENCE_MISMATCH".into());
                }
                for (i, chunk) in field.chunks.iter().enumerate() {
                    let a = Artifact {
                        digest: chunk.sha256.clone(),
                        bytes: chunk.bytes,
                        role: "analysis_field_chunk".into(),
                        media_type: "application/octet-stream".into(),
                    };
                    field.verify_chunk(i, &self.analysis_owned_bytes(db, &run.project_id, &a)?)?;
                }
            }
            let summary: Artifact =
                serde_json::from_value(original["summary"].clone()).map_err(err)?;
            let _: Value =
                self.analysis_json(db, &run.project_id, &summary, "analysis_numerical_summary")?;
            let child_bytes = self.store.read(&output.cases[index].manifest_sha256)?;
            let child = Artifact {
                digest: output.cases[index].manifest_sha256.clone(),
                bytes: child_bytes.len() as u64,
                role: "analysis_case_manifest".into(),
                media_type: "application/json".into(),
            };
            let _: gendesign_contracts::analysis_contract::AnalysisCaseManifest =
                self.analysis_json(db, &run.project_id, &child, "analysis_case_manifest")?;
        }
        Ok(())
    }
}
