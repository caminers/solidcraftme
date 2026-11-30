//! Cell classification from closed meshes (mesh pipeline). See SPEC.md.
//!
//! Precedence, highest first:
//! 1. Preserve: the centre is inside a preserve body, or a preserve triangle
//!    enters the cell (triangle/box SAT). A corner strictly inside a body needs
//!    no separate test: either the whole cell is inside, so the centre is, or
//!    the boundary crosses the cell, so a triangle enters it. Testing corners
//!    directly would also add a layer on faces that sit on a grid plane,
//!    depending on the ray offset and so on the orientation.
//! 2. Obstacle: the centre or a corner is inside an obstacle or within the
//!    dilation of its triangles.
//! 3. Design: the centre is inside a design body.
//! 4. Outside.
//!
//! Inside tests are scanline parity along X, one row per (j, k), computed in
//! parallel and collected in order. The sample lattice is offset by small fixed
//! irrational fractions of h, so a face on a grid plane cannot graze it.
use crate::grid::{CellClass, StructuredGrid};
use gendesign_meshops::TriMesh;
use gendesign_meshops::spatial::TriBvh;
use rayon::prelude::*;
use serde::Serialize;
use std::time::Instant;

/// Lattice offsets as fractions of h: (sqrt 5 - 2, sqrt 2 - 1, sqrt 3 - 1) / 1000.
const OFFSET: [f64; 3] = [2.360_679_775e-4, 4.142_135_624e-4, 7.320_508_076e-4];
/// Attempts on a row whose crossing count is odd (a ray through round-off).
const ROW_ATTEMPTS: usize = 4;
/// Rows a triangle is binned to reach past its box, in h; covers every attempt.
const ROW_MARGIN: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lattice {
    Centres,
    Nodes,
}

impl Lattice {
    fn counts(self, grid: &StructuredGrid) -> [usize; 3] {
        let d = grid.dims();
        match self {
            Lattice::Centres => d,
            Lattice::Nodes => d.map(|n| n + 1),
        }
    }
    fn offset(self) -> f64 {
        match self {
            Lattice::Centres => 0.5,
            Lattice::Nodes => 0.0,
        }
    }
}

/// Which side of the directed edge a→b the (y, z) point is on. The sign is
/// exactly antisymmetric in the edge direction and breaks exact zeros by a
/// symbolic shift of the point, so triangles sharing an edge agree.
fn edge_side(a: [f64; 3], b: [f64; 3], p: [f64; 2]) -> (bool, f64) {
    let key = |v: [f64; 3]| (v[1], v[2], v[0]);
    let less = {
        let (ka, kb) = (key(a), key(b));
        ka.0.total_cmp(&kb.0)
            .then(ka.1.total_cmp(&kb.1))
            .then(ka.2.total_cmp(&kb.2))
            .is_lt()
    };
    let (l, h) = if less { (a, b) } else { (b, a) };
    let d = (h[1] - l[1]) * (p[1] - l[2]) - (h[2] - l[2]) * (p[0] - l[1]);
    let positive = if d != 0.0 {
        d > 0.0
    } else if h[2] != l[2] {
        h[2] < l[2]
    } else {
        true
    };
    if less { (positive, d) } else { (!positive, -d) }
}

/// X of the crossing of the ray at (y, z) with a triangle, if it crosses.
fn crossing(c: &[[f64; 3]; 3], p: [f64; 2]) -> Option<f64> {
    let (s0, d0) = edge_side(c[1], c[2], p);
    let (s1, d1) = edge_side(c[2], c[0], p);
    let (s2, d2) = edge_side(c[0], c[1], p);
    if s0 != s1 || s1 != s2 {
        return None;
    }
    let sum = d0 + d1 + d2;
    Some(if sum != 0.0 {
        (d0 * c[0][0] + d1 * c[1][0] + d2 * c[2][0]) / sum
    } else {
        (c[0][0] + c[1][0] + c[2][0]) / 3.0
    })
}

