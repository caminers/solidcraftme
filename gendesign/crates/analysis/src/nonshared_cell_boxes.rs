//! Bounded nonshared-cell closed-AABB screen for parsed Hex8 meshes.
//! An overlap is inconclusive; shared-node contacts are not screened.
use crate::fem::HexMesh;
use serde::{Deserialize, Serialize};

const MAX_NODES: usize = 135_000;
const MAX_CELLS: usize = 120_000;
const MAX_CANDIDATES: usize = 25_000_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NonsharedCellBoxReport {
    pub cells: usize,
    pub x_overlap_candidates: usize,
    pub closed_box_overlap_pairs: usize,
    pub shared_node_box_overlap_pairs: usize,
    /// Not a count of intersecting cells: closed boxes may overlap while cells do not.
    pub nonshared_box_overlap_pairs: usize,
    pub nonshared_overlap_examples: Vec<[usize; 2]>,
    pub all_nonshared_boxes_separated: bool,
    pub qualification: String,
}

struct CellBox {
    index: usize,
    nodes: [usize; 8],
    min: [f64; 3],
    max: [f64; 3],
}

/// Binary64 order comparisons are exact for the finite parsed coordinates.
/// Trilinear cell points are convex combinations of vertices inside the
/// reference box, so disjoint closed boxes establish disjoint cells. This is
/// not a check of shared-node pairs, CAD, cell self-injectivity or orientation.
pub fn inspect(mesh: &HexMesh) -> Result<NonsharedCellBoxReport, String> {
    if mesh.nodes_m.is_empty()
        || mesh.nodes_m.len() > MAX_NODES
        || mesh.cells.is_empty()
        || mesh.cells.len() > MAX_CELLS
    {
        return Err("NONSHARED_BOX_INPUT_LIMIT".into());
    }
    if mesh.nodes_m.iter().flatten().any(|x| !x.is_finite()) {
        return Err("NONSHARED_BOX_COORDINATE_INVALID".into());
    }
    let mut boxes = Vec::with_capacity(mesh.cells.len());
    for (index, cell) in mesh.cells.iter().enumerate() {
        let mut nodes = *cell;
        nodes.sort_unstable();
        if nodes[7] >= mesh.nodes_m.len() || nodes.windows(2).any(|w| w[0] == w[1]) {
            return Err("NONSHARED_BOX_CONNECTIVITY_INVALID".into());
        }
        let min = std::array::from_fn(|axis| {
            cell.iter()
                .map(|i| mesh.nodes_m[*i][axis])
                .fold(f64::INFINITY, f64::min)
        });
        let max = std::array::from_fn(|axis| {
            cell.iter()
                .map(|i| mesh.nodes_m[*i][axis])
                .fold(f64::NEG_INFINITY, f64::max)
        });
        boxes.push(CellBox {
            index,
            nodes,
            min,
            max,
        });
    }
    boxes.sort_by(|a, b| a.min[0].total_cmp(&b.min[0]).then(a.index.cmp(&b.index)));
    let (mut candidates, mut overlap, mut shared, mut nonshared) = (0usize, 0usize, 0usize, 0usize);
    let mut examples = Vec::new();
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            if b.min[0] > a.max[0] {
                break;
            }
            candidates += 1;
            if candidates > MAX_CANDIDATES {
                return Err("NONSHARED_BOX_WORK_LIMIT".into());
            }
            if (1..3).any(|axis| b.min[axis] > a.max[axis] || a.min[axis] > b.max[axis]) {
                continue;
            }
            overlap += 1;
            if a.nodes.iter().any(|n| b.nodes.binary_search(n).is_ok()) {
                shared += 1;
            } else {
                nonshared += 1;
                if examples.len() < 20 {
                    examples.push([a.index.min(b.index), a.index.max(b.index)]);
                }
            }
        }
    }
    Ok(NonsharedCellBoxReport {
        cells: mesh.cells.len(),
        x_overlap_candidates: candidates,
        closed_box_overlap_pairs: overlap,
        shared_node_box_overlap_pairs: shared,
        nonshared_box_overlap_pairs: nonshared,
        nonshared_overlap_examples: examples,
        all_nonshared_boxes_separated: nonshared == 0,
        qualification: "research_only_unqualified".into(),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn closed_contact_is_inconclusive_and_separation_is_certified() {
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
        let mut nodes = cube.to_vec();
        nodes.extend(cube.map(|p| [p[0] + 1., p[1], p[2]]));
        nodes.extend(cube.map(|p| [p[0] + 3., p[1], p[2]]));
        let mut m = HexMesh {
            nodes_m: nodes,
            cells: vec![
                [0, 1, 2, 3, 4, 5, 6, 7],
                [8, 9, 10, 11, 12, 13, 14, 15],
                [16, 17, 18, 19, 20, 21, 22, 23],
            ],
        };
        let r = inspect(&m).unwrap();
        assert_eq!(r.nonshared_box_overlap_pairs, 1);
        assert!(!r.all_nonshared_boxes_separated);
        m.cells.remove(1);
        assert!(inspect(&m).unwrap().all_nonshared_boxes_separated);
        m.cells[0][1] = m.cells[0][0];
        assert!(inspect(&m).is_err());
    }
}
