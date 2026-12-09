//! Tagged mesh welding, fold cancellation and open-side T-junction stitching.
//!
//! Moved from SolidCraft's 3MF export geometry. Source ordering, first-match welding,
//! triangle tags and the eight bounded splitting passes retain that implementation's behavior.
//! This is a source/display mesh operation, not a certificate of native CAD geometry.
//!
//! Deviations: no SMLib counterpart. No recursion. Open-side search remains capped at
//! 200,000 sides; spatial-cell span overflow selects the same full-candidate search.

use std::collections::HashMap;

use crate::Vec3;

/// Welded positions and triangles with one retained source tag per triangle.
pub type TaggedMesh = (Vec<Vec3>, Vec<[u32; 3]>, Vec<u32>);
/// A tagged mesh and each supplied polyline's welded vertex indices.
pub type TaggedMeshLines = (Vec<Vec3>, Vec<[u32; 3]>, Vec<u32>, Vec<Vec<u32>>);

/// Make a tessellation watertight: merge vertices closer than `eps` and split triangles at
/// vertices lying on their open sides (T-junctions between separately meshed faces).
pub fn weld(positions: &[Vec3], triangles: &[[u32; 3]], eps: f64) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let (v, t, _) = weld_tagged(positions, triangles, &[], eps);
    (v, t)
}

/// [`weld`] keeping a tag per triangle (pieces of a split triangle keep its tag; missing tags
/// are 0).
pub fn weld_tagged(
    positions: &[Vec3],
    triangles: &[[u32; 3]],
    tags: &[u32],
    eps: f64,
) -> TaggedMesh {
    let (verts, tris, tags, _) = weld_tagged_lines(positions, triangles, tags, eps, &[]);
    (verts, tris, tags)
}

