//! Exact sufficient separation certificates for distinct exterior bilinear patches.
//!
//! A bilinear patch is inside its four-control-point convex hull. Strict hull
//! separation proves disjointness; supporting planes with only the shared node
//! subset at equality prove contact is confined to that shared vertex/edge.
//! This does not test each patch's own injectivity or qualify a volume mesh.
use crate::{fem::HexMesh, median_hex::integer_points, mesh_topology};
use num_bigint::{BigInt, Sign};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const MAX_NODES: usize = 20_000;
const MAX_CELLS: usize = 10_000;
const MAX_PATCHES: usize = 7_500;
const MAX_CANDIDATE_VISITS: usize = 1_000_000;
const MAX_AXIS_TESTS: usize = 40_000_000;
const FACES: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];
type Vector = [BigInt; 3];

#[derive(Clone, Debug, Serialize)]
pub struct BoundarySeparationReport {
    pub patches: usize,
    pub total_distinct_pairs: usize,
    pub closed_aabb_candidate_pairs: usize,
    pub strict_box_separated_pairs: usize,
    pub strict_hull_separated_pairs: usize,
    pub certified_shared_vertex_pairs: usize,
    pub certified_shared_edge_pairs: usize,
    pub inconclusive_pairs: usize,
    pub first_inconclusive_patch_pairs: Vec<[usize; 2]>,
    pub candidate_visits: usize,
    pub axis_tests: usize,
    pub all_distinct_pairs_certified: bool,
    pub individual_patch_injectivity_checked: bool,
    pub analysis_admitted: bool,
    pub qualification: &'static str,
}

struct Patch {
    index: usize,
    nodes: [usize; 4],
    min: [f64; 3],
    max: [f64; 3],
}

fn sub(a: &Vector, b: &Vector) -> Vector {
    std::array::from_fn(|i| &a[i] - &b[i])
}
fn cross(a: &Vector, b: &Vector) -> Vector {
    [
        &a[1] * &b[2] - &a[2] * &b[1],
        &a[2] * &b[0] - &a[0] * &b[2],
        &a[0] * &b[1] - &a[1] * &b[0],
    ]
}
fn dot(a: &Vector, b: &Vector) -> BigInt {
    &a[0] * &b[0] + &a[1] * &b[1] + &a[2] * &b[2]
}
fn edges<const N: usize>(points: &[&Vector; N]) -> Vec<Vector> {
    (0..N)
        .flat_map(|i| (i + 1..N).map(move |j| sub(points[j], points[i])))
        .collect()
}
fn normals<const N: usize>(points: &[&Vector; N]) -> Vec<Vector> {
    let mut result = Vec::new();
    for i in 0..N {
        for j in i + 1..N {
            for k in j + 1..N {
                result.push(cross(
                    &sub(points[j], points[i]),
                    &sub(points[k], points[i]),
                ));
            }
        }
    }
    result
}
fn axes<const N: usize>(a: &[&Vector; N], b: &[&Vector; N]) -> BTreeSet<Vector> {
    let ea = edges(a);
    let eb = edges(b);
    let na = normals(a);
    let nb = normals(b);
    let mut result: Vec<Vector> = (0..3)
        .map(|axis| std::array::from_fn(|i| BigInt::from(i32::from(i == axis))))
        .collect();
    result.extend(na.iter().cloned());
    result.extend(nb.iter().cloned());
    for x in &ea {
        for y in &eb {
            result.push(cross(x, y));
        }
    }
    // Include in-plane edge normals for lower-dimensional coplanar hulls.
    for (ns, es) in [(&na, &ea), (&nb, &eb)] {
        for n in ns {
            for e in es {
                result.push(cross(n, e));
            }
        }
    }
    result
        .into_iter()
        .filter_map(|mut axis| {
            let first = axis.iter().find(|x| x.sign() != Sign::NoSign)?;
            if first.sign() == Sign::Minus {
                axis = axis.map(|x| -x);
            }
            Some(axis)
        })
        .collect()
}

#[derive(Debug, PartialEq)]
pub(crate) enum Certificate {
    Disjoint,
    SharedOnly(usize),
    Inconclusive,
}

