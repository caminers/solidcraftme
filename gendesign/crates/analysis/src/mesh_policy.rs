//! Optional, non-admitting research mesh policy.
use crate::fem::HexMesh;
use gendesign_contracts::research_mesh_policy::ResearchMeshScreenPolicy;

/// Enforce the declared local mesh checks; unsupported/inconclusive checks fail closed.
pub fn enforce(mesh: &HexMesh, policy: &ResearchMeshScreenPolicy) -> Result<(), String> {
    policy.validate()?;
    #[cfg(feature = "exact-jacobian")]
    {
        if policy.require_rectilinear_partition {
            crate::rectilinear::inspect(mesh)
                .map_err(|_| "RESEARCH_MESH_POLICY_RECTILINEAR_FAILED")?;
        }
        let topology = crate::mesh_topology::inspect(mesh)?;
        if !topology.combinatorial_checks_passed || topology.exact_coincident_extra_nodes != 0 {
            return Err("RESEARCH_MESH_POLICY_TOPOLOGY_FAILED".into());
        }
        let near = crate::near_nodes::inspect(mesh, policy.near_node_tolerance_m)?;
        if near.exact_pairs != 0 || near.nonzero_pairs_within_tolerance != 0 {
            return Err("RESEARCH_MESH_POLICY_NEAR_NODES_FOUND".into());
        }
        if policy.require_cell_injectivity {
            let cells = crate::exact_cell_p_matrix::inspect(mesh)?;
            if cells.inconclusive_cells != 0 {
                return Err("RESEARCH_MESH_POLICY_CELL_INJECTIVITY_INCONCLUSIVE".into());
            }
        }
        let jac = crate::exact_jacobian::inspect(mesh)?;
        if jac.inconclusive_cells != 0 {
            return Err("RESEARCH_MESH_POLICY_JACOBIAN_INCONCLUSIVE".into());
        }
        Ok(())
    }
    #[cfg(not(feature = "exact-jacobian"))]
    {
        let _ = mesh;
        Err("RESEARCH_MESH_POLICY_FEATURE_DISABLED".into())
    }
}

/// Check an explicit captured 3MF payload against the frozen digest and mesh.
/// This checks a tessellation, not exact CAD or material applicability.
pub fn enforce_captured_cuboid(
    mesh: &HexMesh,
    guard: &gendesign_contracts::research_cuboid_guard::CapturedCuboidGuard,
    expected_surface: &str,
) -> Result<(), String> {
    if guard.schema_version != 1
        || guard.object_id == 0
        || guard.surface_bytes.is_empty()
        || guard.surface_bytes.len() > gendesign_contracts::MAX_ARTIFACT
        || !gendesign_contracts::valid_digest(expected_surface)
        || gendesign_contracts::digest(&guard.surface_bytes) != expected_surface
    {
        return Err("RESEARCH_CUBOID_GUARD_IDENTITY_INVALID".into());
    }
    crate::rectilinear::match_cuboid_surface(mesh, &guard.surface_bytes, guard.object_id)
        .map_err(|_| "RESEARCH_CUBOID_GUARD_MISMATCH")?;
    Ok(())
}

#[cfg(all(test, feature = "exact-jacobian"))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn requested_cell_injectivity_policy_is_checked_and_preserves_legacy_json() {
        let cube = [
            [0., 0., 0.],
            [1., 0., 0.],
            [1., 1., 0.],
            [0., 1., 0.],
            [0., 0., 1.],
            [1., 0., 1.],
            [1., 1., 1.],
            [0., 1., 1.],
        ];
        let mut mesh = HexMesh {
            nodes_m: cube.to_vec(),
            cells: vec![[0, 1, 2, 3, 4, 5, 6, 7]],
        };
        let legacy: ResearchMeshScreenPolicy =
            serde_json::from_str(r#"{"schema_version":1,"near_node_tolerance_m":1e-9}"#).unwrap();
        assert!(!legacy.require_cell_injectivity);
        assert!(
            serde_json::to_value(&legacy)
                .unwrap()
                .get("require_cell_injectivity")
                .is_none()
        );
        let required: ResearchMeshScreenPolicy = serde_json::from_str(
            r#"{"schema_version":1,"near_node_tolerance_m":1e-9,"require_cell_injectivity":true}"#,
        )
        .unwrap();
        assert!(enforce(&mesh, &required).is_ok());
        // Strong affine shear is injective but the fast monotonicity screen is
        // inconclusive; the P-matrix fallback must pass it.
        for p in &mut mesh.nodes_m {
            p[0] += 3.0 * p[2];
        }
        assert_eq!(
            crate::exact_cell_injectivity::inspect(&mesh)
                .unwrap()
                .inconclusive_cells,
            1
        );
        assert!(enforce(&mesh, &required).is_ok());
        mesh.nodes_m = cube.to_vec();
        for p in &mut mesh.nodes_m {
            p[2] *= 2.0 - 3.0 * p[0];
        }
        assert_eq!(
            enforce(&mesh, &required).unwrap_err(),
            "RESEARCH_MESH_POLICY_CELL_INJECTIVITY_INCONCLUSIVE"
        );
        assert!(serde_json::from_str::<ResearchMeshScreenPolicy>(
            r#"{"schema_version":1,"near_node_tolerance_m":1e-9,"require_cell_injectivity":null}"#).is_err());
    }
    #[test]
    fn rectilinear_policy_refuses_warped_mesh_without_changing_legacy_policy() {
        let mut mesh = HexMesh {
            nodes_m: vec![
                [0., 0., 0.],
                [1., 0., 0.],
                [1., 1., 0.],
                [0., 1., 0.],
                [0., 0., 1.],
                [1., 0., 1.],
                [1., 1., 1.],
                [0., 1., 1.],
            ],
            cells: vec![[0, 1, 2, 3, 4, 5, 6, 7]],
        };
        let legacy: ResearchMeshScreenPolicy =
            serde_json::from_str(r#"{"schema_version":1,"near_node_tolerance_m":1e-9}"#).unwrap();
        let strict: ResearchMeshScreenPolicy = serde_json::from_str(
            r#"{"schema_version":1,"near_node_tolerance_m":1e-9,"require_rectilinear_partition":true}"#).unwrap();
        assert!(enforce(&mesh, &strict).is_ok());
        // Affine shear preserves positive Jacobian and topology but isn't rectilinear.
        for point in &mut mesh.nodes_m {
            point[0] += point[2] * 0.25;
        }
        assert!(enforce(&mesh, &legacy).is_ok());
        assert_eq!(
            enforce(&mesh, &strict).unwrap_err(),
            "RESEARCH_MESH_POLICY_RECTILINEAR_FAILED"
        );
        assert!(serde_json::from_str::<ResearchMeshScreenPolicy>(
            r#"{"schema_version":1,"near_node_tolerance_m":1e-9,"require_rectilinear_partition":null}"#).is_err());
    }
}
