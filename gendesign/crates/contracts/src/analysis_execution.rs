//! Portable numerical execution records. Binding checks do not grant engineering admission.
use crate::analysis_contract::{
    AnalysisRequest, AnalysisRun, AnalysisWorkOrder, CaseEvidence, parse_artifact,
};
use crate::{Artifact, canonical, worker_observation};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisLimits {
    pub virtual_bytes: u64,
    pub cpu_seconds: u64,
    pub file_bytes: u64,
    pub wall_ms: u64,
}
impl Default for AnalysisLimits {
    fn default() -> Self {
        Self {
            virtual_bytes: 2 * 1024 * 1024 * 1024,
            cpu_seconds: 120,
            file_bytes: 64 * 1024 * 1024,
            wall_ms: 300000,
        }
    }
}
impl AnalysisLimits {
    pub fn validate(&self) -> Result<(), String> {
        if !(64 * 1024 * 1024..=64 * 1024 * 1024 * 1024).contains(&self.virtual_bytes)
            || !(1..=86400).contains(&self.cpu_seconds)
            || !(1..=4 * 1024 * 1024 * 1024).contains(&self.file_bytes)
            || !(1..=86400000).contains(&self.wall_ms)
        {
            return Err("ANALYSIS_RESOURCE_LIMIT_INVALID".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExecutionRecord {
    pub schema_version: u32,
    pub project_id: String,
    pub run_id: String,
    pub generation: u64,
    pub request_sha256: String,
    pub work_order: Artifact,
    pub worker_observation: Value,
    pub limits: AnalysisLimits,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SupervisionReceipt {
    pub schema_version: u32,
    pub run_id: String,
    pub generation: u64,
    pub execution: Artifact,
    pub output: Artifact,
    pub pid: u32,
    pub observed_worker_sha256: String,
    #[schemars(with = "crate::resource_observation::LimitObservation")]
    pub observed_limits: Value,
    pub exit_code: i32,
    pub started_at_ms: u64,
    pub finished_at_ms: u64,
}

#[cfg(test)]
#[path = "analysis_execution_tests.rs"]
mod tests;
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SupervisedCase {
    pub schema_version: u32,
    pub run_id: String,
    pub generation: u64,
    pub request_sha256: String,
    pub case_name: String,
    pub mesh_sha256: String,
    pub verification: Artifact,
    pub supervision: Artifact,
}

impl ExecutionRecord {
    /// Bind the sealed-image observation and work order to this exact run.
    /// The observation is local and unauthenticated; this is not source attestation.
    pub fn bind_run(
        &self,
        request: &AnalysisRequest,
        run: &AnalysisRun,
        work_order_bytes: &[u8],
    ) -> Result<(), String> {
        request.validate()?;
        run.validate()?;
        self.limits.validate()?;
        worker_observation::validate(&self.worker_observation)?;
        let order: AnalysisWorkOrder =
            parse_artifact(&self.work_order, work_order_bytes, "analysis_work_order")?;
        order.bind_request(request)?;
        let execution = match &run.state {
            crate::analysis_contract::RunState::Running { execution }
            | crate::analysis_contract::RunState::Completed { execution, .. } => execution,
            _ => return Err("ANALYSIS_EXECUTION_BINDING_INVALID".into()),
        };
        let _: Self = parse_artifact(execution, &canonical(self)?, "analysis_execution_record")?;
        if self.schema_version != 1
            || self.project_id != run.project_id
            || self.run_id != run.run_id
            || self.generation != run.generation
            || self.request_sha256 != run.request_sha256
            || run.project_id != request.project_id
            || run.study_id != request.study_id
            || run.request_sha256 != crate::digest(&canonical(request)?)
            || order.run_id != run.run_id
            || order.generation != run.generation
            || self.worker_observation["status"] != "sealed_elf_snapshot"
            || !self.worker_observation["launcher"].is_object()
        {
            return Err("ANALYSIS_EXECUTION_BINDING_INVALID".into());
        }
        Ok(())
    }
}

impl SupervisionReceipt {
    /// Check a recorded successful exit and the point-in-time process sample.
    /// This does not authenticate a bundle or reobserve a historical process.
    pub fn bind_execution(
        &self,
        plan: &ExecutionRecord,
        execution: &Artifact,
    ) -> Result<(), String> {
        plan.limits.validate()?;
        let _: ExecutionRecord =
            parse_artifact(execution, &canonical(plan)?, "analysis_execution_record")?;
        worker_observation::validate(&plan.worker_observation)?;
        let limits: crate::resource_observation::LimitObservation =
            serde_json::from_value(self.observed_limits.clone()).map_err(|e| e.to_string())?;
        if self.schema_version != 1
            || self.run_id != plan.run_id
            || self.generation != plan.generation
            || canonical(&self.execution)? != canonical(execution)?
            || self.pid == 0
            || self.exit_code != 0
            || self.finished_at_ms < self.started_at_ms
            || self.observed_worker_sha256
                != plan.worker_observation["sha256"]
                    .as_str()
                    .ok_or("ANALYSIS_EXECUTION_BINDING_INVALID")?
            || limits.status != "requested_limits_observed_at_sample"
            || limits.sampled_at_ms < self.started_at_ms
            || limits.sampled_at_ms > self.finished_at_ms
            || !limits.meets(
                Some(plan.limits.cpu_seconds),
                Some(plan.limits.file_bytes),
                Some(plan.limits.virtual_bytes),
            )
        {
            return Err("ANALYSIS_SUPERVISION_BINDING_INVALID".into());
        }
        // Validate the output descriptor without accepting its contents here.
        if self.output.role != "analysis_worker_output"
            || self.output.media_type != "application/json"
            || self.output.bytes == 0
            || self.output.bytes > crate::MAX_ARTIFACT as u64
            || !crate::valid_digest(&self.output.digest)
        {
            return Err("ANALYSIS_OUTPUT_BINDING_INVALID".into());
        }
        Ok(())
    }
}

impl SupervisedCase {
    /// Bind a version-2 wrapper; the referenced fields still require verification.
    pub fn bind_case(
        &self,
        request: &AnalysisRequest,
        run: &AnalysisRun,
        case: &CaseEvidence,
    ) -> Result<(), String> {
        if self.schema_version != 2
            || self.run_id != run.run_id
            || self.generation != run.generation
            || self.request_sha256 != run.request_sha256
            || self.case_name != case.case_name
            || self.mesh_sha256 != request.mesh_sha256
        {
            return Err("ANALYSIS_SUPERVISED_CASE_BINDING_INVALID".into());
        }
        let _: Self = parse_artifact(
            &case.numerical_receipt,
            &canonical(self)?,
            "analysis_numerical_receipt",
        )?;
        for (a, role) in [
            (&self.verification, "analysis_numerical_receipt"),
            (&self.supervision, "analysis_supervision_receipt"),
        ] {
            if a.role != role
                || a.media_type != "application/json"
                || a.bytes == 0
                || a.bytes > crate::MAX_ARTIFACT as u64
                || !crate::valid_digest(&a.digest)
            {
                return Err("ANALYSIS_SUPERVISED_CASE_BINDING_INVALID".into());
            }
        }
        Ok(())
    }
}
