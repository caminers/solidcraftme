//! Bounded near-node research diagnostic; no CAD or contact qualification.
use crate::fem::HexMesh;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
const MAX_NODES: usize = 135_000;
const MAX_PAIRS: usize = 25_000_000;
// Limit ratios so binary64 bin rounding remains far below one whole bin.
const MAX_BIN: f64 = 281_474_976_710_650.0;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NearNodePair {
    pub nodes: [usize; 2],
    pub distance_m: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NearNodeReport {
    pub tolerance_m: f64,
    pub node_count: usize,
    pub candidate_comparisons: usize,
    pub exact_pairs: usize,
    pub nonzero_pairs_within_tolerance: usize,
    pub examples: Vec<NearNodePair>,
    pub qualification: String,
}
/// Count pairs with floating distance <= caller-supplied tolerance. Unsupported
/// grid ranges and excessive comparisons fail, never silently truncate counts.
pub fn inspect(mesh: &HexMesh, tolerance_m: f64) -> Result<NearNodeReport, String> {
    if mesh.nodes_m.is_empty() || mesh.nodes_m.len() > MAX_NODES {
        return Err("NEAR_NODES_INPUT_LIMIT".into());
    }
    if !tolerance_m.is_finite() || tolerance_m <= 0. {
        return Err("NEAR_NODES_TOLERANCE_INVALID".into());
    }
    if mesh
        .nodes_m
        .iter()
        .flatten()
        .any(|x| !x.is_finite() || x.abs() > 1e6)
    {
        return Err("NEAR_NODES_COORDINATE_INVALID".into());
    }
    let min: [f64; 3] = std::array::from_fn(|j| {
        mesh.nodes_m
            .iter()
            .map(|p| p[j])
            .fold(f64::INFINITY, f64::min)
    });
    let mut grid: BTreeMap<[i64; 3], Vec<usize>> = BTreeMap::new();
    let (mut candidates, mut exact, mut near) = (0_usize, 0_usize, 0_usize);
    let mut examples = Vec::new();
    for (i, p) in mesh.nodes_m.iter().enumerate() {
        let mut key = [0_i64; 3];
        for j in 0..3 {
            let value = (p[j] - min[j]) / tolerance_m;
            if !value.is_finite() || !(0.0..=MAX_BIN).contains(&value) {
                return Err("NEAR_NODES_GRID_RANGE_UNSUPPORTED".into());
            }
            key[j] = value.floor() as i64;
        }
        for dx in -2..=2 {
            for dy in -2..=2 {
                for dz in -2..=2 {
                    if let Some(ids) = grid.get(&[key[0] + dx, key[1] + dy, key[2] + dz]) {
                        for &j in ids {
                            candidates += 1;
                            if candidates > MAX_PAIRS {
                                return Err("NEAR_NODES_COMPARISON_LIMIT".into());
                            }
                            let q = mesh.nodes_m[j];
                            let distance = (p[0] - q[0]).hypot(p[1] - q[1]).hypot(p[2] - q[2]);
                            if distance <= tolerance_m {
                                if distance == 0. {
                                    exact += 1;
                                } else {
                                    near += 1;
                                }
                                if examples.len() < 20 {
                                    examples.push(NearNodePair {
                                        nodes: [j, i],
                                        distance_m: distance,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        grid.entry(key).or_default().push(i);
    }
    Ok(NearNodeReport {
        tolerance_m,
        node_count: mesh.nodes_m.len(),
        candidate_comparisons: candidates,
        exact_pairs: exact,
        nonzero_pairs_within_tolerance: near,
        examples,
        qualification: "research_only_unqualified".into(),
    })
}
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn finds_pairs_and_refuses_bad_inputs() {
        let mut mesh = HexMesh {
            nodes_m: vec![[0., 0., 0.], [-0., 0., 0.], [0.001, 0., 0.], [0.1, 0., 0.]],
            cells: vec![],
        };
        let r = inspect(&mesh, 0.002).unwrap();
        assert_eq!(r.exact_pairs, 1);
        assert_eq!(r.nonzero_pairs_within_tolerance, 2);
        assert!(inspect(&mesh, 0.).is_err());
        assert!(inspect(&mesh, f64::NAN).is_err());
        assert_eq!(
            inspect(&mesh, 1e-30).unwrap_err(),
            "NEAR_NODES_GRID_RANGE_UNSUPPORTED"
        );
        mesh.nodes_m[0][0] = f64::INFINITY;
        assert!(inspect(&mesh, 0.002).is_err());
    }
    #[test]
    fn grid_matches_brute_force() {
        let mut seed = 123_u64;
        let mut nodes = Vec::new();
        for _ in 0..300 {
            let mut p = [0.; 3];
            for x in &mut p {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                *x = ((seed >> 32) % 1000) as f64 / 1000.;
            }
            nodes.push(p);
        }
        nodes.push(nodes[12]);
        nodes.push([nodes[13][0] + 0.001, nodes[13][1], nodes[13][2]]);
        let mesh = HexMesh {
            nodes_m: nodes,
            cells: vec![],
        };
        let tolerance = 0.01;
        let report = inspect(&mesh, tolerance).unwrap();
        let mut exact = 0;
        let mut near = 0;
        for i in 0..mesh.nodes_m.len() {
            for j in 0..i {
                let a = mesh.nodes_m[i];
                let b = mesh.nodes_m[j];
                let d = (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2]);
                if d <= tolerance {
                    if d == 0. { exact += 1 } else { near += 1 }
                }
            }
        }
        assert_eq!(
            (report.exact_pairs, report.nonzero_pairs_within_tolerance),
            (exact, near)
        );
    }
}
