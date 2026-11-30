//! Explicit optional research mesh policy; never an engineering admission.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResearchMeshScreenPolicy {
    pub schema_version: u32,
    /// Explicit caller-chosen near-node tolerance in metres.
    pub near_node_tolerance_m: f64,
    /// Require the mesh to be a complete axis-aligned rectilinear partition.
    /// Omitted in older policies; false preserves their behavior.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub require_rectilinear_partition: bool,
    /// Require the bounded sufficient individual-cell injectivity screen.
    /// This does not establish orientation, cell contacts or CAD fidelity.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub require_cell_injectivity: bool,
}
impl ResearchMeshScreenPolicy {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1
            || !self.near_node_tolerance_m.is_finite()
            || self.near_node_tolerance_m <= 0.0
        {
            return Err("RESEARCH_MESH_POLICY_INVALID".into());
        }
        Ok(())
    }
}

/// An absent field is allowed; explicit null is refused to avoid silent policy removal.
pub fn deserialize_present<'de, D>(
    deserializer: D,
) -> Result<Option<ResearchMeshScreenPolicy>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    ResearchMeshScreenPolicy::deserialize(deserializer).map(Some)
}
