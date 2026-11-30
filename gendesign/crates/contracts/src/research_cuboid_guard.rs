//! Opt-in frozen tessellation bytes for a research cuboid mesh consistency check.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapturedCuboidGuard {
    pub schema_version: u32,
    pub object_id: u64,
    /// Require replayable load and support evidence for every case.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub require_complete_boundary_replay: bool,
    /// Exact captured 3MF bytes; their digest must match the frozen surface identity.
    pub surface_bytes: Vec<u8>,
}

/// Omission is supported; explicit null must not silently remove a guard.
pub fn deserialize_present<'de, D>(deserializer: D) -> Result<Option<CapturedCuboidGuard>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    CapturedCuboidGuard::deserialize(deserializer).map(Some)
}
