//! Source-aligned triangle-median quads swept through the native extrusion.
//! Exact source weights and global rounding bounds; no engineering admission.
use crate::{
    exact_cell_injectivity::BITS,
    fem::{BlockLimits, HexMesh},
    global_median::{self, ExactBound, adjugate, bound, det, sub},
    mesh_topology,
    native_prism::NativePrismMesh,
};
use num_bigint::{BigInt, Sign};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

// Method-specific caps shared with the block solver; other mesh methods keep
// their own smaller caps. Octagon level 5 has 589824 cells and 616737 nodes.
const MAX_CELLS: usize = BlockLimits::SWEPT_V1.cells;
const MAX_NODES: usize = BlockLimits::SWEPT_V1.nodes;
const FACES: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];
type Key = Vec<(usize, u32)>;
type Point = [BigInt; 3];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BaseCell {
    pub triangle: [usize; 3],
    pub corner: u8,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CellSource {
    pub base_cell: usize,
    pub origin: [u8; 3],
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BoundaryFace {
    pub cell: usize,
    pub local_face: usize,
    pub face_index: usize,
}
#[derive(Clone, Debug, Serialize)]
pub struct SweptMesh {
    pub schema_version: u32,
    pub level: u8,
    pub divisions: u8,
    pub weight_denominator: u32,
    pub mesh: HexMesh,
    pub base_cells: Vec<BaseCell>,
    pub node_weights: Vec<Key>,
    pub cell_sources: Vec<CellSource>,
    pub boundary: Vec<BoundaryFace>,
}
#[derive(Clone, Debug, Serialize)]
pub struct SweptReport {
    pub schema_version: u32,
    pub source_sha256: String,
    pub reference_sha256: String,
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
fn abs(x: BigInt) -> BigInt {
    if x.sign() == Sign::Minus { -x } else { x }
}
fn parameters(n: usize, level: u8) -> Result<(u8, u32, usize), String> {
    parameters_bounded(n, level, MAX_CELLS)
}
fn parameters_bounded(n: usize, level: u8, max_cells: usize) -> Result<(u8, u32, usize), String> {
    if !(3..=64).contains(&n) || level > 5 {
        return Err("SWEPT_HEX_DOMAIN_OR_LEVEL_UNSUPPORTED".into());
    }
    let d = 1_u8 << level;
    let count = 3 * (n - 2) * usize::from(d).pow(3);
    if count > max_cells {
        return Err("SWEPT_HEX_CELL_LIMIT".into());
    }
    Ok((d, 6 * u32::from(d).pow(3), count))
}
fn bases(n: usize) -> Vec<BaseCell> {
    (1..n - 1)
        .flat_map(|i| {
            (0..3).map(move |corner| BaseCell {
                triangle: [0, i, i + 1],
                corner,
            })
        })
        .collect()
}
fn order(cell: &BaseCell) -> [usize; 3] {
    let c = usize::from(cell.corner);
    [
        cell.triangle[c],
        cell.triangle[(c + 1) % 3],
        cell.triangle[(c + 2) % 3],
    ]
}
fn key(cell: &BaseCell, n: usize, at: [u8; 3], d: u8) -> Key {
    let [a, b, c] = order(cell);
    let subsets: [&[usize]; 4] = [&[a], &[a, b], &[a, b, c], &[a, c]];
    let mut weights = BTreeMap::new();
    for bits in BITS {
        let w: u32 = (0..3)
            .map(|j| u32::from(if bits[j] == 0 { d - at[j] } else { at[j] }))
            .product();
        if w == 0 {
            continue;
        }
        let q = match (bits[0], bits[1]) {
            (0, 0) => 0,
            (1, 0) => 1,
            (1, 1) => 2,
            _ => 3,
        };
        let subset = subsets[q];
        for node in subset {
            *weights.entry(*node + usize::from(bits[2]) * n).or_insert(0) +=
                w * (6 / subset.len() as u32);
        }
    }
    weights.into_iter().collect()
}
struct Domain {
    n: usize,
    bottom: usize,
    top: usize,
    sides: BTreeMap<[usize; 2], usize>,
}
fn domain(base: &NativePrismMesh) -> Result<Domain, String> {
    // The native adapter establishes source semantics and original exact hull.
    // Recheck geometry rather than trusting a stored pass flag.
    global_median::inspect(&base.reference, &base.construction)?;
    let len = base.reference.nodes_m_rational.len();
    if len < 7 || len % 2 != 1 || base.reference.interior_node != len - 1 {
        return Err("SWEPT_HEX_REFERENCE_LAYOUT_INVALID".into());
    }
    let n = (len - 1) / 2;
    parameters(n, 0)?;
    if base.native_faces.len() != n + 2 {
        return Err("SWEPT_HEX_NATIVE_FACES_INVALID".into());
    }
    let mut bottom = None;
    let mut top = None;
    let mut sides = BTreeMap::new();
    let mut tags = BTreeSet::new();
    for f in &base.native_faces {
        let set: BTreeSet<_> = f.vertices.iter().copied().collect();
        if !tags.insert(f.face_index) || set.len() != f.vertices.len() {
            return Err("SWEPT_HEX_NATIVE_FACE_DUPLICATE".into());
        }
        if set == (0..n).collect() {
            bottom = Some(f.face_index);
        } else if set == (n..2 * n).collect() {
            top = Some(f.face_index);
        } else {
            let edge = (0..n).find(|i| {
                set == [*i, (*i + 1) % n, *i + n, (*i + 1) % n + n]
                    .into_iter()
                    .collect()
            });
            let i = edge.ok_or("SWEPT_HEX_NATIVE_SIDE_INVALID")?;
            let mut pair = [i, (i + 1) % n];
            pair.sort_unstable();
            if sides.insert(pair, f.face_index).is_some() {
                return Err("SWEPT_HEX_NATIVE_SIDE_DUPLICATE".into());
            }
        }
    }
    if sides.len() != n {
        return Err("SWEPT_HEX_NATIVE_SIDES_INCOMPLETE".into());
    }
    Ok(Domain {
        n,
        bottom: bottom.ok_or("SWEPT_HEX_BOTTOM_MISSING")?,
        top: top.ok_or("SWEPT_HEX_TOP_MISSING")?,
        sides,
    })
}
fn boundary(
    sources: &[CellSource],
    bases: &[BaseCell],
    domain: &Domain,
    d: u8,
) -> Vec<BoundaryFace> {
    let mut out = Vec::new();
    for (ci, s) in sources.iter().enumerate() {
        let mut add = |local_face, face_index| {
            out.push(BoundaryFace {
                cell: ci,
                local_face,
                face_index,
            })
        };
        if s.origin[2] == 0 {
            add(0, domain.bottom);
        }
        if s.origin[2] + 1 == d {
            add(1, domain.top);
        }
        let [a, b, c] = order(&bases[s.base_cell]);
        for (axis, other, lf) in [(0, c, 5), (1, b, 2)] {
            let mut edge = [a, other];
            edge.sort_unstable();
            if s.origin[axis] == 0
                && let Some(tag) = domain.sides.get(&edge)
            {
                add(lf, *tag);
            }
        }
    }
    out
}
pub fn construct(base: &NativePrismMesh, level: u8) -> Result<SweptMesh, String> {
    construct_bounded(base, level, MAX_CELLS, MAX_NODES)
}
fn construct_bounded(
    base: &NativePrismMesh,
    level: u8,
    max_cells: usize,
    max_nodes: usize,
) -> Result<SweptMesh, String> {
    let dom = domain(base)?;
    let (d, den, count) = parameters_bounded(dom.n, level, max_cells)?;
    let base_cells = bases(dom.n);
    let mut keys = BTreeSet::new();
    for b in &base_cells {
        for i in 0..=d {
            for j in 0..=d {
                for k in 0..=d {
                    keys.insert(key(b, dom.n, [i, j, k], d));
                    if keys.len() > max_nodes {
                        return Err("SWEPT_HEX_NODE_LIMIT".into());
                    }
                }
            }
        }
    }
    let mut node_weights = Vec::new();
    for i in 0..2 * dom.n {
        let k = vec![(i, den)];
        if !keys.remove(&k) {
            return Err("SWEPT_HEX_NATIVE_NODE_UNUSED".into());
        }
        node_weights.push(k);
    }
    node_weights.extend(keys);
    let index: BTreeMap<_, _> = node_weights
        .iter()
        .cloned()
        .enumerate()
        .map(|(i, k)| (k, i))
        .collect();
    let parent = &base.construction.mesh.nodes_m;
    let nodes_m = node_weights
        .iter()
        .map(|weights| {
            let anchor = parent[weights[0].0];
            std::array::from_fn(|j| {
                anchor[j]
                    + weights
                        .iter()
                        .map(|(i, w)| f64::from(*w) * (parent[*i][j] - anchor[j]))
                        .sum::<f64>()
                        / f64::from(den)
            })
        })
        .collect();
    let mut cells = Vec::with_capacity(count);
    let mut sources = Vec::with_capacity(count);
    for (ci, b) in base_cells.iter().enumerate() {
        for i in 0..d {
            for j in 0..d {
                for k in 0..d {
                    let origin = [i, j, k];
                    let mut cell = [0; 8];
                    for (q, bits) in BITS.iter().enumerate() {
                        let at = std::array::from_fn(|a| origin[a] + bits[a]);
                        cell[q] = *index
                            .get(&key(b, dom.n, at, d))
                            .ok_or("SWEPT_HEX_NODE_MISSING")?;
                    }
                    cells.push(cell);
                    sources.push(CellSource {
                        base_cell: ci,
                        origin,
                    });
                }
            }
        }
    }
    let boundary = boundary(&sources, &base_cells, &dom, d);
    Ok(SweptMesh {
        schema_version: 1,
        level,
        divisions: d,
        weight_denominator: den,
        mesh: HexMesh { nodes_m, cells },
        base_cells,
        node_weights,
        cell_sources: sources,
        boundary,
    })
}
pub fn inspect(base: &NativePrismMesh, fine: &SweptMesh) -> Result<SweptReport, String> {
    inspect_bounded(base, fine, MAX_CELLS, MAX_NODES)
}
fn inspect_bounded(
    base: &NativePrismMesh,
    fine: &SweptMesh,
    max_cells: usize,
    max_nodes: usize,
) -> Result<SweptReport, String> {
    let dom = domain(base)?;
    let (d, den, count) = parameters_bounded(dom.n, fine.level, max_cells)?;
    if fine.schema_version != 1
        || fine.divisions != d
        || fine.weight_denominator != den
        || fine.base_cells != bases(dom.n)
        || fine.mesh.cells.len() != count
        || fine.cell_sources.len() != count
        || fine.mesh.nodes_m.len() != fine.node_weights.len()
        || fine.mesh.nodes_m.len() > max_nodes
        || fine.mesh.nodes_m.len() < 2 * dom.n
    {
        return Err("SWEPT_HEX_SCHEMA_OR_COUNT_INVALID".into());
    }
    let topology = mesh_topology::inspect_with_limits(&fine.mesh, max_nodes, max_cells)?;
    if !topology.combinatorial_checks_passed || topology.exact_coincident_extra_nodes != 0 {
        return Err("SWEPT_HEX_TOPOLOGY_INVALID".into());
    }
    let lat = global_median::lattice_points(&base.reference, &fine.mesh.nodes_m, den)?;
    // Independently establish the native Cartesian product and strict convex XY perimeter.
    let p = &lat.parent;
    let h = &p[dom.n][2];
    if h.sign() != Sign::Plus {
        return Err("SWEPT_HEX_HEIGHT_INVALID".into());
    }
    for i in 0..dom.n {
        if p[i][2] != BigInt::from(0)
            || p[i + dom.n][0] != p[i][0]
            || p[i + dom.n][1] != p[i][1]
            || &p[i + dom.n][2] != h
        {
            return Err("SWEPT_HEX_REFERENCE_NOT_CARTESIAN".into());
        }
        let edge = sub(&p[(i + 1) % dom.n], &p[i]);
        for j in 0..dom.n {
            if j != i && j != (i + 1) % dom.n {
                let q = sub(&p[j], &p[i]);
                if (&edge[0] * &q[1] - &edge[1] * &q[0]).sign() != Sign::Plus {
                    return Err("SWEPT_HEX_REFERENCE_NOT_CONVEX".into());
                }
            }
        }
    }
    let mut keys = BTreeSet::new();
    let mut delta = Vec::new();
    let mut max_error = BigInt::from(0);
    for (i, weights) in fine.node_weights.iter().enumerate() {
        if weights.is_empty()
            || weights.len() > 6
            || weights
                .iter()
                .any(|(n, w)| *n >= 2 * dom.n || *w == 0 || *w > den)
            || weights.windows(2).any(|w| w[0].0 >= w[1].0)
            || weights.iter().map(|(_, w)| *w).sum::<u32>() != den
            || !keys.insert(weights.clone())
            || i < 2 * dom.n && weights != &vec![(i, den)]
        {
            return Err("SWEPT_HEX_NODE_LINEAGE_INVALID".into());
        }
        let sums: Point =
            std::array::from_fn(|j| weights.iter().map(|(n, w)| &p[*n][j] * *w).sum());
        if sums.iter().any(|n| n % den != BigInt::from(0)) {
            return Err("SWEPT_HEX_LATTICE_INEXACT".into());
        }
        let ideal = sums.map(|n| n / den);
        let offset = sub(&lat.actual[i], &ideal);
        max_error = max_error.max(offset.iter().map(|x| x * x).sum());
        delta.push(offset);
    }
    let mut bounds = Vec::new();
    let mut used = BTreeSet::new();
    let mut index = 0;
    let (mut max_n, mut max_d) = (BigInt::from(0), BigInt::from(1));
    for (ci, b) in fine.base_cells.iter().enumerate() {
        let [a, bb, c] = order(b);
        let ab = sub(&p[bb], &p[a]);
        let ac = sub(&p[c], &p[a]);
        let matrix: [Point; 3] = std::array::from_fn(|j| {
            [
                ab[j].clone(),
                ac[j].clone(),
                if j == 2 { h.clone() } else { BigInt::from(0) },
            ]
        });
        let determinant = det(&matrix);
        if determinant.sign() != Sign::Plus {
            return Err("SWEPT_HEX_ORIENTATION_INVALID".into());
        }
        let inv_n = adjugate(&matrix)
            .iter()
            .map(|r| r.iter().cloned().map(abs).sum::<BigInt>())
            .max()
            .ok_or("SWEPT_HEX_INVERSE_INVALID")?;
        let mut l = BigInt::from(0);
        for i in 0..d {
            for j in 0..d {
                for k in 0..d {
                    let origin = [i, j, k];
                    let cell = fine.mesh.cells[index];
                    if fine.cell_sources[index]
                        != (CellSource {
                            base_cell: ci,
                            origin,
                        })
                        || cell.iter().any(|n| *n >= delta.len())
                    {
                        return Err("SWEPT_HEX_CELL_LINEAGE_INVALID".into());
                    }
                    for (q, bits) in BITS.iter().enumerate() {
                        let at = std::array::from_fn(|a| origin[a] + bits[a]);
                        if fine.node_weights[cell[q]] != key(b, dom.n, at, d) {
                            return Err("SWEPT_HEX_CELL_WEIGHTS_MISMATCH".into());
                        }
                    }
                    used.extend(cell);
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
                                    .ok_or("SWEPT_HEX_EDGE_INVALID")?;
                                maximum =
                                    maximum.max(abs(&delta[cell[hi]][row] - &delta[cell[lo]][row]));
                            }
                            sum += maximum;
                        }
                        l = l.max(sum);
                    }
                    index += 1;
                }
            }
        }
        let n: BigInt = l * 6 * u32::from(d) * inv_n;
        if &n * 2 > determinant {
            return Err("SWEPT_HEX_GLOBAL_ROUNDING_BOUND_EXCEEDED".into());
        }
        if &n * &max_d > &max_n * &determinant {
            max_n = n.clone();
            max_d = determinant.clone();
        }
        bounds.push(bound(n, determinant));
    }
    if used.len() != delta.len()
        || fine.boundary != boundary(&fine.cell_sources, &fine.base_cells, &dom, d)
    {
        return Err("SWEPT_HEX_BOUNDARY_OR_NODE_USE_INVALID".into());
    }
    if &max_error * BigInt::from(4_000_000_u64).pow(2) > &lat.scale * &lat.scale {
        return Err("SWEPT_HEX_SOURCE_DISTANCE_EXCEEDED".into());
    }
    Ok(SweptReport {
        schema_version: 1,
        source_sha256: base.source_sha256.clone(),
        reference_sha256: gendesign_contracts::digest(&gendesign_contracts::canonical(
            &base.reference,
        )?),
        mesh_sha256: gendesign_contracts::digest(
            &serde_json::to_vec(&fine.mesh).map_err(|e| e.to_string())?,
        ),
        level: fine.level,
        cells: count,
        nodes: fine.mesh.nodes_m.len(),
        base_cell_displacement_lipschitz_bounds: bounds,
        maximum_displacement_lipschitz_bound: bound(max_n, max_d),
        maximum_node_error_squared_m2: bound(max_error, &lat.scale * &lat.scale),
        global_map_injectivity_certified: true,
        analysis_admitted: false,
        qualification: "native_cartesian_triangle_median_inverse6_uniform_grid_rounding_v1",
    })
}
pub fn face_quads(fine: &SweptMesh) -> BTreeMap<usize, Vec<[usize; 4]>> {
    let mut out: BTreeMap<usize, Vec<[usize; 4]>> = BTreeMap::new();
    for b in &fine.boundary {
        out.entry(b.face_index)
            .or_default()
            .push(FACES[b.local_face].map(|i| fine.mesh.cells[b.cell][i]));
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn base() -> NativePrismMesh {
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
    #[test]
    fn complete_swept_refinement_and_native_boundary() {
        let b = base();
        for level in 0..=2 {
            let f = construct(&b, level).unwrap();
            let r = inspect(&b, &f).unwrap();
            assert_eq!(f.mesh.cells.len(), 3 * 8_usize.pow(u32::from(level)));
            assert!(r.global_map_injectivity_certified && !r.analysis_admitted);
            assert_eq!(face_quads(&f).len(), 5);
        }
    }
    #[test]
    fn forged_sweep_lineage_boundary_and_rounding_refused() {
        let b = base();
        let f = construct(&b, 1).unwrap();
        let mut q = f.clone();
        q.base_cells[0].corner = 1;
        assert!(inspect(&b, &q).is_err());
        let mut q = f.clone();
        q.node_weights[0][0].1 -= 1;
        assert!(inspect(&b, &q).is_err());
        let mut q = f.clone();
        q.cell_sources[0].origin[0] = 1;
        assert!(inspect(&b, &q).is_err());
        let mut q = f.clone();
        q.boundary.pop();
        assert!(inspect(&b, &q).is_err());
        let mut q = f;
        q.mesh.nodes_m[0][0] += 1.;
        assert_eq!(
            inspect(&b, &q).err().unwrap(),
            "SWEPT_HEX_GLOBAL_ROUNDING_BOUND_EXCEEDED"
        );
    }
    #[test]
    fn unsupported_and_excessive_swept_levels_refused() {
        assert_eq!(
            parameters(3, 6).unwrap_err(),
            "SWEPT_HEX_DOMAIN_OR_LEVEL_UNSUPPORTED"
        );
        assert_eq!(
            parameters(8, 6).unwrap_err(),
            "SWEPT_HEX_DOMAIN_OR_LEVEL_UNSUPPORTED"
        );
        assert_eq!(parameters(3, 5).unwrap().2, 98_304);
        assert_eq!(parameters(8, 4).unwrap().2, 73_728);
        // Pentagon/skewed pentagon and octagon level 5 are now within the swept caps.
        assert_eq!(parameters(5, 5).unwrap().2, 294_912);
        assert_eq!(parameters(8, 5).unwrap().2, 589_824);
        // A nine-sided level-5 sweep (688128 cells) remains refused.
        assert_eq!(parameters(9, 5).unwrap_err(), "SWEPT_HEX_CELL_LIMIT");
    }
    #[test]
    fn swept_caps_are_method_specific_and_exact() {
        assert_eq!((MAX_CELLS, MAX_NODES), (600_000, 640_000));
        assert_eq!(BlockLimits::SWEPT_V1.blocks, 20_000_000);
        assert_eq!(
            BlockLimits::DEFAULT,
            BlockLimits {
                nodes: 135_000,
                cells: 120_000,
                blocks: 5_000_000
            }
        );
        // Exactly at the cell cap is accepted, one more cell is refused.
        assert_eq!(parameters_bounded(8, 5, 589_824).unwrap().2, 589_824);
        assert_eq!(
            parameters_bounded(8, 5, 589_823).unwrap_err(),
            "SWEPT_HEX_CELL_LIMIT"
        );
    }
    #[test]
    fn construct_and_inspect_enforce_cell_and_node_caps_at_the_boundary() {
        let b = base();
        let f = construct(&b, 1).unwrap();
        let (cells, nodes) = (f.mesh.cells.len(), f.mesh.nodes_m.len());
        let exact = construct_bounded(&b, 1, cells, nodes).unwrap();
        assert_eq!(
            serde_json::to_vec(&exact).unwrap(),
            serde_json::to_vec(&f).unwrap()
        );
        inspect_bounded(&b, &f, cells, nodes).unwrap();
        assert_eq!(
            construct_bounded(&b, 1, cells - 1, nodes).unwrap_err(),
            "SWEPT_HEX_CELL_LIMIT"
        );
        assert_eq!(
            construct_bounded(&b, 1, cells, nodes - 1).unwrap_err(),
            "SWEPT_HEX_NODE_LIMIT"
        );
        assert_eq!(
            inspect_bounded(&b, &f, cells - 1, nodes).unwrap_err(),
            "SWEPT_HEX_CELL_LIMIT"
        );
        assert_eq!(
            inspect_bounded(&b, &f, cells, nodes - 1).unwrap_err(),
            "SWEPT_HEX_SCHEMA_OR_COUNT_INVALID"
        );
    }
}