/// [`weld_tagged`], and each of `lines` (polylines on the mesh, such as its B-rep edges) as the
/// welded vertices along it, in order, the vertices T-junction splits put on its sides included.
/// A line with a point no vertex is welded to is empty.
pub fn weld_tagged_lines(
    positions: &[Vec3],
    triangles: &[[u32; 3]],
    tags: &[u32],
    eps: f64,
    lines: &[Vec<Vec3>],
) -> TaggedMeshLines {
    // Merge on a grid of cell `eps` (a vertex joins one already in its own or a neighbour cell).
    let cell = |p: Vec3| {
        [
            (p.x / eps).round() as i64,
            (p.y / eps).round() as i64,
            (p.z / eps).round() as i64,
        ]
    };
    let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    let mut verts: Vec<Vec3> = Vec::new();
    let mut remap = Vec::new();
    for p in positions {
        let c = cell(*p);
        let mut found = None;
        'search: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    for &i in grid
                        .get(&[
                            c[0].saturating_add(dx),
                            c[1].saturating_add(dy),
                            c[2].saturating_add(dz),
                        ])
                        .into_iter()
                        .flatten()
                    {
                        if verts.get(i as usize).is_some_and(|q| q.distance(*p) <= eps) {
                            found = Some(i);
                            break 'search;
                        }
                    }
                }
            }
        }
        let i = if let Some(i) = found {
            i
        } else {
            let i = u32::try_from(verts.len()).unwrap_or(u32::MAX);
            verts.push(*p);
            grid.entry(c).or_default().push(i);
            i
        };
        remap.push(i);
    }
    // The lines' points: the vertex each was welded to.
    let find = |p: &Vec3| -> Option<u32> {
        let c = cell(*p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    for &i in grid
                        .get(&[
                            c[0].saturating_add(dx),
                            c[1].saturating_add(dy),
                            c[2].saturating_add(dz),
                        ])
                        .into_iter()
                        .flatten()
                    {
                        if verts.get(i as usize).is_some_and(|q| q.distance(*p) <= eps) {
                            return Some(i);
                        }
                    }
                }
            }
        }
        None
    };
    let mut paths: Vec<Vec<u32>> = lines
        .iter()
        .map(|l| {
            l.iter()
                .map(find)
                .collect::<Option<Vec<u32>>>()
                .unwrap_or_default()
        })
        .collect();
    for path in &mut paths {
        path.dedup();
    }
    // Every split side, with the vertices put on it (from its start).
    let mut split_sides: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    let (tris, tags): (Vec<[u32; 3]>, Vec<u32>) = triangles
        .iter()
        .enumerate()
        .filter_map(|(k, t)| {
            let (a, b, c) = (
                *remap.get(t[0] as usize)?,
                *remap.get(t[1] as usize)?,
                *remap.get(t[2] as usize)?,
            );
            (a != b && b != c && c != a).then_some(([a, b, c], tags.get(k).copied().unwrap_or(0)))
        })
        .unzip();
    // Folds first: while one is there its sides look matched, so a surface side running along
    // it would not be split at the vertices on it and would stay open once the fold goes.
    let (mut tris, mut tags) = cancel_folds(tris, tags);
    // T-junctions: split open sides at open-side vertices lying on them.
    for pass in 0..8 {
        // A split can make a fold too (a piece of a split triangle on the same vertices as another,
        // the other way round): drop it before the next search, for the same reason as above.
        if pass > 0 {
            (tris, tags) = cancel_folds(tris, tags);
        }
        let mut half: HashMap<(u32, u32), usize> = HashMap::new();
        for t in &tris {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *half.entry((a, b)).or_default() += 1;
            }
        }
        let open: Vec<(u32, u32)> = half
            .keys()
            .filter(|(a, b)| !half.contains_key(&(*b, *a)))
            .copied()
            .collect();
        if open.is_empty() || open.len() > 200_000 {
            break;
        }
        let mut cand: Vec<u32> = open.iter().flat_map(|(a, b)| [*a, *b]).collect();
        cand.sort_unstable();
        cand.dedup();
        let near = SideGrid::new(&cand, &verts, &open, eps);
        let mut around = Vec::new();
        // Vertices on each open side, ordered from its start.
        let mut splits: HashMap<(u32, u32), Vec<(f64, u32)>> = HashMap::new();
        for &(a, b) in &open {
            let (Some(pa), Some(pb)) = (verts.get(a as usize), verts.get(b as usize)) else {
                continue;
            };
            let d = *pb - *pa;
            let l2 = d.dot(d);
            if l2.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
                continue;
            }
            // The open-side vertices near the side, in the order of `cand`; all of them when the
            // grid cannot narrow it down.
            let looked = near
                .as_ref()
                .is_some_and(|g| g.around(*pa, *pb, cand.len(), &mut around));
            let mut on: Vec<(f64, u32)> = if looked {
                around.as_slice()
            } else {
                cand.as_slice()
            }
            .iter()
            .filter(|v| **v != a && **v != b)
            .filter_map(|v| {
                let p = *verts.get(*v as usize)?;
                let t = (p - *pa).dot(d) / l2;
                (t > 1e-9 && t < 1.0 - 1e-9 && (*pa + d * t).distance(p) <= eps * 4.0)
                    .then_some((t, *v))
            })
            .collect();
            if !on.is_empty() {
                on.sort_by(|x, y| x.0.total_cmp(&y.0));
                splits.insert((a, b), on);
            }
        }
        if splits.is_empty() {
            break;
        }
        for (side, on) in &splits {
            split_sides.insert(*side, on.iter().map(|(_, v)| *v).collect());
        }
        let mut next = Vec::new();
        let mut next_tags = Vec::new();
        for (t, tag) in tris.iter().zip(&tags) {
            // Rotate so the split side (if any) is (t0, t1); split one side per pass.
            let rot = [[t[0], t[1], t[2]], [t[1], t[2], t[0]], [t[2], t[0], t[1]]];
            if let Some((r, s)) = rot
                .iter()
                .find_map(|r| splits.get(&(r[0], r[1])).map(|s| (r, s)))
            {
                let mut prev = r[0];
                for (_, v) in s {
                    next.push([prev, *v, r[2]]);
                    next_tags.push(*tag);
                    prev = *v;
                }
                next.push([prev, r[1], r[2]]);
                next_tags.push(*tag);
            } else {
                next.push(*t);
                next_tags.push(*tag);
            }
        }
        tris = next;
        tags = next_tags;
    }
    let (tris, tags) = cancel_folds(tris, tags);
    if !split_sides.is_empty() {
        for path in &mut paths {
            *path = expand_splits(path, &split_sides);
        }
    }
    (verts, tris, tags, paths)
}

