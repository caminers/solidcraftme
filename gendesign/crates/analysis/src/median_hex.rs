//! Bounded median tetrahedron-to-Hex8 construction with explicit ancestry.
//!
//! This does not qualify the parent tetrahedral partition or its native source.
//! Local cell and combinatorial checks do not establish global mesh admission.
use crate::{
    exact_cell_p_matrix::{self, CellPMatrixReport},
    exact_jacobian::{self, ExactJacobianReport},
    fem::HexMesh,
    mesh_topology::{self, MeshTopologyReport},
    tetra::TetraMesh,
};
use num_bigint::{BigInt, Sign};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const MAX_TETRAHEDRA: usize = 2_500;
const MAX_NODES: usize = 20_000;
const MAX_COORDINATE_M: f64 = 1e6;
const MAX_EXPONENT_SPAN: i32 = 256;
const MIN_NORMALIZED_PARENT_DETERMINANT: f64 = 1e-10;
const TET_FACES: [[usize; 3]; 4] = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
const HEX_FACES: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];
// Every ordering is a positive permutation of the original parent tetrahedron.
const CORNER_ORDERS: [[usize; 4]; 4] = [[0, 1, 2, 3], [1, 2, 0, 3], [2, 0, 1, 3], [3, 1, 0, 2]];
const SUBSETS: [&[usize]; 8] = [
    &[0],
    &[0, 1],
    &[0, 1, 2],
    &[0, 2],
    &[0, 3],
    &[0, 1, 3],
    &[0, 1, 2, 3],
    &[0, 2, 3],
];

