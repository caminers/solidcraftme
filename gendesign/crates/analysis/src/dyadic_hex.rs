//! Conforming uniform 3D refinement and exact source-reference rounding bounds.
//! Shared nodes are identified by sparse base-node interpolation weights, not
//! floating-point coordinate welding. Does not grant engineering admission.
use crate::{
    exact_cell_injectivity::BITS,
    fem::HexMesh,
    global_median::{self, ExactBound, ORDERS, ReferenceCone, adjugate, bound, det, sub},
    median_hex::MedianHexConstruction,
    mesh_topology,
};
use num_bigint::{BigInt, Sign};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
const MAX_CELLS: usize = 120_000;
const MAX_NODES: usize = 135_000;
const FACES: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];
const PLANES: [(usize, u8); 6] = [(2, 0), (2, 1), (1, 0), (0, 1), (1, 1), (0, 0)];
type Key = Vec<(usize, u32)>;
type Point = [BigInt; 3];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CellSource {
    pub base_cell: usize,
    pub origin: [u8; 3],
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BoundaryFace {
    pub cell: usize,
    pub local_face: usize,
    pub base_cell: usize,
    pub base_local_face: usize,
}
#[derive(Clone, Debug, Serialize)]
pub struct Refinement {
    pub schema_version: u32,
    pub level: u8,
    pub divisions: u8,
    pub weight_denominator: u32,
    pub mesh: HexMesh,
    pub node_weights: Vec<Key>,
    pub cell_sources: Vec<CellSource>,
    pub boundary: Vec<BoundaryFace>,
}
#[derive(Clone, Debug, Serialize)]
pub struct RefinementReport {
    pub schema_version: u32,
    pub base_mesh_sha256: String,
    pub mesh_sha256: String,
    pub level: u8,
    pub cells: usize,
    pub nodes: usize,
    pub base_cell_displacement_lipschitz_bounds: Vec<ExactBound>,
    pub maximum_displacement_lipschitz_bound: ExactBound,
    pub maximum_node_error_squared_m2: ExactBound,
    pub global_map_injectivity_certified: bool,
    pub analysis_admitted: bool,
    pub qualification: &'static str,
}
fn abs(n: BigInt) -> BigInt {
    if n.sign() == Sign::Minus { -n } else { n }
}
fn parameters(level: u8, base_cells: usize) -> Result<(u8, u32, usize), String> {
    if !(1..=3).contains(&level) {
        return Err("DYADIC_HEX_LEVEL_UNSUPPORTED".into());
    }
    let div = 1_u8 << level;
    let denominator = u32::from(div).pow(3);
    let cells = base_cells
        .checked_mul(denominator as usize)
        .filter(|n| *n > 0 && *n <= MAX_CELLS)
        .ok_or("DYADIC_HEX_CELL_LIMIT")?;
    Ok((div, denominator, cells))
}
fn key(cell: &[usize; 8], at: [u8; 3], div: u8) -> Key {
    let mut out = Vec::new();
    for (node, bits) in cell.iter().zip(BITS) {
        let weight = (0..3)
            .map(|j| u32::from(if bits[j] == 0 { div - at[j] } else { at[j] }))
            .product();
        if weight != 0 {
            out.push((*node, weight));
        }
    }
    out.sort_unstable();
    out
}
fn base_exterior(base: &MedianHexConstruction) -> BTreeSet<(usize, usize)> {
    let mut faces: BTreeMap<[usize; 4], Vec<(usize, usize)>> = BTreeMap::new();
    for (ci, cell) in base.mesh.cells.iter().enumerate() {
        for (lf, face) in FACES.iter().enumerate() {
            let mut ids = face.map(|j| cell[j]);
            ids.sort_unstable();
            faces.entry(ids).or_default().push((ci, lf));
        }
    }
    faces
        .values()
        .filter(|v| v.len() == 1)
        .map(|v| v[0])
        .collect()
}
fn boundary_for(
    sources: &[CellSource],
    div: u8,
    exterior: &BTreeSet<(usize, usize)>,
) -> Vec<BoundaryFace> {
    let mut out = Vec::new();
    for (ci, source) in sources.iter().enumerate() {
        for (lf, (axis, side)) in PLANES.iter().enumerate() {
            if exterior.contains(&(source.base_cell, lf))
                && if *side == 0 {
                    source.origin[*axis] == 0
                } else {
                    source.origin[*axis] + 1 == div
                }
            {
                out.push(BoundaryFace {
                    cell: ci,
                    local_face: lf,
                    base_cell: source.base_cell,
                    base_local_face: lf,
                });
            }
        }
    }
    out
}

pub fn construct(base: &MedianHexConstruction, level: u8) -> Result<Refinement, String> {
    let (div, denominator, count) = parameters(level, base.mesh.cells.len())?;
    if base.mesh.nodes_m.is_empty()
        || base.mesh.nodes_m.len() > 20_000
        || base
            .mesh
            .cells
            .iter()
            .any(|c| c.iter().any(|i| *i >= base.mesh.nodes_m.len()))
    {
        return Err("DYADIC_HEX_BASE_CONNECTIVITY_INVALID".into());
    }
    let mut keys = BTreeSet::new();
    for cell in &base.mesh.cells {
        for i in 0..=div {
            for j in 0..=div {
                for k in 0..=div {
                    keys.insert(key(cell, [i, j, k], div));
                    if keys.len() > MAX_NODES {
                        return Err("DYADIC_HEX_NODE_LIMIT".into());
                    }
                }
            }
        }
    }
    let mut node_weights = Vec::new();
    for i in 0..base.mesh.nodes_m.len() {
        let key = vec![(i, denominator)];
        if !keys.remove(&key) {
            return Err("DYADIC_HEX_UNUSED_BASE_NODE".into());
        }
        node_weights.push(key);
    }
    node_weights.extend(keys);
    let index: BTreeMap<_, _> = node_weights
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, k)| (k, i))
        .collect();
    let nodes_m = node_weights
        .iter()
        .map(|weights| {
            let anchor = base.mesh.nodes_m[weights[0].0];
            std::array::from_fn(|j| {
                anchor[j]
                    + weights
                        .iter()
                        .map(|(i, w)| f64::from(*w) * (base.mesh.nodes_m[*i][j] - anchor[j]))
                        .sum::<f64>()
                        / f64::from(denominator)
            })
        })
        .collect();
    let mut cells = Vec::with_capacity(count);
    let mut sources = Vec::with_capacity(count);
    for (ci, cell) in base.mesh.cells.iter().enumerate() {
        for i in 0..div {
            for j in 0..div {
                for k in 0..div {
                    let origin = [i, j, k];
                    let mut ids = [0; 8];
                    for (n, bits) in BITS.iter().enumerate() {
                        let at = std::array::from_fn(|a| origin[a] + bits[a]);
                        ids[n] = *index
                            .get(&key(cell, at, div))
                            .ok_or("DYADIC_HEX_NODE_KEY_MISSING")?;
                    }
                    cells.push(ids);
                    sources.push(CellSource {
                        base_cell: ci,
                        origin,
                    });
                }
            }
        }
    }
    let boundary = boundary_for(&sources, div, &base_exterior(base));
    Ok(Refinement {
        schema_version: 1,
        level,
        divisions: div,
        weight_denominator: denominator,
        mesh: HexMesh { nodes_m, cells },
        node_weights,
        cell_sources: sources,
        boundary,
    })
}

