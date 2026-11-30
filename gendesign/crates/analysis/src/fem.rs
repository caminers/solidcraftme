//! Experimental 3D trilinear hexahedral elastic solver.
//!
//! This is not yet exposed by the service. Input meshes and boundary mappings
//! require separate geometric qualification before engineering use.
use crate::{Matrix6, OrthotropicElastic};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HexMesh {
    /// Part-frame positions in metres.
    pub nodes_m: Vec<[f64; 3]>,
    /// Standard hex order: bottom 0,1,2,3 then top 4,5,6,7,
    /// traversing each face counter-clockwise from above.
    pub cells: Vec<[usize; 8]>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Constraint {
    pub node: usize,
    pub axis: usize,
    pub displacement_m: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NodalForce {
    pub node: usize,
    pub force_n: [f64; 3],
}
/// Accumulate contributions separately for every degree of freedom using
/// compensated summation. Call only after force indices and values are validated.
pub(crate) fn accumulate_forces(nodes: usize, loads: &[NodalForce]) -> Result<Vec<f64>, String> {
    let mut sums = vec![0.0_f64; nodes * 3];
    let mut corrections = vec![0.0_f64; nodes * 3];
    for load in loads {
        for axis in 0..3 {
            let index = 3 * load.node + axis;
            let value = load.force_n[axis];
            let old = sums[index];
            let next = old + value;
            corrections[index] += if old.abs() >= value.abs() {
                (old - next) + value
            } else {
                (value - next) + old
            };
            sums[index] = next;
        }
    }
    for (sum, correction) in sums.iter_mut().zip(corrections) {
        *sum += correction;
        if !sum.is_finite() {
            return Err("FORCE_ACCUMULATION_OVERFLOW".into());
        }
    }
    Ok(sums)
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ElasticCase {
    pub mesh: HexMesh,
    pub material: OrthotropicElastic,
    pub constraints: Vec<Constraint>,
    /// Nodal forces are an internal representation. Surface integration is
    /// required for application-supplied boundary loads.
    pub forces: Vec<NodalForce>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IntegrationPointField {
    pub cell: usize,
    pub natural_coordinates: [f64; 3],
    /// Engineering strain in [11,22,33,12,23,31] ordering.
    pub strain: [f64; 6],
    /// Stress in pascals in the same ordering.
    pub stress_pa: [f64; 6],
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ElasticSolution {
    pub displacement_m: Vec<[f64; 3]>,
    /// Reactions only on constrained DOFs, in newtons.
    pub reactions_n: Vec<[f64; 3]>,
    pub fields: Vec<IntegrationPointField>,
    pub free_relative_residual: f64,
    /// Sum of external force and support reaction, in N.
    pub force_imbalance_n: [f64; 3],
    /// Sum of moments of force and reaction about the part origin, in N m.
    pub moment_imbalance_nm: [f64; 3],
    pub strain_energy_j: f64,
    /// Final applied-force dot displacement, not time-integrated loading work.
    pub applied_work_j: f64,
    /// Final support-reaction dot prescribed displacement.
    pub constraint_work_j: f64,
    /// 2 * strain energy minus applied-force and constraint-force dot displacement.
    pub energy_balance_error_j: f64,
    pub iterations: usize,
}
const SIGNS: [[f64; 3]; 8] = [
    [-1., -1., -1.],
    [1., -1., -1.],
    [1., 1., -1.],
    [-1., 1., -1.],
    [-1., -1., 1.],
    [1., -1., 1.],
    [1., 1., 1.],
    [-1., 1., 1.],
];
const GAUSS: f64 = 0.5773502691896258;
const MAX_NODES: usize = 5000;
const MAX_CELLS: usize = 4000;
const MAX_ITERATIONS: usize = 20000;
const SOLVE_TOLERANCE: f64 = 1e-10;

/// Resource caps for the bounded block-sparse path. These only bound input size
/// and allocation; they do not change assembly, the solver or its tolerances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockLimits {
    pub nodes: usize,
    pub cells: usize,
    /// Maximum stored 3x3 blocks (full-row storage) in the assembled matrix.
    pub blocks: usize,
}
impl BlockLimits {
    /// Caps for every path that does not declare a raised native mesh method.
    pub const DEFAULT: Self = Self {
        nodes: 135_000,
        cells: 120_000,
        blocks: 5_000_000,
    };
    /// Caps for meshes recomputed by `swept_triangle_median_v1` only (octagon level 5:
    /// 589824 cells, 616737 nodes, 16165729 blocks). Not a qualification of the method.
    pub const SWEPT_V1: Self = Self {
        nodes: 640_000,
        cells: 600_000,
        blocks: 20_000_000,
    };
    /// Select caps from a declared native mesh method; unknown methods keep the defaults.
    pub fn for_native_method(method: &str) -> Self {
        if method == "swept_triangle_median_v1" {
            Self::SWEPT_V1
        } else {
            Self::DEFAULT
        }
    }
}

type BMatrix = [[f64; 24]; 6];
/// Positive Jacobian and engineering strain-displacement matrix.
#[allow(clippy::needless_range_loop)]
fn strain_matrix(
    mesh: &HexMesh,
    cell: &[usize; 8],
    xi: [f64; 3],
) -> Result<(BMatrix, f64), String> {
    let mut natural = [[0.0; 3]; 8];
    for a in 0..8 {
        for k in 0..3 {
            natural[a][k] = SIGNS[a][k]
                * (1.0 + SIGNS[a][(k + 1) % 3] * xi[(k + 1) % 3])
                * (1.0 + SIGNS[a][(k + 2) % 3] * xi[(k + 2) % 3])
                / 8.0;
        }
    }
    let mut jac = [[0.0; 3]; 3];
    for a in 0..8 {
        for i in 0..3 {
            for j in 0..3 {
                jac[i][j] += (mesh.nodes_m[cell[a]][i] - mesh.nodes_m[cell[0]][i]) * natural[a][j];
            }
        }
    }
    let det = jac[0][0] * (jac[1][1] * jac[2][2] - jac[1][2] * jac[2][1])
        - jac[0][1] * (jac[1][0] * jac[2][2] - jac[1][2] * jac[2][0])
        + jac[0][2] * (jac[1][0] * jac[2][1] - jac[1][1] * jac[2][0]);
    let size = jac
        .iter()
        .flatten()
        .fold(0.0_f64, |acc, x| acc.max(x.abs()));
    if !det.is_finite() || size == 0.0 || det <= 1e-12 * size.powi(3) {
        return Err("MESH_BAD_JACOBIAN".into());
    }
    let inv = [
        [
            (jac[1][1] * jac[2][2] - jac[1][2] * jac[2][1]) / det,
            (jac[0][2] * jac[2][1] - jac[0][1] * jac[2][2]) / det,
            (jac[0][1] * jac[1][2] - jac[0][2] * jac[1][1]) / det,
        ],
        [
            (jac[1][2] * jac[2][0] - jac[1][0] * jac[2][2]) / det,
            (jac[0][0] * jac[2][2] - jac[0][2] * jac[2][0]) / det,
            (jac[0][2] * jac[1][0] - jac[0][0] * jac[1][2]) / det,
        ],
        [
            (jac[1][0] * jac[2][1] - jac[1][1] * jac[2][0]) / det,
            (jac[0][1] * jac[2][0] - jac[0][0] * jac[2][1]) / det,
            (jac[0][0] * jac[1][1] - jac[0][1] * jac[1][0]) / det,
        ],
    ];
    let mut b = [[0.0; 24]; 6];
    for a in 0..8 {
        let mut g = [0.0; 3];
        for i in 0..3 {
            for j in 0..3 {
                g[i] += inv[j][i] * natural[a][j];
            }
        }
        b[0][3 * a] = g[0];
        b[1][3 * a + 1] = g[1];
        b[2][3 * a + 2] = g[2];
        b[3][3 * a] = g[1];
        b[3][3 * a + 1] = g[0];
        b[4][3 * a + 1] = g[2];
        b[4][3 * a + 2] = g[1];
        b[5][3 * a] = g[2];
        b[5][3 * a + 2] = g[0];
    }
    Ok((b, det))
}

#[allow(clippy::needless_range_loop)]
fn validate_mesh(
    mesh: &HexMesh,
    max_nodes: usize,
    max_cells: usize,
) -> Result<Vec<Vec<usize>>, String> {
    if mesh.nodes_m.len() < 8
        || mesh.nodes_m.len() > max_nodes
        || mesh.cells.is_empty()
        || mesh.cells.len() > max_cells
    {
        return Err("MESH_SIZE_UNSUPPORTED".into());
    }
    if mesh
        .nodes_m
        .iter()
        .flatten()
        .any(|x| !x.is_finite() || x.abs() > 1e6)
    {
        return Err("MESH_COORDINATE_INVALID".into());
    }
    // Distinct indices at exactly the same position can conceal cracks or
    // overlapping volumes even when the index-based topology is connected.
    // Normalize signed zero so geometric equality has the expected meaning.
    let mut positions = BTreeSet::new();
    for point in &mesh.nodes_m {
        let key = point.map(|x| if x == 0.0 { 0 } else { x.to_bits() });
        if !positions.insert(key) {
            return Err("MESH_COINCIDENT_NODES".into());
        }
    }
    let mut used = BTreeSet::new();
    let mut unique_cells = BTreeSet::new();
    let mut faces: BTreeMap<[usize; 4], Vec<usize>> = BTreeMap::new();
    const FACES: [[usize; 4]; 6] = [
        [0, 1, 2, 3],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    for (cell_index, cell) in mesh.cells.iter().enumerate() {
        let mut local = BTreeSet::new();
        for &node in cell {
            if node >= mesh.nodes_m.len() || !local.insert(node) {
                return Err("MESH_CONNECTIVITY_INVALID".into());
            }
            used.insert(node);
        }
        let mut cell_key = *cell;
        cell_key.sort_unstable();
        if !unique_cells.insert(cell_key) {
            return Err("MESH_DUPLICATE_CELL".into());
        }
        for face in FACES {
            let mut key = face.map(|i| cell[i]);
            key.sort_unstable();
            let owners = faces.entry(key).or_default();
            owners.push(cell_index);
            if owners.len() > 2 {
                return Err("MESH_NONMANIFOLD_FACE".into());
            }
        }
        // Corner and integration-point checks are necessary, but not a proof of
        // validity for every point of an arbitrarily warped trilinear element.
        for x in [-1.0, -GAUSS, GAUSS, 1.0] {
            for y in [-1.0, -GAUSS, GAUSS, 1.0] {
                for z in [-1.0, -GAUSS, GAUSS, 1.0] {
                    strain_matrix(mesh, cell, [x, y, z])?;
                }
            }
        }
    }
    if used.len() != mesh.nodes_m.len() {
        return Err("MESH_UNUSED_NODE".into());
    }
    // Face connectivity rules out pieces attached only at a vertex or edge,
    // which can introduce mechanisms that a global rigid-mode test misses.
    let mut neighbours = vec![Vec::new(); mesh.cells.len()];
    for owners in faces.values() {
        if owners.len() == 2 {
            neighbours[owners[0]].push(owners[1]);
            neighbours[owners[1]].push(owners[0]);
        }
    }
    let mut visited = BTreeSet::new();
    let mut todo = vec![0];
    while let Some(cell) = todo.pop() {
        if visited.insert(cell) {
            todo.extend(neighbours[cell].iter().copied());
        }
    }
    if visited.len() != mesh.cells.len() {
        return Err("MESH_NOT_FACE_CONNECTED".into());
    }
    // Verify six rigid modes are independently restrained for each connected component.
    let mut parents: Vec<usize> = (0..mesh.nodes_m.len()).collect();
    fn root(parents: &mut [usize], mut i: usize) -> usize {
        while parents[i] != i {
            let p = parents[i];
            parents[i] = parents[p];
            i = parents[i];
        }
        i
    }
    for cell in &mesh.cells {
        for &n in &cell[1..] {
            let a = root(&mut parents, cell[0]);
            let b = root(&mut parents, n);
            parents[a] = b;
        }
    }
    let mut components: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for n in 0..mesh.nodes_m.len() {
        let r = root(&mut parents, n);
        components.entry(r).or_default().push(n);
    }
    Ok(components.into_values().collect())
}

#[allow(clippy::needless_range_loop)]
fn validate_conditions(
    mesh: &HexMesh,
    components: &[Vec<usize>],
    constraints: &[Constraint],
    forces: &[NodalForce],
) -> Result<BTreeMap<usize, f64>, String> {
    let mut fixed = BTreeMap::new();
    for constraint in constraints {
        if constraint.node >= mesh.nodes_m.len()
            || constraint.axis >= 3
            || !constraint.displacement_m.is_finite()
        {
            return Err("CONSTRAINT_INVALID".into());
        }
        if fixed
            .insert(
                3 * constraint.node + constraint.axis,
                constraint.displacement_m,
            )
            .is_some()
        {
            return Err("CONSTRAINT_DUPLICATE".into());
        }
    }
    for force in forces {
        if force.node >= mesh.nodes_m.len()
            || force
                .force_n
                .iter()
                .any(|v| !v.is_finite() || v.abs() > 1e12)
        {
            return Err("FORCE_INVALID".into());
        }
    }
    for nodes in components.iter() {
        let mut center = [0.0; 3];
        for &n in nodes {
            for i in 0..3 {
                center[i] += mesh.nodes_m[n][i] / nodes.len() as f64;
            }
        }
        let mut extent = 0.0_f64;
        for &n in nodes {
            for i in 0..3 {
                extent = extent.max((mesh.nodes_m[n][i] - center[i]).abs());
            }
        }
        if extent == 0.0 {
            return Err("MESH_COMPONENT_DEGENERATE".into());
        }
        let mut gram = [[0.0; 6]; 6];
        for &n in nodes {
            let p = mesh.nodes_m[n].map(|x| x);
            let q = [
                (p[0] - center[0]) / extent,
                (p[1] - center[1]) / extent,
                (p[2] - center[2]) / extent,
            ];
            let modes = [
                [1., 0., 0., 0., q[2], -q[1]],
                [0., 1., 0., -q[2], 0., q[0]],
                [0., 0., 1., q[1], -q[0], 0.],
            ];
            for a in 0..3 {
                if fixed.contains_key(&(3 * n + a)) {
                    for i in 0..6 {
                        for j in 0..6 {
                            gram[i][j] += modes[a][i] * modes[a][j];
                        }
                    }
                }
            }
        }
        let mut l = [[0.0; 6]; 6];
        for i in 0..6 {
            for j in 0..=i {
                let mut v = gram[i][j];
                for k in 0..j {
                    v -= l[i][k] * l[j][k];
                }
                if i == j {
                    if v <= 1e-10 || !v.is_finite() {
                        return Err("CONSTRAINT_RIGID_MODE".into());
                    }
                    l[i][j] = v.sqrt();
                } else {
                    l[i][j] = v / l[j][j];
                }
            }
        }
    }
    Ok(fixed)
}

#[allow(clippy::needless_range_loop)]
fn assemble(mesh: &HexMesh, c: &Matrix6) -> Result<Vec<BTreeMap<usize, f64>>, String> {
    let mut rows = vec![BTreeMap::new(); mesh.nodes_m.len() * 3];
    for cell in &mesh.cells {
        for x in [-GAUSS, GAUSS] {
            for y in [-GAUSS, GAUSS] {
                for z in [-GAUSS, GAUSS] {
                    let (b, det) = strain_matrix(mesh, cell, [x, y, z])?;
                    let mut cb = [[0.0; 24]; 6];
                    for i in 0..6 {
                        for j in 0..24 {
                            for k in 0..6 {
                                cb[i][j] += c[i][k] * b[k][j];
                            }
                        }
                    }
                    for i in 0..24 {
                        let row = cell[i / 3] * 3 + i % 3;
                        for j in 0..24 {
                            let col = cell[j / 3] * 3 + j % 3;
                            let mut k = 0.0;
                            for a in 0..6 {
                                k += b[a][i] * cb[a][j];
                            }
                            *rows[row].entry(col).or_insert(0.0) += k * det;
                        }
                    }
                }
            }
        }
    }
    if rows.iter().flat_map(|r| r.values()).any(|v| !v.is_finite()) {
        return Err("ASSEMBLY_OVERFLOW".into());
    }
    Ok(rows)
}
fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
/// Scale before squaring so nonzero finite vectors cannot disappear solely
/// because their components squared underflow.
pub(crate) fn stable_l2(values: &[f64]) -> f64 {
    let mut scale = 0.0_f64;
    for value in values {
        if !value.is_finite() {
            return f64::NAN;
        }
        scale = scale.max(value.abs());
    }
    if scale == 0.0 {
        return 0.0;
    }
    scale
        * values
            .iter()
            .map(|v| (v / scale).powi(2))
            .sum::<f64>()
            .sqrt()
}
fn matvec(rows: &[BTreeMap<usize, f64>], v: &[f64]) -> Vec<f64> {
    rows.iter()
        .map(|row| row.iter().map(|(i, a)| a * v[*i]).sum())
        .collect()
}

/// Research-only 3x3 block-compressed stiffness, bounded before allocation.
struct BlockMatrix {
    offsets: Vec<usize>,
    columns: Vec<usize>,
    values: Vec<[f64; 9]>,
}
impl BlockMatrix {
    #[allow(clippy::needless_range_loop)]
    fn assemble(mesh: &HexMesh, c: &Matrix6, max_blocks: usize) -> Result<Self, String> {
        let n = mesh.nodes_m.len();
        let mut neighbours = vec![Vec::<usize>::new(); n];
        for cell in &mesh.cells {
            for &node in cell {
                neighbours[node].extend_from_slice(cell);
            }
        }
        let mut offsets = Vec::with_capacity(n + 1);
        offsets.push(0_usize);
        for row in &mut neighbours {
            row.sort_unstable();
            row.dedup();
            let next = offsets
                .last()
                .copied()
                .ok_or("ASSEMBLY_LIMIT")?
                .checked_add(row.len())
                .ok_or("ASSEMBLY_LIMIT")?;
            if next > max_blocks {
                return Err("ASSEMBLY_LIMIT".into());
            }
            offsets.push(next);
        }
        let columns: Vec<usize> = neighbours.into_iter().flatten().collect();
        let mut values = vec![[0.0; 9]; columns.len()];
        for cell in &mesh.cells {
            let mut local = [[0.0; 24]; 24];
            for x in [-GAUSS, GAUSS] {
                for y in [-GAUSS, GAUSS] {
                    for z in [-GAUSS, GAUSS] {
                        let (b, det) = strain_matrix(mesh, cell, [x, y, z])?;
                        let mut cb = [[0.0; 24]; 6];
                        for i in 0..6 {
                            for j in 0..24 {
                                for k in 0..6 {
                                    cb[i][j] += c[i][k] * b[k][j];
                                }
                            }
                        }
                        for i in 0..24 {
                            for j in 0..24 {
                                for a in 0..6 {
                                    local[i][j] += b[a][i] * cb[a][j] * det;
                                }
                            }
                        }
                    }
                }
            }
            for i in 0..8 {
                let row = cell[i];
                let start = offsets[row];
                let end = offsets[row + 1];
                for j in 0..8 {
                    let index = start
                        + columns[start..end]
                            .binary_search(&cell[j])
                            .map_err(|_| "ASSEMBLY_PATTERN")?;
                    for a in 0..3 {
                        for b in 0..3 {
                            values[index][3 * a + b] += local[3 * i + a][3 * j + b];
                        }
                    }
                }
            }
        }
        if values.iter().flatten().any(|v| !v.is_finite()) {
            return Err("ASSEMBLY_OVERFLOW".into());
        }
        Ok(Self {
            offsets,
            columns,
            values,
        })
    }
    fn multiply(&self, v: &[f64]) -> Vec<f64> {
        let mut result = vec![0.0; v.len()];
        for row in 0..self.offsets.len() - 1 {
            for k in self.offsets[row]..self.offsets[row + 1] {
                let col = self.columns[k];
                let a = &self.values[k];
                for i in 0..3 {
                    for j in 0..3 {
                        result[3 * row + i] += a[3 * i + j] * v[3 * col + j];
                    }
                }
            }
        }
        result
    }
    fn diagonal(&self, dof: usize) -> Option<f64> {
        let node = dof / 3;
        let start = self.offsets[node];
        let end = self.offsets[node + 1];
        let index = start + self.columns[start..end].binary_search(&node).ok()?;
        Some(self.values[index][4 * (dof % 3)])
    }
}
enum Stiffness {
    Map(Vec<BTreeMap<usize, f64>>),
    Block(BlockMatrix),
}
impl Stiffness {
    fn multiply(&self, v: &[f64]) -> Vec<f64> {
        match self {
            Self::Map(m) => matvec(m, v),
            Self::Block(m) => m.multiply(v),
        }
    }
    fn diagonal(&self, i: usize) -> Option<f64> {
        match self {
            Self::Map(m) => m[i].get(&i).copied(),
            Self::Block(m) => m.diagonal(i),
        }
    }
}
// Keep the importer and solver on the same mesh, support, and material rules.
fn validate_case(
    case: &ElasticCase,
    max_nodes: usize,
    max_cells: usize,
) -> Result<(BTreeMap<usize, f64>, Matrix6), String> {
    let components = validate_mesh(&case.mesh, max_nodes, max_cells)?;
    let fixed = validate_conditions(&case.mesh, &components, &case.constraints, &case.forces)?;
    // Index topology is necessary, but not a global geometric certificate.
    // The size gate above already enforced these caps, so they cannot loosen it.
    if !crate::mesh_topology::inspect_with_limits(&case.mesh, max_nodes, max_cells)?
        .combinatorial_checks_passed
    {
        return Err("MESH_TOPOLOGY_INVALID".into());
    }
    let stiffness = case.material.part_stiffness()?;
    Ok((fixed, stiffness))
}

/// Apply the block solver's bounded input checks without solving or admitting analysis.
/// This does not establish global mesh injectivity, CAD correspondence, or applicability.
pub fn validate_block_case(case: &ElasticCase) -> Result<(), String> {
    let limits = BlockLimits::DEFAULT;
    validate_case(case, limits.nodes, limits.cells)?;
    accumulate_forces(case.mesh.nodes_m.len(), &case.forces)?;
    Ok(())
}

/// Validate a shared-mesh multicase input without repeating the geometric scan.
/// Errors are associated with the first case whose validation encountered them.
/// This remains a research input screen and does not establish geometric qualification.
pub fn validate_block_study(study: &crate::multicase::HexStudy) -> Result<(), String> {
    validate_block_study_with(study, BlockLimits::DEFAULT)
}

/// As `validate_block_study`, with explicit caps selected by the caller from a
/// recomputed, declared native mesh method. Raised caps grant no qualification.
pub fn validate_block_study_with(
    study: &crate::multicase::HexStudy,
    limits: BlockLimits,
) -> Result<(), String> {
    study.validate_identity()?;
    let first = &study.cases[0].name;
    let annotate = |name: &str, error: String| format!("MULTICASE_CASE_INVALID [{name}]: {error}");
    let components =
        validate_mesh(&study.mesh, limits.nodes, limits.cells).map_err(|e| annotate(first, e))?;
    for (index, case) in study.cases.iter().enumerate() {
        validate_conditions(&study.mesh, &components, &case.constraints, &case.forces)
            .map_err(|e| annotate(&case.name, e))?;
        if index == 0 {
            if !crate::mesh_topology::inspect_with_limits(&study.mesh, limits.nodes, limits.cells)
                .map_err(|e| annotate(first, e))?
                .combinatorial_checks_passed
            {
                return Err(annotate(first, "MESH_TOPOLOGY_INVALID".into()));
            }
            study
                .material
                .part_stiffness()
                .map_err(|e| annotate(first, e))?;
        }
        accumulate_forces(study.mesh.nodes_m.len(), &case.forces)
            .map_err(|e| annotate(&case.name, e))?;
    }
    Ok(())
}

/// Assemble and solve a fully integrated Hex8 model by Jacobi-preconditioned CG.
/// This is a benchmark component. It is not yet admitted for captured CAD geometry.
#[allow(clippy::needless_range_loop)]
pub fn solve(case: &ElasticCase) -> Result<ElasticSolution, String> {
    solve_impl(case, None)
}

/// Experimental bounded block-sparse path. Not a qualified production backend.
pub fn solve_block(case: &ElasticCase) -> Result<ElasticSolution, String> {
    solve_impl(case, Some(BlockLimits::DEFAULT))
}

/// Block-sparse path with caller-selected caps; numerics are identical to `solve_block`.
pub fn solve_block_with(
    case: &ElasticCase,
    limits: BlockLimits,
) -> Result<ElasticSolution, String> {
    solve_impl(case, Some(limits))
}

#[allow(clippy::needless_range_loop)]
fn solve_impl(case: &ElasticCase, block: Option<BlockLimits>) -> Result<ElasticSolution, String> {
    let (max_nodes, max_cells) = if let Some(limits) = block {
        // Experimental path only; assembly has its own independent block cap.
        (limits.nodes, limits.cells)
    } else {
        (MAX_NODES, MAX_CELLS)
    };
    let (fixed, c) = validate_case(case, max_nodes, max_cells)?;
    let rows = if let Some(limits) = block {
        Stiffness::Block(BlockMatrix::assemble(&case.mesh, &c, limits.blocks)?)
    } else {
        Stiffness::Map(assemble(&case.mesh, &c)?)
    };
    let ndof = case.mesh.nodes_m.len() * 3;
    let forces = accumulate_forces(case.mesh.nodes_m.len(), &case.forces)?;
    let mut u = vec![0.0; ndof];
    for (&i, &v) in &fixed {
        u[i] = v;
    }
    let ku = rows.multiply(&u);
    let mut rhs = vec![0.0; ndof];
    for i in 0..ndof {
        if !fixed.contains_key(&i) {
            rhs[i] = forces[i] - ku[i];
        }
    }
    let norm = stable_l2(&rhs);
    if !norm.is_finite() {
        return Err("SOLVE_OVERFLOW".into());
    }
    let mut r = rhs.clone();
    let mut z = vec![0.0; ndof];
    let mut diag = vec![1.0; ndof];
    for i in 0..ndof {
        if !fixed.contains_key(&i) {
            diag[i] = rows.diagonal(i).ok_or("SOLVE_ZERO_DIAGONAL")?;
            if !diag[i].is_finite() || diag[i] <= 0.0 {
                return Err("SOLVE_BAD_DIAGONAL".into());
            }
            z[i] = r[i] / diag[i];
        }
    }
    let mut p = z.clone();
    let mut rz = dot(&r, &z);
    let mut iterations = 0;
    if norm > 0.0 {
        while stable_l2(&r) / norm > SOLVE_TOLERANCE {
            if iterations >= MAX_ITERATIONS {
                return Err("SOLVE_NONCONVERGED".into());
            }
            let mut ap = rows.multiply(&p);
            for &i in fixed.keys() {
                ap[i] = 0.0;
            }
            let pap = dot(&p, &ap);
            if !pap.is_finite() || pap <= 0.0 || !rz.is_finite() || rz <= 0.0 {
                return Err("SOLVE_BREAKDOWN".into());
            }
            let alpha = rz / pap;
            for i in 0..ndof {
                u[i] += alpha * p[i];
                r[i] -= alpha * ap[i];
                z[i] = r[i] / diag[i];
            }
            let next = dot(&r, &z);
            if !next.is_finite() {
                return Err("SOLVE_OVERFLOW".into());
            }
            if next <= 0.0 {
                if stable_l2(&r) / norm > SOLVE_TOLERANCE {
                    return Err("SOLVE_UNDERFLOW".into());
                }
                iterations += 1;
                break;
            }
            let beta = next / rz;
            for i in 0..ndof {
                p[i] = z[i] + beta * p[i];
            }
            rz = next;
            iterations += 1;
        }
    }
    let internal = rows.multiply(&u);
    let mut free_residual = 0.0_f64;
    let mut scale = 0.0_f64;
    for i in 0..ndof {
        if !fixed.contains_key(&i) {
            free_residual = free_residual.hypot(internal[i] - forces[i]);
            scale = scale.hypot(forces[i]).hypot(ku[i]);
        }
    }
    let relative = if scale > 0.0 {
        free_residual / scale
    } else if free_residual == 0.0 {
        0.0
    } else {
        return Err("SOLVE_RESIDUAL_ZERO_SCALE".into());
    };
    if !relative.is_finite() || relative > 1e-8 {
        return Err("SOLVE_RESIDUAL_FAILED".into());
    }
    let energy = 0.5 * dot(&u, &internal);
    let work = dot(&u, &forces);
    let mut displacement = vec![[0.0; 3]; case.mesh.nodes_m.len()];
    let mut reactions = displacement.clone();
    for i in 0..ndof {
        displacement[i / 3][i % 3] = u[i];
        if fixed.contains_key(&i) {
            reactions[i / 3][i % 3] = internal[i] - forces[i];
        }
    }
    crate::equilibrium::check(&case.mesh, &case.forces, &reactions)?;
    let constraint_work: f64 = displacement
        .iter()
        .zip(&reactions)
        .map(|(u, r)| u.iter().zip(r).map(|(x, f)| x * f).sum::<f64>())
        .sum();
    let energy_balance_error = 2.0 * energy - work - constraint_work;
    if !constraint_work.is_finite() || !energy_balance_error.is_finite() {
        return Err("SOLVE_OVERFLOW".into());
    }
    let mut force_imbalance = [0.0; 3];
    let mut moment_imbalance = [0.0; 3];
    for (node, p) in case.mesh.nodes_m.iter().enumerate() {
        let f =
            std::array::from_fn::<_, 3, _>(|axis| forces[3 * node + axis] + reactions[node][axis]);
        for axis in 0..3 {
            force_imbalance[axis] += f[axis];
        }
        moment_imbalance[0] += p[1] * f[2] - p[2] * f[1];
        moment_imbalance[1] += p[2] * f[0] - p[0] * f[2];
        moment_imbalance[2] += p[0] * f[1] - p[1] * f[0];
    }
    let mut fields = Vec::with_capacity(case.mesh.cells.len() * 8);
    for (cell_index, cell) in case.mesh.cells.iter().enumerate() {
        for x in [-GAUSS, GAUSS] {
            for y in [-GAUSS, GAUSS] {
                for z in [-GAUSS, GAUSS] {
                    let (b, _) = strain_matrix(&case.mesh, cell, [x, y, z])?;
                    let mut strain = [0.0; 6];
                    let mut stress = [0.0; 6];
                    for i in 0..6 {
                        for j in 0..24 {
                            strain[i] += b[i][j] * u[3 * cell[j / 3] + j % 3];
                        }
                    }
                    for i in 0..6 {
                        for j in 0..6 {
                            stress[i] += c[i][j] * strain[j];
                        }
                    }
                    fields.push(IntegrationPointField {
                        cell: cell_index,
                        natural_coordinates: [x, y, z],
                        strain,
                        stress_pa: stress,
                    });
                }
            }
        }
    }
    Ok(ElasticSolution {
        displacement_m: displacement,
        reactions_n: reactions,
        fields,
        free_relative_residual: relative,
        force_imbalance_n: force_imbalance,
        moment_imbalance_nm: moment_imbalance,
        strain_energy_j: energy,
        applied_work_j: work,
        constraint_work_j: constraint_work,
        energy_balance_error_j: energy_balance_error,
        iterations,
    })
}
