//! Research-only sequencing of independent explicit Hex8 load cases.
//!
//! This does not transfer CAD faces, qualify geometry or publish worker output.
//! A caller must stage all results and publish them atomically only after the
//! entire run succeeds. The callback can have observed earlier results if a
//! later solve or callback fails; it must not treat them as a complete study.
use crate::OrthotropicElastic;
use crate::fem::{Constraint, ElasticCase, ElasticSolution, HexMesh, NodalForce, solve_block};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NamedHexCase {
    pub name: String,
    pub constraints: Vec<Constraint>,
    pub forces: Vec<NodalForce>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HexStudy {
    pub schema_version: u32,
    pub mesh: HexMesh,
    pub material: OrthotropicElastic,
    pub cases: Vec<NamedHexCase>,
}

impl HexStudy {
    /// Checks case identity before the first solve or callback. Numerical and
    /// mesh validation remains the responsibility of each individual solve.
    pub fn validate_identity(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err("MULTICASE_SCHEMA_UNSUPPORTED".into());
        }
        if self.cases.is_empty() || self.cases.len() > 64 {
            return Err("MULTICASE_COUNT_INVALID".into());
        }
        let mut names = BTreeSet::new();
        for case in &self.cases {
            if case.name.trim() != case.name
                || case.name.is_empty()
                || case.name.len() > 128
                || case.name.chars().any(char::is_control)
                || !names.insert(&case.name)
            {
                return Err("MULTICASE_NAME_INVALID_OR_DUPLICATE".into());
            }
        }
        Ok(())
    }
}

/// Solve each case independently in input order; no loads are combined.
/// This is a sequential research prototype: it reassembles the matrix for
/// each case and does not implement cancellation, checkpointing or publication.
pub fn solve_each(
    study: &HexStudy,
    mut visit: impl FnMut(&str, &ElasticSolution) -> Result<(), String>,
) -> Result<(), String> {
    study.validate_identity()?;
    for case in &study.cases {
        let input = ElasticCase {
            mesh: study.mesh.clone(),
            material: study.material.clone(),
            constraints: case.constraints.clone(),
            forces: case.forces.clone(),
        };
        let result = solve_block(&input)
            .map_err(|e| format!("MULTICASE_SOLVE_FAILED [{}]: {e}", case.name))?;
        visit(&case.name, &result)
            .map_err(|e| format!("MULTICASE_VISITOR_FAILED [{}]: {e}", case.name))?;
    }
    Ok(())
}