/// Checks complete uniform lineage and exact global displacement bounds relative
/// to the ORIGINAL convex median partition. Refined reference leaves need not
/// themselves be convex: their displacement is first bounded on the cube grid.
pub fn inspect(
    reference: &ReferenceCone,
    base: &MedianHexConstruction,
    fine: &Refinement,
) -> Result<RefinementReport, String> {
    global_median::inspect(reference, base)?;
    let (div, denominator, count) = parameters(fine.level, base.mesh.cells.len())?;
    if fine.schema_version != 1
        || fine.divisions != div
        || fine.weight_denominator != denominator
        || fine.mesh.cells.len() != count
        || fine.cell_sources.len() != count
        || fine.node_weights.len() != fine.mesh.nodes_m.len()
        || fine.mesh.nodes_m.len() > MAX_NODES
        || fine.mesh.nodes_m.len() < base.mesh.nodes_m.len()
    {
        return Err("DYADIC_HEX_SCHEMA_OR_COUNT_INVALID".into());
    }
    let topology = mesh_topology::inspect(&fine.mesh)?;
    if !topology.combinatorial_checks_passed || topology.exact_coincident_extra_nodes != 0 {
        return Err("DYADIC_HEX_TOPOLOGY_INVALID".into());
    }
    let lattice = global_median::lattice_points(reference, &fine.mesh.nodes_m, denominator)?;
    let mut ideal_base = Vec::new();
    for ids in &base.node_sources {
        let n = BigInt::from(ids.len());
        let p: Point = std::array::from_fn(|j| {
            ids.iter().map(|i| &lattice.parent[*i][j]).sum::<BigInt>() / &n
        });
        ideal_base.push(p);
    }
    let mut keys = BTreeSet::new();
    let mut delta = Vec::new();
    let mut max_error = BigInt::from(0);
    for (i, weights) in fine.node_weights.iter().enumerate() {
        if weights.is_empty()
            || weights.len() > 8
            || weights
                .iter()
                .any(|(n, w)| *n >= ideal_base.len() || *w == 0 || *w > denominator)
            || weights.windows(2).any(|w| w[0].0 >= w[1].0)
            || weights.iter().map(|(_, w)| *w).sum::<u32>() != denominator
            || !keys.insert(weights.clone())
            || i < base.mesh.nodes_m.len() && weights != &vec![(i, denominator)]
        {
            return Err("DYADIC_HEX_NODE_LINEAGE_INVALID".into());
        }
        let sums: Point =
            std::array::from_fn(|j| weights.iter().map(|(n, w)| &ideal_base[*n][j] * *w).sum());
        if sums.iter().any(|n| n % denominator != BigInt::from(0)) {
            return Err("DYADIC_HEX_LATTICE_INEXACT".into());
        }
        let ideal = sums.map(|n| n / denominator);
        let d = sub(&lattice.actual[i], &ideal);
        let squared: BigInt = d.iter().map(|x| x * x).sum();
        max_error = max_error.max(squared);
        delta.push(d);
    }
    let mut inverse = Vec::new();
    for source in &base.cell_sources {
        let tet = reference.cells[source.tetrahedron];
        let order = ORDERS
            .iter()
            .find(|order| tet[order[0]] == source.corner_node)
            .ok_or("DYADIC_HEX_BASE_CORNER_INVALID")?
            .map(|i| tet[i]);
        let a: [Point; 3] = std::array::from_fn(|i| {
            std::array::from_fn(|j| &lattice.parent[order[j + 1]][i] - &lattice.parent[order[0]][i])
        });
        let d = det(&a);
        if d.sign() != Sign::Plus {
            return Err("DYADIC_HEX_BASE_ORIENTATION_INVALID".into());
        }
        let adj = adjugate(&a);
        let n = adj
            .iter()
            .map(|r| r.iter().cloned().map(abs).sum::<BigInt>())
            .max()
            .ok_or("DYADIC_HEX_EMPTY_MATRIX")?;
        inverse.push((n, d));
    }
    let mut used = BTreeSet::new();
    let mut base_l = vec![BigInt::from(0); base.mesh.cells.len()];
    let mut index = 0;
    for (ci, base_cell) in base.mesh.cells.iter().enumerate() {
        for i in 0..div {
            for j in 0..div {
                for k in 0..div {
                    let origin = [i, j, k];
                    let cell = fine.mesh.cells[index];
                    if fine.cell_sources[index]
                        != (CellSource {
                            base_cell: ci,
                            origin,
                        })
                        || cell.iter().any(|n| *n >= delta.len())
                    {
                        return Err("DYADIC_HEX_CELL_LINEAGE_INVALID".into());
                    }
                    for (n, bits) in BITS.iter().enumerate() {
                        let at = std::array::from_fn(|a| origin[a] + bits[a]);
                        if fine.node_weights[cell[n]] != key(base_cell, at, div) {
                            return Err("DYADIC_HEX_CELL_NODE_WEIGHTS_MISMATCH".into());
                        }
                    }
                    used.extend(cell);
                    let mut l = BigInt::from(0);
                    for row in [0, 1, 2] {
                        let mut sum = BigInt::from(0);
                        for axis in 0..3 {
                            let mut maximum = BigInt::from(0);
                            for (lo, bits) in BITS.iter().enumerate().filter(|(_, b)| b[axis] == 0)
                            {
                                let mut high = *bits;
                                high[axis] = 1;
                                let hi = BITS
                                    .iter()
                                    .position(|b| *b == high)
                                    .ok_or("DYADIC_HEX_CUBE_EDGE_INVALID")?;
                                maximum =
                                    maximum.max(abs(&delta[cell[hi]][row] - &delta[cell[lo]][row]));
                            }
                            sum += maximum;
                        }
                        l = l.max(sum);
                    }
                    base_l[ci] = base_l[ci].clone().max(l);
                    index += 1;
                }
            }
        }
    }
    if used.len() != delta.len()
        || fine.boundary != boundary_for(&fine.cell_sources, div, &base_exterior(base))
    {
        return Err("DYADIC_HEX_BOUNDARY_OR_NODE_USE_INVALID".into());
    }
    let mut bounds = Vec::new();
    let (mut max_n, mut max_d) = (BigInt::from(0), BigInt::from(1));
    for (l, (inv_n, d)) in base_l.into_iter().zip(inverse) {
        let n: BigInt = l * 12 * u32::from(div) * inv_n;
        if &n * 2 > d {
            return Err("DYADIC_HEX_GLOBAL_ROUNDING_BOUND_EXCEEDED".into());
        }
        if &n * &max_d > &max_n * &d {
            max_n = n.clone();
            max_d = d.clone();
        }
        bounds.push(bound(n, d));
    }
    Ok(RefinementReport {
        schema_version: 1,
        base_mesh_sha256: gendesign_contracts::digest(
            &serde_json::to_vec(&base.mesh).map_err(|e| e.to_string())?,
        ),
        mesh_sha256: gendesign_contracts::digest(
            &serde_json::to_vec(&fine.mesh).map_err(|e| e.to_string())?,
        ),
        level: fine.level,
        cells: count,
        nodes: fine.mesh.nodes_m.len(),
        base_cell_displacement_lipschitz_bounds: bounds,
        maximum_displacement_lipschitz_bound: bound(max_n, max_d),
        maximum_node_error_squared_m2: bound(max_error, &lattice.scale * &lattice.scale),
        global_map_injectivity_certified: true,
        analysis_admitted: false,
        qualification: "uniform_cube_grid_displacement_then_original_median_inverse_lipschitz_v1",
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn base() -> crate::native_prism::NativePrismMesh {
        let r = gendesign_contracts::analysis_contract::parse_revision(include_bytes!(
            "../testdata/native-prism/revision.json"
        ))
        .unwrap();
        crate::native_prism::build(
            &r,
            include_bytes!("../testdata/native-prism/source.json"),
            include_bytes!("../testdata/native-prism/face-map.json"),
        )
        .unwrap()
    }
    fn edge_max(mesh: &HexMesh) -> f64 {
        mesh.cells
            .iter()
            .flat_map(|cell| {
                BITS.iter().enumerate().flat_map(move |(i, bits)| {
                    (0..3).filter(|a| bits[*a] == 0).map(move |axis| {
                        let mut high = *bits;
                        high[axis] = 1;
                        let j = BITS.iter().position(|b| *b == high).unwrap();
                        (0..3)
                            .map(|a| (mesh.nodes_m[cell[i]][a] - mesh.nodes_m[cell[j]][a]).powi(2))
                            .sum::<f64>()
                            .sqrt()
                    })
                })
            })
            .fold(0.0, f64::max)
    }
    #[test]
    fn uniform_refinement_reduces_interior_edges_and_preserves_conformity() {
        let b = base();
        let h = edge_max(&b.construction.mesh);
        for level in [1, 2] {
            let f = construct(&b.construction, level).unwrap();
            let r = inspect(&b.reference, &b.construction, &f).unwrap();
            assert_eq!(f.mesh.cells.len(), 32 * 8_usize.pow(u32::from(level)));
            assert_eq!(
                f.boundary.len(),
                b.construction.boundary.len() * 4_usize.pow(u32::from(level))
            );
            assert!(edge_max(&f.mesh) <= h / f64::from(1_u8 << level) + 1e-15);
            assert!(r.global_map_injectivity_certified && !r.analysis_admitted);
        }
    }
    #[test]
    fn altered_weights_cells_boundary_and_excessive_rounding_refused() {
        let b = base();
        let original = construct(&b.construction, 1).unwrap();
        let mut f = original.clone();
        f.node_weights[0][0].1 -= 1;
        assert!(inspect(&b.reference, &b.construction, &f).is_err());
        let mut f = original.clone();
        f.cell_sources[0].origin[0] = 1;
        assert!(inspect(&b.reference, &b.construction, &f).is_err());
        let mut f = original.clone();
        f.boundary.pop();
        assert!(inspect(&b.reference, &b.construction, &f).is_err());
        let mut f = original;
        f.mesh.nodes_m[0][0] += 1.;
        assert_eq!(
            inspect(&b.reference, &b.construction, &f).err().unwrap(),
            "DYADIC_HEX_GLOBAL_ROUNDING_BOUND_EXCEEDED"
        );
    }
    #[test]
    fn unsupported_level_and_resource_exhaustion_refused() {
        assert!(parameters(0, 32).is_err());
        assert!(parameters(4, 32).is_err());
        assert!(parameters(3, 1008).is_err());
        assert!(parameters(3, 112).is_ok());
    }
}