/// Per-point inside mask on a lattice, x-fastest. `mesh` must be closed.
pub fn inside_mask(
    grid: &StructuredGrid,
    mesh: &TriMesh,
    lattice: Lattice,
) -> Result<Vec<bool>, String> {
    let [na, nb, nc] = lattice.counts(grid);
    let h = grid.h_mm;
    let off = lattice.offset();
    let y0 = grid.origin_mm[1] + (off + OFFSET[1]) * h;
    let z0 = grid.origin_mm[2] + (off + OFFSET[2]) * h;
    let corners: Vec<[[f64; 3]; 3]> = mesh
        .triangles
        .iter()
        .map(|t| t.map(|v| mesh.positions[v as usize]))
        .collect();
    // Triangles per row; ascending triangle index within a row.
    let mut bins: Vec<Vec<u32>> = vec![Vec::new(); nb * nc];
    let index_range = |lo: f64, hi: f64, origin: f64, n: usize| -> Option<(usize, usize)> {
        let a = ((lo - origin) / h - ROW_MARGIN).ceil();
        let b = ((hi - origin) / h + ROW_MARGIN).floor();
        if b < 0.0 || a > (n - 1) as f64 || a > b {
            return None;
        }
        Some((a.max(0.0) as usize, (b as usize).min(n - 1)))
    };
    for (t, c) in corners.iter().enumerate() {
        let lo = |a: usize| c[0][a].min(c[1][a]).min(c[2][a]);
        let hi = |a: usize| c[0][a].max(c[1][a]).max(c[2][a]);
        let (Some((j0, j1)), Some((k0, k1))) = (
            index_range(lo(1), hi(1), y0, nb),
            index_range(lo(2), hi(2), z0, nc),
        ) else {
            continue;
        };
        for k in k0..=k1 {
            for j in j0..=j1 {
                bins[j + nb * k].push(t as u32);
            }
        }
    }
    let x0 = grid.origin_mm[0] + (off + OFFSET[0]) * h;
    let mut mask = vec![false; na * nb * nc];
    mask.par_chunks_mut(na)
        .enumerate()
        .try_for_each(|(row, out)| -> Result<(), String> {
            let (j, k) = (row % nb, row / nb);
            let mut xs: Vec<f64> = Vec::new();
            for attempt in 0..ROW_ATTEMPTS {
                let scale = attempt as f64;
                let p = [
                    y0 + j as f64 * h + scale * OFFSET[1] * h,
                    z0 + k as f64 * h + scale * OFFSET[2] * h,
                ];
                xs.clear();
                xs.extend(
                    bins[row]
                        .iter()
                        .filter_map(|&t| crossing(&corners[t as usize], p)),
                );
                if xs.len().is_multiple_of(2) {
                    xs.sort_unstable_by(f64::total_cmp);
                    let mut next = 0;
                    for (i, v) in out.iter_mut().enumerate() {
                        let x = x0 + i as f64 * h;
                        while next < xs.len() && xs[next] < x {
                            next += 1;
                        }
                        *v = next % 2 == 1;
                    }
                    return Ok(());
                }
            }
            Err(format!(
                "CLASSIFY_ODD_CROSSINGS: row j={j} k={k}: the mesh is not closed along this ray"
            ))
        })?;
    Ok(mask)
}

/// Triangle/box overlap by separating axes (Akenine-Moller). Touching counts,
/// so pass a slightly shrunken `half` to ignore faces on the box boundary.
pub fn triangle_box_overlap(tri: &[[f64; 3]; 3], centre: [f64; 3], half: f64) -> bool {
    let v = tri.map(|p| [p[0] - centre[0], p[1] - centre[1], p[2] - centre[2]]);
    if (0..3).any(|a| {
        let lo = v[0][a].min(v[1][a]).min(v[2][a]);
        let hi = v[0][a].max(v[1][a]).max(v[2][a]);
        lo > half || hi < -half
    }) {
        return false;
    }
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let e = [sub(v[1], v[0]), sub(v[2], v[1]), sub(v[0], v[2])];
    for edge in &e {
        // Axes unit_i x edge.
        for axis in [
            [0.0, -edge[2], edge[1]],
            [edge[2], 0.0, -edge[0]],
            [-edge[1], edge[0], 0.0],
        ] {
            let d = |p: [f64; 3]| axis[0] * p[0] + axis[1] * p[1] + axis[2] * p[2];
            let (a, b, c) = (d(v[0]), d(v[1]), d(v[2]));
            let r = half * (axis[0].abs() + axis[1].abs() + axis[2].abs());
            if a.min(b).min(c) > r || a.max(b).max(c) < -r {
                return false;
            }
        }
    }
    let n = [
        e[0][1] * e[1][2] - e[0][2] * e[1][1],
        e[0][2] * e[1][0] - e[0][0] * e[1][2],
        e[0][0] * e[1][1] - e[0][1] * e[1][0],
    ];
    let d = n[0] * v[0][0] + n[1] * v[0][1] + n[2] * v[0][2];
    d.abs() <= half * (n[0].abs() + n[1].abs() + n[2].abs())
}