pub(crate) fn pair<const N: usize>(
    a: &[usize; N],
    b: &[usize; N],
    points: &[Vector],
    work: &mut usize,
) -> Result<Certificate, String> {
    let shared: BTreeSet<_> = a.iter().filter(|i| b.contains(i)).copied().collect();
    if shared.len() > 2 {
        return Ok(Certificate::Inconclusive);
    }
    if shared.len() == 2
        && ![a, b].iter().all(|nodes| {
            (0..N).any(|i| shared.contains(&nodes[i]) && shared.contains(&nodes[(i + 1) % N]))
        })
    {
        return Ok(Certificate::Inconclusive);
    }
    let pa = a.map(|i| &points[i]);
    let pb = b.map(|i| &points[i]);
    let mut supporting_sum: Vector = std::array::from_fn(|_| BigInt::from(0));
    let anchor = shared.iter().next().map(|i| &points[*i]);
    for axis in axes(&pa, &pb) {
        *work += 1;
        if *work > MAX_AXIS_TESTS {
            return Err("BOUNDARY_SEPARATION_AXIS_WORK_LIMIT".into());
        }
        let va = pa.map(|p| dot(&axis, p));
        let vb = pb.map(|p| dot(&axis, p));
        let amin = va.iter().min().ok_or("BOUNDARY_SEPARATION_EMPTY_HULL")?;
        let amax = va.iter().max().ok_or("BOUNDARY_SEPARATION_EMPTY_HULL")?;
        let bmin = vb.iter().min().ok_or("BOUNDARY_SEPARATION_EMPTY_HULL")?;
        let bmax = vb.iter().max().ok_or("BOUNDARY_SEPARATION_EMPTY_HULL")?;
        if amax < bmin || bmax < amin {
            return Ok(Certificate::Disjoint);
        }
        let Some(anchor) = anchor else { continue };
        let offset = dot(&axis, anchor);
        if shared.iter().any(|i| dot(&axis, &points[*i]) != offset) {
            continue;
        }
        let positive = va.iter().all(|v| *v >= offset) && vb.iter().all(|v| *v <= offset);
        let negative = va.iter().all(|v| *v <= offset) && vb.iter().all(|v| *v >= offset);
        if !positive && !negative {
            continue;
        }
        let signed = if positive { axis } else { axis.map(|x| -x) };
        for i in 0..3 {
            supporting_sum[i] += &signed[i];
        }
        // Positive combinations of valid supporting planes remain supporting.
        // A strict inequality for every other control point confines each hull's
        // intersection with the plane to the convex hull of the shared subset.
        let offset = dot(&supporting_sum, anchor);
        if a.iter()
            .filter(|i| !shared.contains(i))
            .all(|i| dot(&supporting_sum, &points[*i]) > offset)
            && b.iter()
                .filter(|i| !shared.contains(i))
                .all(|i| dot(&supporting_sum, &points[*i]) < offset)
        {
            return Ok(Certificate::SharedOnly(shared.len()));
        }
    }
    Ok(Certificate::Inconclusive)
}

