//! Research-only Hex8 combinatorial topology checks; not geometric certification.
use crate::fem::HexMesh;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
const FACES: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MeshTopologyReport {
    pub nodes: usize,
    pub cells: usize,
    pub unused_nodes: usize,
    pub duplicate_cells: usize,
    /// Exact equality only; signed zero coordinates compare equal.
    pub exact_coincident_node_groups: usize,
    pub exact_coincident_extra_nodes: usize,
    pub exterior_faces: usize,
    pub two_owner_faces: usize,
    pub nonmanifold_faces: usize,
    pub inconsistent_shared_face_orientation: usize,
    pub exterior_edges_with_incidence_not_two: usize,
    /// Exterior vertex links that are not a single cycle of incident edges.
    pub exterior_vertices_with_nonmanifold_link: usize,
    pub face_connected_components: usize,
    pub combinatorial_checks_passed: bool,
    pub qualification: String,
}
fn opposite(a: &[usize; 4], b: &[usize; 4]) -> bool {
    (0..4).any(|start| (0..4).all(|i| a[i] == b[(start + 4 - i) % 4]))
}
// The link of a manifold boundary vertex is one cycle. Edge incidence alone
// misses two otherwise closed surface fans touching at a single vertex.
pub(crate) fn single_cycle(link: &[(usize, usize)]) -> bool {
    let mut neighbors: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &(a, b) in link {
        neighbors.entry(a).or_default().push(b);
        neighbors.entry(b).or_default().push(a);
    }
    if neighbors.is_empty() || neighbors.values().any(|n| n.len() != 2) {
        return false;
    }
    let mut visited = BTreeSet::new();
    let Some(&start) = neighbors.keys().next() else {
        return false;
    };
    let mut pending = vec![start];
    while let Some(node) = pending.pop() {
        if visited.insert(node) {
            pending.extend(neighbors[&node].iter().copied());
        }
    }
    visited.len() == neighbors.len()
}
fn root(parent: &mut [usize], mut index: usize) -> usize {
    while parent[index] != index {
        parent[index] = parent[parent[index]];
        index = parent[index];
    }
    index
}
/// Checks node-index incidence and exact coordinate equality only. Near coincidences,
/// hanging faces and intersecting geometry require separate geometric checks.
pub fn inspect(mesh: &HexMesh) -> Result<MeshTopologyReport, String> {
    inspect_with_limits(mesh, 135_000, 120_000)
}
/// As `inspect`, with caller-selected input caps (for example a declared native
/// mesh method whose mesh is independently recomputed). Caps grant no qualification.
pub fn inspect_with_limits(
    mesh: &HexMesh,
    max_nodes: usize,
    max_cells: usize,
) -> Result<MeshTopologyReport, String> {
    if mesh.nodes_m.is_empty()
        || mesh.nodes_m.len() > max_nodes
        || mesh.cells.is_empty()
        || mesh.cells.len() > max_cells
    {
        return Err("TOPOLOGY_INPUT_LIMIT".into());
    }
    if mesh.nodes_m.iter().flatten().any(|x| !x.is_finite()) {
        return Err("TOPOLOGY_NONFINITE".into());
    }
    let mut coordinate_counts: BTreeMap<[u64; 3], usize> = BTreeMap::new();
    for point in &mesh.nodes_m {
        let key = point.map(|x| if x == 0. { 0 } else { x.to_bits() });
        *coordinate_counts.entry(key).or_default() += 1;
    }
    let exact_coincident_node_groups = coordinate_counts.values().filter(|n| **n > 1).count();
    let exact_coincident_extra_nodes = coordinate_counts
        .values()
        .map(|n| n.saturating_sub(1))
        .sum();
    let mut used = vec![false; mesh.nodes_m.len()];
    let mut unique = BTreeSet::new();
    let mut duplicates = 0;
    let mut faces: BTreeMap<[usize; 4], Vec<(usize, [usize; 4])>> = BTreeMap::new();
    for (i, cell) in mesh.cells.iter().enumerate() {
        let mut key = *cell;
        key.sort_unstable();
        if key[7] >= mesh.nodes_m.len() || key.windows(2).any(|w| w[0] == w[1]) {
            return Err("TOPOLOGY_CONNECTIVITY_INVALID".into());
        }
        if !unique.insert(key) {
            duplicates += 1;
        }
        for n in cell {
            used[*n] = true;
        }
        for f in FACES {
            let ordered = f.map(|n| cell[n]);
            let mut key = ordered;
            key.sort_unstable();
            faces.entry(key).or_default().push((i, ordered));
        }
    }
    let mut parent: Vec<_> = (0..mesh.cells.len()).collect();
    let mut exterior = 0;
    let mut interior = 0;
    let mut nonmanifold = 0;
    let mut orientations = 0;
    let mut edges: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut vertex_links: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
    for owners in faces.values() {
        if owners.len() == 1 {
            exterior += 1;
            let face = owners[0].1;
            for i in 0..4 {
                let a = face[i];
                let b = face[(i + 1) % 4];
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
                vertex_links
                    .entry(a)
                    .or_default()
                    .push((face[(i + 3) % 4], b));
            }
        } else {
            if owners.len() == 2 {
                interior += 1;
                if !opposite(&owners[0].1, &owners[1].1) {
                    orientations += 1;
                }
            } else {
                nonmanifold += 1;
            }
            let first = root(&mut parent, owners[0].0);
            for (i, _) in &owners[1..] {
                let other = root(&mut parent, *i);
                parent[other] = first;
            }
        }
    }
    let components = (0..parent.len())
        .map(|i| root(&mut parent, i))
        .collect::<BTreeSet<_>>()
        .len();
    let unused = used.iter().filter(|x| !**x).count();
    let bad_edges = edges.values().filter(|n| **n != 2).count();
    let bad_vertices = vertex_links
        .values()
        .filter(|link| !single_cycle(link))
        .count();
    let passed = unused == 0
        && duplicates == 0
        && nonmanifold == 0
        && orientations == 0
        && bad_edges == 0
        && bad_vertices == 0
        && components == 1;
    Ok(MeshTopologyReport {
        nodes: mesh.nodes_m.len(),
        cells: mesh.cells.len(),
        unused_nodes: unused,
        duplicate_cells: duplicates,
        exact_coincident_node_groups,
        exact_coincident_extra_nodes,
        exterior_faces: exterior,
        two_owner_faces: interior,
        nonmanifold_faces: nonmanifold,
        inconsistent_shared_face_orientation: orientations,
        exterior_edges_with_incidence_not_two: bad_edges,
        exterior_vertices_with_nonmanifold_link: bad_vertices,
        face_connected_components: components,
        combinatorial_checks_passed: passed,
        qualification: "research_only_unqualified".into(),
    })
}
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn fixture() -> HexMesh {
        HexMesh {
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
        }
    }
    #[test]
    fn identifies_connectivity_and_defects() {
        let mut m = fixture();
        let one = inspect(&m).unwrap();
        assert!(one.combinatorial_checks_passed);
        assert_eq!(one.exterior_faces, 6);
        m.nodes_m
            .extend([[2., 0., 0.], [2., 1., 0.], [2., 0., 1.], [2., 1., 1.]]);
        m.cells.push([1, 8, 9, 2, 5, 10, 11, 6]);
        let connected = inspect(&m).unwrap();
        assert!(connected.combinatorial_checks_passed);
        assert_eq!(connected.two_owner_faces, 1);
        m.cells[1] = [1, 2, 9, 8, 5, 6, 11, 10];
        assert_eq!(inspect(&m).unwrap().inconsistent_shared_face_orientation, 1);
        m.cells[1] = [1, 8, 9, 2, 5, 10, 11, 6];
        m.cells.push(m.cells[0]);
        let duplicated = inspect(&m).unwrap();
        assert_eq!(duplicated.duplicate_cells, 1);
        assert!(!duplicated.combinatorial_checks_passed);
        m = fixture();
        let second = m
            .nodes_m
            .iter()
            .map(|p| [p[0] + 3., p[1], p[2]])
            .collect::<Vec<_>>();
        m.nodes_m.extend(second);
        m.cells.push([8, 9, 10, 11, 12, 13, 14, 15]);
        assert_eq!(inspect(&m).unwrap().face_connected_components, 2);
        m.cells[0][0] = 99;
        assert!(inspect(&m).is_err());
        m = fixture();
        m.cells[0][1] = 0;
        assert!(inspect(&m).is_err());
        m = fixture();
        m.nodes_m[1] = [-0.0, 0.0, -0.0];
        let coincident = inspect(&m).unwrap();
        assert_eq!(coincident.exact_coincident_node_groups, 1);
        assert_eq!(coincident.exact_coincident_extra_nodes, 1);
        m.nodes_m[1][0] = f64::from_bits(1);
        assert_eq!(inspect(&m).unwrap().exact_coincident_node_groups, 0);
    }
    #[test]
    fn vertex_link_rejects_separate_closed_fans() {
        assert!(single_cycle(&[(1, 2), (2, 3), (3, 1)]));
        assert!(!single_cycle(&[
            (1, 2),
            (2, 3),
            (3, 1),
            (4, 5),
            (5, 6),
            (6, 4)
        ]));
        assert!(!single_cycle(&[(1, 2), (2, 3)]));
        assert!(!single_cycle(&[]));
    }
    #[test]
    fn two_cubes_touching_at_one_vertex_have_a_pinched_boundary() {
        let mut mesh = fixture();
        mesh.nodes_m.extend([
            [2., 1., 1.],
            [2., 2., 1.],
            [1., 2., 1.],
            [1., 1., 2.],
            [2., 1., 2.],
            [2., 2., 2.],
            [1., 2., 2.],
        ]);
        mesh.cells.push([6, 8, 9, 10, 11, 12, 13, 14]);
        let report = inspect(&mesh).unwrap();
        assert_eq!(report.exterior_edges_with_incidence_not_two, 0);
        assert_eq!(report.exterior_vertices_with_nonmanifold_link, 1);
        assert!(!report.combinatorial_checks_passed);
    }
}