/// Cells that a triangle of `mesh` enters, as a mask.
fn mark_triangle_cells(grid: &StructuredGrid, mesh: &TriMesh, mask: &mut [bool]) {
    let h = grid.h_mm;
    let dims = grid.dims();
    let half = 0.5 * h - 1e-6 * h;
    let hits: Vec<Vec<usize>> =
        mesh.triangles
            .par_chunks(256)
            .map(|chunk| {
                let mut out = Vec::new();
                for t in chunk {
                    let c = t.map(|v| mesh.positions[v as usize]);
                    let mut range = [(0usize, 0usize); 3];
                    let mut outside = false;
                    for a in 0..3 {
                        let lo = c[0][a].min(c[1][a]).min(c[2][a]);
                        let hi = c[0][a].max(c[1][a]).max(c[2][a]);
                        let i0 = ((lo - grid.origin_mm[a]) / h).floor();
                        let i1 = ((hi - grid.origin_mm[a]) / h).floor();
                        if i1 < -1.0 || i0 >= dims[a] as f64 {
                            outside = true;
                            break;
                        }
                        range[a] = (
                            i0.max(0.0) as usize,
                            (i1.max(0.0) as usize).min(dims[a] - 1),
                        );
                    }
                    if outside {
                        continue;
                    }
                    for k in range[2].0..=range[2].1 {
                        for j in range[1].0..=range[1].1 {
                            for i in range[0].0..=range[0].1 {
                                let centre = [i, j, k].iter().enumerate().fold(
                                    [0.0; 3],
                                    |mut m, (a, &n)| {
                                        m[a] = grid.origin_mm[a] + (n as f64 + 0.5) * h;
                                        m
                                    },
                                );
                                if triangle_box_overlap(&c, centre, half) {
                                    out.push(grid.cell(i, j, k));
                                }
                            }
                        }
                    }
                }
                out
            })
            .collect();
    for list in hits {
        for e in list {
            mask[e] = true;
        }
    }
}

pub struct MeshDomain<'a> {
    pub design: &'a [&'a TriMesh],
    pub preserve: &'a [&'a TriMesh],
    pub obstacles: &'a [&'a TriMesh],
    pub dilation_mm: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ClassifyTiming {
    pub scanline_s: f64,
    pub triangle_s: f64,
    pub distance_s: f64,
    pub total_s: f64,
}

pub struct MeshClassification {
    pub classes: Vec<CellClass>,
    /// Cells that would be Design if obstacles were not dilated.
    pub dilation_removed_cells: usize,
    pub timing: ClassifyTiming,
}

/// An obstacle's BVH and bounding box.
struct ObstacleIndex {
    bvh: TriBvh,
    lo: [f64; 3],
    hi: [f64; 3],
}

/// Inside-or-near flags for one lattice: bit 0 strictly inside an obstacle
/// (farther than `eps` from its surface), bit 1 within the dilation.
fn obstacle_flags(
    grid: &StructuredGrid,
    lattice: Lattice,
    obstacles: &[ObstacleIndex],
    inside: &[Vec<bool>],
    dilation: f64,
) -> Vec<u8> {
    let [na, nb, nc] = lattice.counts(grid);
    let off = lattice.offset();
    let (h, origin) = (grid.h_mm, grid.origin_mm);
    let eps = 1e-6 * h;
    // Absorbs the round-off of the distance, so symmetric points stay tied.
    let limit = dilation + 1e-9 * h;
    (0..na * nb * nc)
        .into_par_iter()
        .map(|n| {
            let ijk = [n % na, (n / na) % nb, n / (na * nb)];
            let p = [0, 1, 2].map(|a| origin[a] + (ijk[a] as f64 + off) * h);
            let mut flags = 0u8;
            for (b, ObstacleIndex { bvh, lo, hi }) in obstacles.iter().enumerate() {
                if inside[b][n] && bvh.closest_within(p, eps).is_none() {
                    flags |= 1;
                }
                if flags & 2 == 0
                    && dilation > 0.0
                    && (0..3).all(|a| p[a] >= lo[a] - limit && p[a] <= hi[a] + limit)
                    && bvh.closest_within(p, limit).is_some()
                {
                    flags |= 2;
                }
            }
            flags
        })
        .collect()
}