/// `path` with the vertices splits put on its sides (either way round) inserted, splits of
/// splits too (each pass of [`weld_tagged_lines`] splits a side at most once more).
fn expand_splits(path: &[u32], splits: &HashMap<(u32, u32), Vec<u32>>) -> Vec<u32> {
    let mut out: Vec<u32> = path.to_vec();
    for _ in 0..8 {
        let mut next = Vec::new();
        let mut changed = false;
        for (k, v) in out.iter().enumerate() {
            if let Some(prev) = k.checked_sub(1).and_then(|k| out.get(k)) {
                if let Some(on) = splits.get(&(*prev, *v)) {
                    next.extend(on.iter().copied());
                    changed = true;
                } else if let Some(on) = splits.get(&(*v, *prev)) {
                    next.extend(on.iter().rev().copied());
                    changed = true;
                }
            }
            next.push(*v);
        }
        out = next;
        if !changed {
            break;
        }
    }
    out
}

/// Drops each pair of triangles on the same three vertices that run opposite ways: a fold of no
/// area, left where welding collapsed a face's sliver triangles (thinner than the weld distance)
/// onto their neighbours. Each side of the pair is then used once more each way than the surface
/// needs, so the mesh is not manifold there; without the pair every side keeps one use each way.
/// Copies running the same way are kept: dropping one of them could open the mesh.
fn cancel_folds(tris: Vec<[u32; 3]>, tags: Vec<u32>) -> (Vec<[u32; 3]>, Vec<u32>) {
    let key = |t: &[u32; 3]| {
        let mut k = *t;
        k.sort_unstable();
        k
    };
    // The same cycle (one way round) whatever corner it starts at.
    let turn = |&[a, b, c]: &[u32; 3]| {
        if a <= b && a <= c {
            [a, b, c]
        } else if b <= c {
            [b, c, a]
        } else {
            [c, a, b]
        }
    };
    let mut by: HashMap<[u32; 3], Vec<usize>> = HashMap::new();
    for (i, t) in tris.iter().enumerate() {
        by.entry(key(t)).or_default().push(i);
    }
    let mut dropped: Vec<bool> = tris.iter().map(|_| false).collect();
    let mut any = false;
    for group in by.values().filter(|g| g.len() > 1) {
        let Some(&first) = group.first() else {
            continue;
        };
        let Some(one_way) = tris.get(first).map(turn) else {
            continue;
        };
        let (fwd, back): (Vec<usize>, Vec<usize>) = group
            .iter()
            .partition(|&&i| tris.get(i).map(turn) == Some(one_way));
        // Paired from the last ones, so where a surface triangle and a fold share vertices the
        // first one (the surface's, meshed before) is kept in its place.
        for (a, b) in fwd.iter().rev().zip(back.iter().rev()) {
            for i in [*a, *b] {
                if let Some(d) = dropped.get_mut(i) {
                    *d = true;
                    any = true;
                }
            }
        }
    }
    if !any {
        return (tris, tags);
    }
    let keep = |i: usize| !dropped.get(i).copied().unwrap_or(false);
    let tags = if tags.len() == tris.len() {
        tags.into_iter()
            .enumerate()
            .filter(|(i, _)| keep(*i))
            .map(|(_, t)| t)
            .collect()
    } else {
        tags
    };
    let tris = tris
        .into_iter()
        .enumerate()
        .filter(|(i, _)| keep(*i))
        .map(|(_, t)| t)
        .collect();
    (tris, tags)
}