pub fn inspect(mesh: &HexMesh) -> Result<BoundarySeparationReport, String> {
    if mesh.nodes_m.is_empty()
        || mesh.nodes_m.len() > MAX_NODES
        || mesh.cells.is_empty()
        || mesh.cells.len() > MAX_CELLS
    {
        return Err("BOUNDARY_SEPARATION_INPUT_LIMIT".into());
    }
    let topology = mesh_topology::inspect(mesh)?;
    if !topology.combinatorial_checks_passed || topology.exact_coincident_extra_nodes != 0 {
        return Err("BOUNDARY_SEPARATION_TOPOLOGY_INVALID".into());
    }
    let points = integer_points(&mesh.nodes_m)?;
    let mut faces: BTreeMap<[usize; 4], Vec<[usize; 4]>> = BTreeMap::new();
    for cell in &mesh.cells {
        for face in FACES {
            let nodes = face.map(|i| cell[i]);
            let mut key = nodes;
            key.sort_unstable();
            faces.entry(key).or_default().push(nodes);
        }
    }
    let mut patches = Vec::new();
    for owners in faces.values() {
        if owners.len() == 1 {
            let nodes = owners[0];
            patches.push(Patch {
                index: patches.len(),
                nodes,
                min: std::array::from_fn(|j| {
                    nodes
                        .iter()
                        .map(|i| mesh.nodes_m[*i][j])
                        .fold(f64::INFINITY, f64::min)
                }),
                max: std::array::from_fn(|j| {
                    nodes
                        .iter()
                        .map(|i| mesh.nodes_m[*i][j])
                        .fold(f64::NEG_INFINITY, f64::max)
                }),
            });
        }
    }
    if patches.is_empty() || patches.len() > MAX_PATCHES {
        return Err("BOUNDARY_SEPARATION_PATCH_LIMIT".into());
    }
    let total = patches.len() * (patches.len() - 1) / 2;
    let mut result = BoundarySeparationReport {
        patches: patches.len(),
        total_distinct_pairs: total,
        closed_aabb_candidate_pairs: 0,
        strict_box_separated_pairs: 0,
        strict_hull_separated_pairs: 0,
        certified_shared_vertex_pairs: 0,
        certified_shared_edge_pairs: 0,
        inconclusive_pairs: 0,
        first_inconclusive_patch_pairs: vec![],
        candidate_visits: 0,
        axis_tests: 0,
        all_distinct_pairs_certified: false,
        individual_patch_injectivity_checked: false,
        analysis_admitted: false,
        qualification: "exact_sufficient_distinct_bilinear_patch_hull_separation",
    };
    patches.sort_by(|a, b| a.min[0].total_cmp(&b.min[0]).then(a.index.cmp(&b.index)));
    for (i, a) in patches.iter().enumerate() {
        for b in &patches[i + 1..] {
            if b.min[0] > a.max[0] {
                break;
            }
            result.candidate_visits += 1;
            if result.candidate_visits > MAX_CANDIDATE_VISITS {
                return Err("BOUNDARY_SEPARATION_CANDIDATE_WORK_LIMIT".into());
            }
            if (1..3).any(|j| a.max[j] < b.min[j] || b.max[j] < a.min[j]) {
                continue;
            }
            result.closed_aabb_candidate_pairs += 1;
            match pair(&a.nodes, &b.nodes, &points, &mut result.axis_tests)? {
                Certificate::Disjoint => result.strict_hull_separated_pairs += 1,
                Certificate::SharedOnly(1) => result.certified_shared_vertex_pairs += 1,
                Certificate::SharedOnly(2) => result.certified_shared_edge_pairs += 1,
                _ => {
                    result.inconclusive_pairs += 1;
                    if result.first_inconclusive_patch_pairs.len() < 20 {
                        result
                            .first_inconclusive_patch_pairs
                            .push([a.index, b.index]);
                    }
                }
            }
        }
    }
    result.strict_box_separated_pairs = total - result.closed_aabb_candidate_pairs;
    result.all_distinct_pairs_certified = result.inconclusive_pairs == 0;
    Ok(result)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn p(points: &[[i32; 3]]) -> Vec<Vector> {
        points.iter().map(|p| p.map(BigInt::from)).collect()
    }
    #[test]
    fn coplanar_disjoint_hulls_with_overlapping_axis_boxes_are_separated() {
        let points = p(&[
            [0, 0, 0],
            [4, 4, 0],
            [4, 6, 0],
            [0, 2, 0],
            [2, -2, 0],
            [6, 2, 0],
            [6, 3, 0],
            [2, -1, 0],
        ]);
        assert_eq!(
            pair(&[0, 1, 2, 3], &[4, 5, 6, 7], &points, &mut 0).unwrap(),
            Certificate::Disjoint
        );
    }
    #[test]
    fn shared_contacts_are_certified_without_skipping_overlapping_pairs() {
        let points = p(&[
            [0, 0, 0],
            [2, 0, 0],
            [2, 2, 0],
            [0, 2, 0],
            [4, 0, 1],
            [4, 2, -1],
            [-2, 0, 0],
            [-2, -2, 0],
            [0, -2, 0],
            [1, 0, 0],
            [1, 2, 0],
        ]);
        assert_eq!(
            pair(&[0, 1, 2, 3], &[1, 4, 5, 2], &points, &mut 0).unwrap(),
            Certificate::SharedOnly(2)
        );
        assert_eq!(
            pair(&[0, 1, 2, 3], &[0, 6, 7, 8], &points, &mut 0).unwrap(),
            Certificate::SharedOnly(1)
        );
        assert_eq!(
            pair(&[0, 1, 2, 3], &[1, 9, 10, 2], &points, &mut 0).unwrap(),
            Certificate::Inconclusive
        );
    }
    #[test]
    fn actual_overlap_is_inconclusive_and_a_cube_boundary_is_certified() {
        let nodes = vec![
            [0., 0., 0.],
            [1., 0., 0.],
            [1., 1., 0.],
            [0., 1., 0.],
            [0., 0., 1.],
            [1., 0., 1.],
            [1., 1., 1.],
            [0., 1., 1.],
        ];
        let result = inspect(&HexMesh {
            nodes_m: nodes,
            cells: vec![[0, 1, 2, 3, 4, 5, 6, 7]],
        })
        .unwrap();
        assert!(result.all_distinct_pairs_certified);
        assert_eq!(result.certified_shared_edge_pairs, 12);
        assert_eq!(
            result.strict_box_separated_pairs + result.strict_hull_separated_pairs,
            3
        );
        assert!(!result.individual_patch_injectivity_checked);
        let points = p(&[
            [0, 0, 0],
            [2, 0, 0],
            [2, 2, 0],
            [0, 2, 0],
            [1, 0, 0],
            [3, 0, 0],
            [3, 2, 0],
            [1, 2, 0],
        ]);
        assert_eq!(
            pair(&[0, 1, 2, 3], &[4, 5, 6, 7], &points, &mut 0).unwrap(),
            Certificate::Inconclusive
        );
        // Two shared diagonal corners do not define a declared shared edge.
        let points = p(&[
            [0, 0, 0],
            [2, 0, 1],
            [2, 2, 0],
            [0, 2, 1],
            [3, 0, -1],
            [0, 3, -1],
        ]);
        assert_eq!(
            pair(&[0, 1, 2, 3], &[0, 4, 2, 5], &points, &mut 0).unwrap(),
            Certificate::Inconclusive
        );
    }
}
