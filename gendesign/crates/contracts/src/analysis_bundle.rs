//! Historical numerical bundle index. Hash consistency does not authenticate its origin.
use crate::{Artifact, Revision};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BundleKind {
    NumericalVerificationBundle,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnalysisBundle {
    pub schema_version: u32,
    pub kind: BundleKind,
    pub project_id: String,
    pub run_id: String,
    pub request: Artifact,
    pub revision: Revision,
    /// All immutable records in order, ending in the exact completed head.
    pub history: Vec<Artifact>,
    /// Complete, sorted, unique blob closure; digest to exact byte length.
    pub blobs: BTreeMap<String, u64>,
}