#[derive(Clone, Debug, Serialize)]
pub struct MedianCellSource {
    pub tetrahedron: usize,
    pub corner_node: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct MedianBoundaryFace {
    pub cell: usize,
    pub local_face: usize,
    /// Outward-oriented original parent triangle; never an invented CAD face ID.
    pub parent_face: [usize; 3],
    pub tetrahedron: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct MedianHexConstruction {
    pub schema_version: u32,
    /// Canonical parsed parent mesh, not the original source-file byte digest.
    pub parent_mesh_sha256: String,
    pub mesh: HexMesh,
    /// Each output node is the mean of these original parent vertex IDs.
    pub node_sources: Vec<Vec<usize>>,
    pub cell_sources: Vec<MedianCellSource>,
    pub boundary: Vec<MedianBoundaryFace>,
    pub jacobian: ExactJacobianReport,
    pub cell_injectivity: CellPMatrixReport,
    pub topology: MeshTopologyReport,
    pub analysis_admitted: bool,
    pub qualification: &'static str,
}

type ParentFaces = BTreeMap<[usize; 3], Vec<(usize, [usize; 3])>>;
type HexFaceOccurrences = BTreeMap<[usize; 4], Vec<(usize, usize, [usize; 4])>>;

fn sorted<const N: usize>(mut value: [usize; N]) -> [usize; N] {
    value.sort_unstable();
    value
}

fn opposite<const N: usize>(a: &[usize; N], b: &[usize; N]) -> bool {
    (0..N).any(|start| (0..N).all(|i| a[i] == b[(start + N - i) % N]))
}

fn determinant(a: &[BigInt; 3], b: &[BigInt; 3], c: &[BigInt; 3]) -> BigInt {
    &a[0] * (&b[1] * &c[2] - &b[2] * &c[1]) - &a[1] * (&b[0] * &c[2] - &b[2] * &c[0])
        + &a[2] * (&b[0] * &c[1] - &b[1] * &c[0])
}

pub(crate) fn integer_points(nodes: &[[f64; 3]]) -> Result<Vec<[BigInt; 3]>, String> {
    let mut parts = Vec::with_capacity(nodes.len());
    let (mut low, mut high) = (i32::MAX, i32::MIN);
    let mut positions = BTreeSet::new();
    for point in nodes {
        if point
            .iter()
            .any(|x| !x.is_finite() || x.abs() > MAX_COORDINATE_M)
        {
            return Err("MEDIAN_HEX_COORDINATE_INVALID".into());
        }
        if !positions.insert(point.map(|x| (x + 0.0).to_bits())) {
            return Err("MEDIAN_HEX_COINCIDENT_PARENT_NODES".into());
        }
        let mut components = [(0, 0); 3];
        for axis in 0..3 {
            components[axis] = exact_jacobian::components(point[axis])?;
            if components[axis].0 != 0 {
                low = low.min(components[axis].1);
                high = high.max(components[axis].1);
            }
        }
        parts.push(components);
    }
    if low == i32::MAX || high - low > MAX_EXPONENT_SPAN {
        return Err("MEDIAN_HEX_EXPONENT_SPAN_UNSUPPORTED".into());
    }
    Ok(parts
        .into_iter()
        .map(|point| {
            std::array::from_fn(|axis| {
                let (mantissa, exponent) = point[axis];
                if mantissa == 0 {
                    BigInt::from(0)
                } else {
                    BigInt::from(mantissa) << ((exponent - low) as usize)
                }
            })
        })
        .collect())
}

fn parent_faces(parent: &TetraMesh) -> Result<ParentFaces, String> {
    let points = integer_points(&parent.nodes_m)?;
    let mut used = BTreeSet::<usize>::new();
    let mut cells = BTreeSet::new();
    let mut faces: ParentFaces = BTreeMap::new();
    for (index, cell) in parent.cells.iter().enumerate() {
        let key = sorted(*cell);
        if key[3] >= points.len() || key.windows(2).any(|x| x[0] == x[1]) {
            return Err("MEDIAN_HEX_PARENT_CONNECTIVITY_INVALID".into());
        }
        if !cells.insert(key) {
            return Err("MEDIAN_HEX_DUPLICATE_PARENT_CELL".into());
        }
        used.extend(cell.iter().copied());
        let edges: [[BigInt; 3]; 3] = std::array::from_fn(|i| {
            std::array::from_fn(|axis| &points[cell[i + 1]][axis] - &points[cell[0]][axis])
        });
        if determinant(&edges[0], &edges[1], &edges[2]).sign() != Sign::Plus {
            return Err("MEDIAN_HEX_PARENT_NONPOSITIVE_ORIENTATION".into());
        }
        let float_edges: [[f64; 3]; 3] = std::array::from_fn(|i| {
            std::array::from_fn(|axis| {
                parent.nodes_m[cell[i + 1]][axis] - parent.nodes_m[cell[0]][axis]
            })
        });
        let scale = float_edges
            .iter()
            .flatten()
            .fold(0.0_f64, |a, b| a.max(b.abs()));
        if !scale.is_finite() || scale == 0.0 {
            return Err("MEDIAN_HEX_PARENT_CONDITION_UNSUPPORTED".into());
        }
        let [a, b, c] = float_edges.map(|e| e.map(|x| x / scale));
        let normalized = a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
            + a[2] * (b[0] * c[1] - b[1] * c[0]);
        if !normalized.is_finite() || normalized <= MIN_NORMALIZED_PARENT_DETERMINANT {
            return Err("MEDIAN_HEX_PARENT_CONDITION_UNSUPPORTED".into());
        }
        for local in TET_FACES {
            let face = local.map(|i| cell[i]);
            let owners = faces.entry(sorted(face)).or_default();
            owners.push((index, face));
            if owners.len() > 2 {
                return Err("MEDIAN_HEX_NONMANIFOLD_PARENT_FACE".into());
            }
        }
    }
    if used.len() != parent.nodes_m.len() {
        return Err("MEDIAN_HEX_UNUSED_PARENT_NODES".into());
    }
    let mut adjacency = vec![Vec::new(); parent.cells.len()];
    for owners in faces.values() {
        if owners.len() == 2 {
            if !opposite(&owners[0].1, &owners[1].1) {
                return Err("MEDIAN_HEX_PARENT_FACE_ORIENTATION_INVALID".into());
            }
            adjacency[owners[0].0].push(owners[1].0);
            adjacency[owners[1].0].push(owners[0].0);
        }
    }
    let mut visited = BTreeSet::new();
    let mut pending = vec![0];
    while let Some(index) = pending.pop() {
        if visited.insert(index) {
            pending.extend(adjacency[index].iter().copied());
        }
    }
    if visited.len() != parent.cells.len() {
        return Err("MEDIAN_HEX_DISCONNECTED_PARENT".into());
    }
    Ok(faces)
}

/// Construct four median Hex8 cells per positive tetrahedron, with shared nodes
/// keyed by original vertex subsets. Does not select/qualify a tetrahedral mesher.
pub fn construct(parent: &TetraMesh) -> Result<MedianHexConstruction, String> {
    if parent.nodes_m.len() < 4
        || parent.nodes_m.len() > MAX_NODES
        || parent.cells.is_empty()
        || parent.cells.len() > MAX_TETRAHEDRA
    {
        return Err("MEDIAN_HEX_INPUT_LIMIT".into());
    }
    let faces = parent_faces(parent)?;
    let mut keys = BTreeSet::new();
    let mut child_keys = Vec::with_capacity(4 * parent.cells.len());
    let mut cell_sources = Vec::with_capacity(4 * parent.cells.len());
    for (index, cell) in parent.cells.iter().enumerate() {
        for order in CORNER_ORDERS {
            let order = order.map(|i| cell[i]);
            let child: [Vec<usize>; 8] = std::array::from_fn(|i| {
                let mut key: Vec<_> = SUBSETS[i].iter().map(|j| order[*j]).collect();
                key.sort_unstable();
                key
            });
            keys.extend(child.iter().cloned());
            child_keys.push(child);
            cell_sources.push(MedianCellSource {
                tetrahedron: index,
                corner_node: order[0],
            });
        }
    }
    if keys.len() > MAX_NODES {
        return Err("MEDIAN_HEX_OUTPUT_NODE_LIMIT".into());
    }
    let mut node_sources: Vec<Vec<usize>> = (0..parent.nodes_m.len()).map(|i| vec![i]).collect();
    node_sources.extend(keys.into_iter().filter(|key| key.len() > 1));
    let indices: BTreeMap<_, _> = node_sources
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, key)| (key, i))
        .collect();
    let nodes_m: Vec<[f64; 3]> = node_sources
        .iter()
        .map(|key| {
            let origin = parent.nodes_m[key[0]];
            std::array::from_fn(|axis| {
                origin[axis]
                    + key
                        .iter()
                        .map(|i| parent.nodes_m[*i][axis] - origin[axis])
                        .sum::<f64>()
                        / key.len() as f64
            })
        })
        .collect();
    let mut cells = Vec::with_capacity(child_keys.len());
    for child in child_keys {
        let mut cell = [0; 8];
        for i in 0..8 {
            cell[i] = *indices
                .get(&child[i])
                .ok_or("MEDIAN_HEX_NODE_LOOKUP_FAILED")?;
        }
        cells.push(cell);
    }
    let mesh = HexMesh { nodes_m, cells };
    let topology = mesh_topology::inspect(&mesh)?;
    if !topology.combinatorial_checks_passed || topology.exact_coincident_extra_nodes != 0 {
        return Err("MEDIAN_HEX_OUTPUT_TOPOLOGY_FAILED".into());
    }
    let jacobian = exact_jacobian::inspect(&mesh)?;
    if jacobian.inconclusive_cells != 0 {
        return Err("MEDIAN_HEX_OUTPUT_JACOBIAN_INCONCLUSIVE".into());
    }
    let cell_injectivity = exact_cell_p_matrix::inspect(&mesh)?;
    if cell_injectivity.inconclusive_cells != 0 {
        return Err("MEDIAN_HEX_OUTPUT_CELL_INJECTIVITY_INCONCLUSIVE".into());
    }
    let mut occurrences = HexFaceOccurrences::new();
    for (index, cell) in mesh.cells.iter().enumerate() {
        for (local, indices) in HEX_FACES.iter().enumerate() {
            let face = indices.map(|i| cell[i]);
            occurrences
                .entry(sorted(face))
                .or_default()
                .push((index, local, face));
        }
    }
    let mut boundary = Vec::new();
    let mut parent_counts = BTreeMap::new();
    for owners in occurrences.values() {
        if owners.len() != 1 {
            continue;
        }
        let (cell, local_face, nodes) = owners[0];
        let ancestors: BTreeSet<_> = nodes
            .iter()
            .flat_map(|i| node_sources[*i].iter().copied())
            .collect();
        let triangle: [usize; 3] = ancestors
            .into_iter()
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| "MEDIAN_HEX_UNRESOLVED_EXTERIOR_FACE")?;
        let parent_owners = faces
            .get(&triangle)
            .ok_or("MEDIAN_HEX_PARENT_BOUNDARY_MISSING")?;
        if parent_owners.len() != 1 || cell_sources[cell].tetrahedron != parent_owners[0].0 {
            return Err("MEDIAN_HEX_PARENT_BOUNDARY_AMBIGUOUS".into());
        }
        *parent_counts.entry(triangle).or_insert(0usize) += 1;
        boundary.push(MedianBoundaryFace {
            cell,
            local_face,
            parent_face: parent_owners[0].1,
            tetrahedron: parent_owners[0].0,
        });
    }
    if faces
        .iter()
        .filter(|(_, owners)| owners.len() == 1)
        .any(|(key, _)| parent_counts.get(key) != Some(&3))
    {
        return Err("MEDIAN_HEX_BOUNDARY_PARTITION_INCOMPLETE".into());
    }
    Ok(MedianHexConstruction {
        schema_version: 1,
        parent_mesh_sha256: gendesign_contracts::digest(&gendesign_contracts::canonical(parent)?),
        mesh,
        node_sources,
        cell_sources,
        boundary,
        jacobian,
        cell_injectivity,
        topology,
        analysis_admitted: false,
        qualification: "local_binary64_cells_and_combinatorial_partition_only",
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn tetrahedron() -> TetraMesh {
        TetraMesh {
            nodes_m: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            cells: vec![[0, 1, 2, 3]],
        }
    }

    #[test]
    fn median_partition_preserves_ancestry_boundary_and_affine_patch() {
        let result = construct(&tetrahedron()).unwrap();
        assert_eq!(result.mesh.cells.len(), 4);
        assert_eq!(result.mesh.nodes_m.len(), 15);
        assert_eq!(result.boundary.len(), 12);
        assert_eq!(result.topology.two_owner_faces, 6);
        assert_eq!(result.jacobian.strictly_positive_cells, 4);
        assert_eq!(result.cell_injectivity.inconclusive_cells, 0);
        assert!(!result.analysis_admitted);
        let affine = |p: [f64; 3]| [1e-4 * p[0] + 2e-5 * p[1], -3e-5 * p[1], 4e-5 * p[2]];
        let mut constraints = Vec::new();
        for (i, sources) in result.node_sources.iter().enumerate() {
            if sources.len() < 4 {
                for axis in 0..3 {
                    constraints.push(crate::fem::Constraint {
                        node: i,
                        axis,
                        displacement_m: affine(result.mesh.nodes_m[i])[axis],
                    });
                }
            }
        }
        let case = crate::fem::ElasticCase {
            mesh: result.mesh,
            material: crate::OrthotropicElastic {
                young_moduli_pa: [2e9; 3],
                shear_moduli_pa: [8e8; 3],
                poisson_ratios: [0.25; 3],
                material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            },
            constraints,
            forces: vec![],
        };
        let solution = crate::fem::solve(&case).unwrap();
        for (p, u) in case.mesh.nodes_m.iter().zip(&solution.displacement_m) {
            for (expected, actual) in affine(*p).into_iter().zip(u) {
                assert!((expected - actual).abs() < 1e-12);
            }
        }
        for field in &solution.fields {
            for (a, b) in field
                .strain
                .into_iter()
                .zip([1e-4, -3e-5, 4e-5, 2e-5, 0., 0.])
            {
                assert!((a - b).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn neighboring_tetrahedra_share_exactly_the_same_interface_nodes() {
        let mut mesh = tetrahedron();
        mesh.nodes_m.push([0., 0., -1.]);
        mesh.cells.push([0, 2, 1, 4]);
        let result = construct(&mesh).unwrap();
        assert_eq!(result.mesh.cells.len(), 8);
        assert_eq!(result.boundary.len(), 18);
        assert!(result.topology.combinatorial_checks_passed);
        let bytes = serde_json::to_vec(&result).unwrap();
        assert_eq!(
            bytes,
            serde_json::to_vec(&construct(&mesh).unwrap()).unwrap()
        );
        for translation in [[10., -5., 3.], [0., 0., 0.]] {
            let mut moved = mesh.clone();
            for p in &mut moved.nodes_m {
                *p = [
                    2. * p[0] + 0.25 * p[2] + translation[0],
                    p[1] + translation[1],
                    3. * p[2] + translation[2],
                ];
            }
            assert!(construct(&moved).is_ok());
        }
    }

    #[test]
    fn malformed_or_unresolved_parent_partitions_are_refused() {
        let mut bad = tetrahedron();
        bad.cells[0].swap(1, 2);
        assert_eq!(
            construct(&bad).unwrap_err(),
            "MEDIAN_HEX_PARENT_NONPOSITIVE_ORIENTATION"
        );
        bad = tetrahedron();
        bad.cells[0][3] = 100;
        assert_eq!(
            construct(&bad).unwrap_err(),
            "MEDIAN_HEX_PARENT_CONNECTIVITY_INVALID"
        );
        bad = tetrahedron();
        bad.cells.push(bad.cells[0]);
        assert_eq!(
            construct(&bad).unwrap_err(),
            "MEDIAN_HEX_DUPLICATE_PARENT_CELL"
        );
        bad = tetrahedron();
        bad.nodes_m[3] = [0., 0., 0.];
        assert_eq!(
            construct(&bad).unwrap_err(),
            "MEDIAN_HEX_COINCIDENT_PARENT_NODES"
        );
        bad = tetrahedron();
        bad.nodes_m[3][2] = f64::NAN;
        assert_eq!(
            construct(&bad).unwrap_err(),
            "MEDIAN_HEX_COORDINATE_INVALID"
        );
        bad = tetrahedron();
        bad.nodes_m[3] = [0.25, 0.25, 0.];
        assert_eq!(
            construct(&bad).unwrap_err(),
            "MEDIAN_HEX_PARENT_NONPOSITIVE_ORIENTATION"
        );
        bad = tetrahedron();
        bad.nodes_m.push([2., 2., 2.]);
        assert_eq!(
            construct(&bad).unwrap_err(),
            "MEDIAN_HEX_UNUSED_PARENT_NODES"
        );
        bad = tetrahedron();
        let extra: Vec<_> = bad
            .nodes_m
            .iter()
            .map(|p| [p[0] + 4., p[1], p[2]])
            .collect();
        bad.nodes_m.extend(extra);
        bad.cells.push([4, 5, 6, 7]);
        assert_eq!(
            construct(&bad).unwrap_err(),
            "MEDIAN_HEX_DISCONNECTED_PARENT"
        );
    }
}