pub fn classify(grid: &StructuredGrid, domain: &MeshDomain) -> Result<MeshClassification, String> {
    let t0 = Instant::now();
    let union_inside = |bodies: &[&TriMesh]| -> Result<Vec<bool>, String> {
        let mut out = vec![false; grid.cells()];
        for b in bodies {
            for (o, v) in out.iter_mut().zip(inside_mask(grid, b, Lattice::Centres)?) {
                *o |= v;
            }
        }
        Ok(out)
    };
    let mut preserve = union_inside(domain.preserve)?;
    let design = union_inside(domain.design)?;
    let mut obstacle_centres = Vec::new();
    let mut obstacle_nodes = Vec::new();
    for b in domain.obstacles {
        obstacle_centres.push(inside_mask(grid, b, Lattice::Centres)?);
        obstacle_nodes.push(inside_mask(grid, b, Lattice::Nodes)?);
    }
    let scanline_s = t0.elapsed().as_secs_f64();

    let t1 = Instant::now();
    for b in domain.preserve {
        mark_triangle_cells(grid, b, &mut preserve);
    }
    let triangle_s = t1.elapsed().as_secs_f64();

    let t2 = Instant::now();
    let obstacles: Vec<_> = domain
        .obstacles
        .iter()
        .map(|m| {
            let (lo, hi) = m.bbox().unwrap_or(([0.0; 3], [0.0; 3]));
            ObstacleIndex {
                bvh: TriBvh::new(m),
                lo,
                hi,
            }
        })
        .collect();
    let (centre_flags, node_flags) = if obstacles.is_empty() {
        (vec![0u8; grid.cells()], vec![0u8; grid.nodes()])
    } else {
        (
            obstacle_flags(
                grid,
                Lattice::Centres,
                &obstacles,
                &obstacle_centres,
                domain.dilation_mm,
            ),
            obstacle_flags(
                grid,
                Lattice::Nodes,
                &obstacles,
                &obstacle_nodes,
                domain.dilation_mm,
            ),
        )
    };
    let distance_s = t2.elapsed().as_secs_f64();

    let cells: Vec<(CellClass, bool)> = (0..grid.cells())
        .into_par_iter()
        .map(|e| {
            if preserve[e] {
                return (CellClass::Preserve, false);
            }
            let mut flags = centre_flags[e];
            for n in grid.cell_nodes(e) {
                flags |= node_flags[n];
            }
            if flags != 0 {
                (CellClass::Obstacle, flags & 1 == 0 && design[e])
            } else if design[e] {
                (CellClass::Design, false)
            } else {
                (CellClass::Outside, false)
            }
        })
        .collect();
    let dilation_removed_cells = cells.iter().filter(|c| c.1).count();
    Ok(MeshClassification {
        classes: cells.into_iter().map(|c| c.0).collect(),
        dilation_removed_cells,
        timing: ClassifyTiming {
            scanline_s,
            triangle_s,
            distance_s,
            total_s: t0.elapsed().as_secs_f64(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sat_separates_and_ignores_shrunken_faces() {
        let tri = [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]];
        // Box [0,1]^3 has the triangle on its top face.
        assert!(triangle_box_overlap(&tri, [0.5; 3], 0.5));
        assert!(!triangle_box_overlap(&tri, [0.5; 3], 0.5 - 1e-6));
        // Oblique triangle passing near a box corner: bbox overlaps, plane misses.
        let far = [[2.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, 2.0]];
        assert!(!triangle_box_overlap(&far, [0.0, 0.0, 0.0], 0.5));
        assert!(triangle_box_overlap(&far, [0.5, 0.5, 0.5], 0.5));
    }

    #[test]
    fn edge_side_is_antisymmetric_on_exact_ties() {
        let (a, b) = ([0.0, 0.0, 0.0], [5.0, 1.0, 1.0]);
        for p in [[0.5, 0.5], [0.25, 0.75], [1.0, 1.0], [0.0, 0.0]] {
            assert_ne!(edge_side(a, b, p).0, edge_side(b, a, p).0, "{p:?}");
        }
        // Same projection, different x: still antisymmetric.
        let (a, b) = ([0.0, 1.0, 1.0], [5.0, 1.0, 1.0]);
        assert_ne!(edge_side(a, b, [1.0, 1.0]).0, edge_side(b, a, [1.0, 1.0]).0);
    }
}