/// The vertices of open sides binned on a grid, so the search for the vertices lying on a side
/// looks only in the cells around it rather than at every open-side vertex: on a finely meshed
/// body there are tens of thousands of open sides, and comparing each with every vertex took
/// seconds to minutes.
///
/// A vertex found is one the full search could find (within `4 * eps` of the side, between its
/// ends), so a side's box widened by more than that and its rounding holds all of them; the
/// vertices come out in ascending order, as the full search goes through them, so the splits
/// are the same, in the same order.
struct SideGrid {
    /// The edge of a cell: the mean length of the open sides, so a side spans a few cells.
    size: f64,
    /// The weld distance; a vertex on a side lies within `4 * eps` of it.
    eps: f64,
    cells: HashMap<[i64; 3], Vec<u32>>,
}

impl SideGrid {
    /// The grid of `cand` (ascending vertex indices); `None` when the sides have no usable
    /// length (then every side looks at every vertex, as before).
    fn new(cand: &[u32], verts: &[Vec3], open: &[(u32, u32)], eps: f64) -> Option<SideGrid> {
        let lengths: Vec<f64> = open
            .iter()
            .filter_map(|(a, b)| Some(verts.get(*a as usize)?.distance(*verts.get(*b as usize)?)))
            .filter(|l| l.is_finite())
            .collect();
        let mean = lengths.iter().sum::<f64>() / lengths.len().max(1) as f64;
        let size = mean.max(eps * 8.0);
        if !(size.is_finite() && size > 0.0) {
            return None;
        }
        let mut grid = SideGrid {
            size,
            eps,
            cells: HashMap::new(),
        };
        for &v in cand {
            // A vertex that is not finite never lies on a finite side (its projection is NaN or
            // infinite), so it is left out of the grid.
            let Some(p) = verts
                .get(v as usize)
                .copied()
                .filter(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
            else {
                continue;
            };
            grid.cells.entry(grid.cell(p)).or_default().push(v);
        }
        Some(grid)
    }

    /// The cell of a point. Saturating casts keep the order of the coordinates, so a point
    /// inside a box falls in a cell between the cells of the box's corners.
    fn cell(&self, p: Vec3) -> [i64; 3] {
        [
            (p.x / self.size).floor() as i64,
            (p.y / self.size).floor() as i64,
            (p.z / self.size).floor() as i64,
        ]
    }

    /// The vertices in the cells around the side from `a` to `b`, ascending, into `out`. False
    /// when the side is not finite or its box covers more than `most` cells: looking at every
    /// vertex is then no slower.
    fn around(&self, a: Vec3, b: Vec3, most: usize, out: &mut Vec<u32>) -> bool {
        out.clear();
        let lo = Vec3::new(a.x.min(b.x), a.y.min(b.y), a.z.min(b.z));
        let hi = Vec3::new(a.x.max(b.x), a.y.max(b.y), a.z.max(b.z));
        let big = [lo.x, lo.y, lo.z, hi.x, hi.y, hi.z]
            .iter()
            .fold(0.0_f64, |m, x| m.max(x.abs()));
        // Twice the reach of `4 * eps`, plus far more than the rounding of the coordinates.
        let reach = 8.0 * self.eps + big * 1e-9;
        if !(big.is_finite() && reach.is_finite()) {
            return false;
        }
        let r = Vec3::new(reach, reach, reach);
        let [x0, y0, z0] = self.cell(lo - r);
        let [x1, y1, z1] = self.cell(hi + r);
        let span = |lo: i64, hi: i64| i128::from(hi) - i128::from(lo) + 1;
        let cells = span(x0, x1)
            .checked_mul(span(y0, y1))
            .and_then(|xy| xy.checked_mul(span(z0, z1)));
        if cells.is_none_or(|cells| cells > most as i128) {
            return false;
        }
        for x in x0..=x1 {
            for y in y0..=y1 {
                for z in z0..=z1 {
                    out.extend(self.cells.get(&[x, y, z]).into_iter().flatten());
                }
            }
        }
        out.sort_unstable();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_retained_vertex_wins_without_transitive_welding() {
        let positions = [
            Vec3::ZERO,
            Vec3::new(0.15, 0.0, 0.0),
            Vec3::new(0.075, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
        ];
        // The two first candidates are retained before the third point is visited.
        // Only the third is used by the triangle, exposing which candidate won.
        let triangles = [[2, 3, 4]];
        let (vertices, triangles, tags) = weld_tagged(&positions, &triangles, &[30], 0.1);
        assert_eq!(
            vertices,
            vec![positions[0], positions[1], positions[3], positions[4]]
        );
        assert_eq!(triangles, [[0, 2, 3]]);
        assert_eq!(tags, [30]);
    }

    #[test]
    fn t_junction_splits_keep_source_tags_and_polyline_order() {
        let positions = [
            Vec3::ZERO,
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, -1.0, 0.0),
            Vec3::new(2.0, -1.0, 0.0),
        ];
        let triangles = [[0, 1, 2], [3, 4, 5]];
        let lines = [
            vec![positions[0], positions[1]],
            vec![positions[1], positions[0]],
        ];
        let (vertices, triangles, tags, paths) =
            weld_tagged_lines(&positions, &triangles, &[7, 9], 1e-7, &lines);
        assert_eq!(vertices, positions);
        assert_eq!(triangles, [[0, 3, 2], [3, 1, 2], [3, 4, 5]]);
        assert_eq!(tags, [7, 7, 9]);
        assert_eq!(paths, [vec![0, 3, 1], vec![1, 3, 0]]);
    }

    #[test]
    fn opposite_folds_keep_the_first_source_triangle_and_tag() {
        let positions = [
            Vec3::ZERO,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ];
        let triangles = [[0, 1, 2], [1, 2, 0], [0, 2, 1]];
        let (_, triangles, tags) = weld_tagged(&positions, &triangles, &[10, 11, 12], 1e-7);
        assert_eq!(triangles, [[0, 1, 2]]);
        assert_eq!(tags, [10]);
    }

    #[test]
    fn invalid_and_collapsed_indices_are_dropped_and_missing_tags_default_to_zero() {
        let positions = [
            Vec3::ZERO,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ];
        let triangles = [[0, 1, 2], [0, 0, 2], [0, 1, 99], [2, 0, 1]];
        let (_, triangles, tags) = weld_tagged(&positions, &triangles, &[7], 1e-7);
        assert_eq!(triangles, [[0, 1, 2], [2, 0, 1]]);
        assert_eq!(tags, [7, 0]);
    }

    #[test]
    fn far_from_origin_welding_keeps_the_tetrahedron() {
        let origin = Vec3::new(1e12, 0.0, 0.0);
        let positions = [
            origin,
            origin + Vec3::new(0.1, 0.0, 0.0),
            origin + Vec3::new(0.0, 0.1, 0.0),
            origin + Vec3::new(0.0, 0.0, 0.1),
        ];
        let triangles = [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]];
        let (vertices, welded) = weld(&positions, &triangles, 1e-7);
        assert_eq!(vertices, positions);
        assert_eq!(welded, triangles);
    }

    #[test]
    fn an_extreme_cell_span_uses_the_full_candidate_search() {
        let grid = SideGrid {
            size: 1.0,
            eps: 1e-7,
            cells: HashMap::new(),
        };
        let mut out = vec![1];
        assert!(!grid.around(
            Vec3::new(-1e300, -1e300, -1e300),
            Vec3::new(1e300, 1e300, 1e300),
            10,
            &mut out
        ));
        assert!(out.is_empty());
    }
}
