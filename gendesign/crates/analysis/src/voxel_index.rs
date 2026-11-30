//! Heuristically padded projected-ray hierarchy for explicitly experimental voxelization.
//! The padding is not a proof of conservative floating-point classification.
use crate::geometry::SurfaceInspection;

pub(crate) const DIRECTIONS: [[f64; 3]; 4] = [
    [1., 0.371, 0.529],
    [0.317, 1., 0.613],
    [0.719, 0.293, 1.],
    [1., -0.447, 0.191],
];
const LEAF: usize = 8;
pub(crate) const MAX_WORK: usize = 40_000_000;
#[derive(Clone)]
struct Bound {
    id: usize,
    min: [f64; 2],
    max: [f64; 2],
}
struct Node {
    min: [f64; 2],
    max: [f64; 2],
    start: usize,
    end: usize,
    children: Option<(usize, usize)>,
}
struct Tree {
    major: usize,
    axes: [usize; 2],
    ratio: [f64; 2],
    boxes: Vec<Bound>,
    nodes: Vec<Node>,
}
pub(crate) struct Index {
    trees: Vec<Tree>,
    pub work: usize,
    pub candidate_tests: usize,
}
impl Tree {
    fn build(s: &SurfaceInspection, d: [f64; 3]) -> Result<Self, String> {
        let major = (0..3)
            .max_by(|a, b| d[*a].abs().total_cmp(&d[*b].abs()))
            .ok_or("VOXEL_INDEX_INVALID")?;
        let axes: Vec<_> = (0..3).filter(|i| *i != major).collect();
        let axes = [axes[0], axes[1]];
        let ratio = [d[axes[0]] / d[major], d[axes[1]] / d[major]];
        let mut boxes = Vec::with_capacity(s.triangles.len());
        for (id, tri) in s.triangles.iter().enumerate() {
            let mut lo = [f64::INFINITY; 2];
            let mut hi = [f64::NEG_INFINITY; 2];
            for &vertex in &tri.vertices {
                let point = s.points_m.get(vertex).ok_or("VOXEL_SURFACE_INVALID")?;
                for axis in 0..2 {
                    let v = point[axes[axis]] - point[major] * ratio[axis];
                    if !v.is_finite() {
                        return Err("VOXEL_INDEX_NUMERIC_INVALID".into());
                    }
                    lo[axis] = lo[axis].min(v);
                    hi[axis] = hi[axis].max(v);
                }
            }
            for axis in 0..2 {
                let source_max = s.bounds_min_m[axes[axis]]
                    .abs()
                    .max(s.bounds_max_m[axes[axis]].abs());
                let major_max = s.bounds_min_m[major].abs().max(s.bounds_max_m[major].abs());
                let point_bound = source_max + major_max * ratio[axis].abs();
                let mag = lo[axis].abs().max(hi[axis].abs()).max(point_bound);
                let padding = 1e-9 * (hi[axis] - lo[axis])
                    + 64. * f64::EPSILON * mag
                    + 8. * s.weld_tolerance_m * (1. + ratio[axis].abs());
                lo[axis] -= padding;
                hi[axis] += padding;
                if !lo[axis].is_finite() || !hi[axis].is_finite() {
                    return Err("VOXEL_INDEX_NUMERIC_INVALID".into());
                }
            }
            boxes.push(Bound {
                id,
                min: lo,
                max: hi,
            });
        }
        let mut tree = Self {
            major,
            axes,
            ratio,
            boxes,
            nodes: Vec::new(),
        };
        let end = tree.boxes.len();
        tree.build_node(0, end)?;
        Ok(tree)
    }
    fn build_node(&mut self, start: usize, end: usize) -> Result<usize, String> {
        if start >= end {
            return Err("VOXEL_INDEX_INVALID".into());
        }
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for b in &self.boxes[start..end] {
            for axis in 0..2 {
                min[axis] = min[axis].min(b.min[axis]);
                max[axis] = max[axis].max(b.max[axis]);
            }
        }
        let id = self.nodes.len();
        self.nodes.push(Node {
            min,
            max,
            start,
            end,
            children: None,
        });
        if end - start > LEAF {
            let axis = usize::from(max[1] - min[1] > max[0] - min[0]);
            self.boxes[start..end].sort_unstable_by(|a, b| {
                let center_a = a.min[axis] * 0.5 + a.max[axis] * 0.5;
                let center_b = b.min[axis] * 0.5 + b.max[axis] * 0.5;
                center_a.total_cmp(&center_b).then(a.id.cmp(&b.id))
            });
            let mid = start + (end - start) / 2;
            let left = self.build_node(start, mid)?;
            let right = self.build_node(mid, end)?;
            self.nodes[id].children = Some((left, right));
        }
        Ok(id)
    }
    fn query(
        &self,
        point: [f64; 3],
        work: &mut usize,
        candidate_tests: &mut usize,
    ) -> Result<Vec<usize>, String> {
        let p = [
            point[self.axes[0]] - point[self.major] * self.ratio[0],
            point[self.axes[1]] - point[self.major] * self.ratio[1],
        ];
        if p.iter().any(|x| !x.is_finite()) {
            return Err("VOXEL_INDEX_NUMERIC_INVALID".into());
        }
        let mut out = Vec::new();
        let mut stack = vec![0usize];
        while let Some(id) = stack.pop() {
            *work = work.checked_add(1).ok_or("VOXEL_INDEX_WORK_LIMIT")?;
            if *work > MAX_WORK {
                return Err("VOXEL_INDEX_WORK_LIMIT".into());
            }
            let node = &self.nodes[id];
            if (0..2).any(|i| p[i] < node.min[i] || p[i] > node.max[i]) {
                continue;
            }
            if let Some((a, b)) = node.children {
                stack.push(a);
                stack.push(b);
            } else {
                for bound in &self.boxes[node.start..node.end] {
                    *work = work.checked_add(1).ok_or("VOXEL_INDEX_WORK_LIMIT")?;
                    if *work > MAX_WORK {
                        return Err("VOXEL_INDEX_WORK_LIMIT".into());
                    }
                    if (0..2).all(|i| p[i] >= bound.min[i] && p[i] <= bound.max[i]) {
                        out.push(bound.id);
                    }
                }
            }
        }
        *candidate_tests = candidate_tests
            .checked_add(out.len())
            .ok_or("VOXEL_INDEX_WORK_LIMIT")?;
        *work = work
            .checked_add(out.len())
            .ok_or("VOXEL_INDEX_WORK_LIMIT")?;
        if *work > MAX_WORK {
            return Err("VOXEL_INDEX_WORK_LIMIT".into());
        }
        out.sort_unstable();
        Ok(out)
    }
}
impl Index {
    pub fn new(s: &SurfaceInspection) -> Result<Self, String> {
        if s.triangles.is_empty()
            || s.triangles.len() > 100_000
            || s.points_m.len() > 100_000
            || !s.weld_tolerance_m.is_finite()
            || s.weld_tolerance_m < 0.
        {
            return Err("VOXEL_INDEX_INPUT_LIMIT".into());
        }
        let mut trees = Vec::with_capacity(4);
        for d in DIRECTIONS {
            trees.push(Tree::build(s, d)?);
        }
        Ok(Self {
            trees,
            work: s.triangles.len() * 4,
            candidate_tests: 0,
        })
    }
    pub fn candidates(&mut self, direction: usize, p: [f64; 3]) -> Result<Vec<usize>, String> {
        self.trees[direction].query(p, &mut self.work, &mut self.candidate_tests)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn hierarchy_queries_match_direct_box_scan() {
        let boxes: Vec<_> = (0..97)
            .map(|id| {
                let x = (id % 11) as f64 / 7.;
                let y = (id / 11) as f64 / 9.;
                Bound {
                    id,
                    min: [x - 0.03 * (id % 4) as f64, y],
                    max: [x + 0.4, y + 0.25],
                }
            })
            .collect();
        let mut tree = Tree {
            major: 0,
            axes: [1, 2],
            ratio: [0., 0.],
            boxes,
            nodes: Vec::new(),
        };
        tree.build_node(0, tree.boxes.len()).unwrap();
        for x in 0..25 {
            for y in 0..20 {
                let p = [x as f64 / 13., y as f64 / 17.];
                let mut expected: Vec<_> = tree
                    .boxes
                    .iter()
                    .filter(|b| (0..2).all(|i| p[i] >= b.min[i] && p[i] <= b.max[i]))
                    .map(|b| b.id)
                    .collect();
                expected.sort_unstable();
                assert_eq!(
                    tree.query([0., p[0], p[1]], &mut 0, &mut 0).unwrap(),
                    expected
                );
            }
        }
    }
    #[test]
    fn traversal_work_limit_is_enforced_before_returning_candidates() {
        let tree = Tree {
            major: 0,
            axes: [1, 2],
            ratio: [0., 0.],
            boxes: vec![Bound {
                id: 0,
                min: [0., 0.],
                max: [1., 1.],
            }],
            nodes: vec![Node {
                min: [0., 0.],
                max: [1., 1.],
                start: 0,
                end: 1,
                children: None,
            }],
        };
        let mut work = MAX_WORK;
        let mut candidates = 0;
        assert!(
            matches!(tree.query([0.,0.5,0.5],&mut work,&mut candidates),Err(ref e) if e=="VOXEL_INDEX_WORK_LIMIT")
        );
        assert_eq!(candidates, 0);
        let mut work = 0;
        let selected = tree
            .query([0., 0.5, 0.5], &mut work, &mut candidates)
            .unwrap();
        assert_eq!(selected, vec![0]);
        assert_eq!(work, 3);
        assert_eq!(candidates, 1);
    }
}
