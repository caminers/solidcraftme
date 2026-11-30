//! M1 extraction: threshold the physical density to a blocky voxel part and
//! mesh its boundary faces.
//!
//! The voxel set is first made *well-composed* (no two solid cells meeting
//! only along an edge or at a vertex, and likewise for empty cells), which
//! makes the boundary a closed 2-manifold when vertices are shared per grid
//! node. Critical configurations are repaired by adding a Design cell where
//! possible (conservative: thickens a joint) and otherwise by removing a
//! Design cell; Preserve cells are never removed and frozen-void cells never
//! filled. Then non-preserve fragments under 0.5% of the solid volume are
//! dropped with a warning.
use crate::grid::{CellClass, StructuredGrid};
use gendesign_meshops::TriMesh;
use serde::Serialize;
use std::collections::VecDeque;

#[derive(Clone, Debug, Serialize)]
pub struct ExtractReport {
    pub threshold: f64,
    pub thresholded_cells: usize,
    pub repair_added_cells: usize,
    pub repair_removed_cells: usize,
    pub unresolved_critical: usize,
    pub dropped_fragments: usize,
    pub dropped_cells: usize,
    pub components: usize,
    pub solid_cells: usize,
    pub volume_mm3: f64,
    pub bed_contact_mm2: f64,
    pub z_shift_mm: f64,
    pub warnings: Vec<String>,
}

pub struct VoxelPart {
    pub solid: Vec<bool>,
    pub report: ExtractReport,
}

struct Repair<'a> {
    grid: &'a StructuredGrid,
    classes: &'a [CellClass],
    solid: Vec<bool>,
    added: usize,
    removed: usize,
}

impl Repair<'_> {
    fn idx(&self, p: [usize; 3]) -> usize {
        self.grid.cell(p[0], p[1], p[2])
    }
    /// Resolve one critical window: `ones` and `zeros` are cell indices.
    fn fix(&mut self, ones: &[usize], zeros: &[usize]) -> bool {
        if let Some(&z) = zeros
            .iter()
            .find(|&&z| self.classes[z] == CellClass::Design)
        {
            self.solid[z] = true;
            self.added += 1;
            return true;
        }
        if let Some(&o) = ones.iter().find(|&&o| self.classes[o] == CellClass::Design) {
            self.solid[o] = false;
            self.removed += 1;
            return true;
        }
        false
    }

    /// One sweep; returns (changes, unresolved).
    fn sweep(&mut self) -> (usize, usize) {
        let [nx, ny, nz] = self.grid.dims();
        let (mut changes, mut unresolved) = (0, 0);
        // Edge-critical 2x2 windows in the three plane orientations.
        for (u, v) in [(0usize, 1usize), (1, 2), (2, 0)] {
            let w = 3 - u - v;
            let n = [nx, ny, nz];
            for c in 0..n[w] {
                for a in 0..n[u].saturating_sub(1) {
                    for b in 0..n[v].saturating_sub(1) {
                        let at = |da: usize, db: usize| {
                            let mut p = [0; 3];
                            p[u] = a + da;
                            p[v] = b + db;
                            p[w] = c;
                            p
                        };
                        let q = [at(0, 0), at(1, 1), at(1, 0), at(0, 1)].map(|p| self.idx(p));
                        let s = q.map(|i| self.solid[i]);
                        let crit =
                            (s[0] && s[1] && !s[2] && !s[3]) || (!s[0] && !s[1] && s[2] && s[3]);
                        if crit {
                            let (ones, zeros) = if s[0] {
                                ([q[0], q[1]], [q[2], q[3]])
                            } else {
                                ([q[2], q[3]], [q[0], q[1]])
                            };
                            if self.fix(&ones, &zeros) {
                                changes += 1;
                            } else {
                                unresolved += 1;
                            }
                        }
                    }
                }
            }
        }
        // Vertex-critical 2x2x2 windows: exactly two antipodal cells of one kind.
        for k in 0..nz.saturating_sub(1) {
            for j in 0..ny.saturating_sub(1) {
                for i in 0..nx.saturating_sub(1) {
                    let mut q = [0usize; 8];
                    for (t, slot) in q.iter_mut().enumerate() {
                        *slot = self.idx([i + (t & 1), j + ((t >> 1) & 1), k + ((t >> 2) & 1)]);
                    }
                    let ones: Vec<usize> = (0..8).filter(|&t| self.solid[q[t]]).collect();
                    let pair: Vec<usize> = match ones.len() {
                        2 => ones.clone(),
                        6 => (0..8).filter(|&t| !self.solid[q[t]]).collect(),
                        _ => continue,
                    };
                    if pair[0] ^ pair[1] != 7 {
                        continue;
                    }
                    let one_cells: Vec<usize> =
                        (0..8).filter(|&t| self.solid[q[t]]).map(|t| q[t]).collect();
                    let zero_cells: Vec<usize> = (0..8)
                        .filter(|&t| !self.solid[q[t]])
                        .map(|t| q[t])
                        .collect();
                    if self.fix(&one_cells, &zero_cells) {
                        changes += 1;
                    } else {
                        unresolved += 1;
                    }
                }
            }
        }
        (changes, unresolved)
    }
}

pub fn extract(
    grid: &StructuredGrid,
    classes: &[CellClass],
    rho_phys: &[f64],
    threshold: f64,
) -> VoxelPart {
    let mut warnings = Vec::new();
    let solid: Vec<bool> = classes
        .iter()
        .zip(rho_phys)
        .map(|(c, r)| match c {
            CellClass::Preserve => true,
            CellClass::Design => *r >= threshold,
            _ => false,
        })
        .collect();
    let thresholded_cells = solid.iter().filter(|s| **s).count();
    let mut rep = Repair {
        grid,
        classes,
        solid,
        added: 0,
        removed: 0,
    };
    let mut unresolved = 0;
    for _ in 0..200 {
        let (changes, u) = rep.sweep();
        unresolved = u;
        if changes == 0 {
            break;
        }
    }
    if unresolved > 0 {
        warnings.push(format!(
            "VOXEL_REPAIR_UNRESOLVED: {unresolved} edge/vertex-only contacts between frozen cells"
        ));
    }
    let mut solid = rep.solid;

    // 6-connected components.
    let n = grid.cells();
    let mut label = vec![usize::MAX; n];
    let mut comps: Vec<(usize, bool)> = Vec::new(); // (cells, has preserve)
    let [nx, ny, nz] = grid.dims();
    for seed in 0..n {
        if !solid[seed] || label[seed] != usize::MAX {
            continue;
        }
        let id = comps.len();
        let mut count = 0;
        let mut has_preserve = false;
        let mut queue = VecDeque::from([seed]);
        label[seed] = id;
        while let Some(e) = queue.pop_front() {
            count += 1;
            has_preserve |= classes[e] == CellClass::Preserve;
            let [i, j, k] = grid.cell_ijk(e);
            let mut push = |m: usize| {
                if solid[m] && label[m] == usize::MAX {
                    label[m] = id;
                    queue.push_back(m);
                }
            };
            if i > 0 {
                push(e - 1);
            }
            if i + 1 < nx {
                push(e + 1);
            }
            if j > 0 {
                push(e - nx);
            }
            if j + 1 < ny {
                push(e + nx);
            }
            if k > 0 {
                push(e - nx * ny);
            }
            if k + 1 < nz {
                push(e + nx * ny);
            }
        }
        comps.push((count, has_preserve));
    }
    let total: usize = comps.iter().map(|c| c.0).sum();
    let mut dropped_fragments = 0;
    let mut dropped_cells = 0;
    let keep: Vec<bool> = comps
        .iter()
        .map(|&(cells, pres)| {
            let k = pres || (cells as f64) >= 0.005 * total as f64;
            if !k {
                dropped_fragments += 1;
                dropped_cells += cells;
            }
            k
        })
        .collect();
    for e in 0..n {
        if solid[e] && !keep[label[e]] {
            solid[e] = false;
        }
    }
    if dropped_fragments > 0 {
        warnings.push(format!(
            "FRAGMENTS_DROPPED: {dropped_fragments} fragments, {dropped_cells} cells (< 0.5% of volume each)"
        ));
    }
    let components = keep.iter().filter(|k| **k).count();
    if components > 1 {
        warnings.push(format!("DISCONNECTED_PART: {components} components remain"));
    }
    let solid_cells = solid.iter().filter(|s| **s).count();
    let h = grid.h_mm;
    // Bed contact: bottom faces of the lowest solid layer.
    let lowest = (0..n)
        .filter(|&e| solid[e])
        .map(|e| grid.cell_ijk(e)[2])
        .min();
    let bed_contact_mm2 = lowest.map_or(0.0, |kmin| {
        (0..n)
            .filter(|&e| solid[e] && grid.cell_ijk(e)[2] == kmin)
            .count() as f64
            * h
            * h
    });
    let z_shift_mm = lowest.map_or(0.0, |kmin| -(grid.origin_mm[2] + kmin as f64 * h));
    if z_shift_mm.abs() > 1e-9 {
        warnings.push(format!(
            "PART_LIFTED_OFF_GRID_FLOOR: shifted by {z_shift_mm:.3} mm to sit on the bed"
        ));
    }
    VoxelPart {
        solid,
        report: ExtractReport {
            threshold,
            thresholded_cells,
            repair_added_cells: rep.added,
            repair_removed_cells: rep.removed,
            unresolved_critical: unresolved,
            dropped_fragments,
            dropped_cells,
            components,
            solid_cells,
            volume_mm3: solid_cells as f64 * h * h * h,
            bed_contact_mm2,
            z_shift_mm,
            warnings,
        },
    }
}

/// Solid Design cells lying in a member thinner than `min_feature_mm` along
/// some grid axis (the solid run through the cell along that axis is
/// shorter). A cheap screen only: `min_feature_mm` sets the filter radius and
/// is not enforced.
pub fn thin_design_cells(
    grid: &StructuredGrid,
    classes: &[CellClass],
    solid: &[bool],
    min_feature_mm: f64,
) -> usize {
    let dims = grid.dims();
    let mut thin = vec![false; grid.cells()];
    for axis in 0..3 {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        for q in 0..dims[b] {
            for p in 0..dims[a] {
                let at = |t: usize| {
                    let mut ijk = [0; 3];
                    ijk[axis] = t;
                    ijk[a] = p;
                    ijk[b] = q;
                    grid.cell(ijk[0], ijk[1], ijk[2])
                };
                let mut t = 0;
                while t < dims[axis] {
                    if !solid[at(t)] {
                        t += 1;
                        continue;
                    }
                    let s0 = t;
                    while t < dims[axis] && solid[at(t)] {
                        t += 1;
                    }
                    if ((t - s0) as f64) * grid.h_mm < min_feature_mm - 1e-9 {
                        for u in s0..t {
                            thin[at(u)] = true;
                        }
                    }
                }
            }
        }
    }
    (0..grid.cells())
        .filter(|&e| thin[e] && classes[e] == CellClass::Design)
        .count()
}

/// Tag of triangles on Preserve cells (others are 0).
pub const TAG_PRESERVE: u32 = 1;

/// Boundary faces of the solid cells, outward-oriented, one vertex per grid
/// node, in mm, translated by `shift_mm`.
pub fn mesh(
    grid: &StructuredGrid,
    classes: &[CellClass],
    solid: &[bool],
    shift_mm: [f64; 3],
) -> Result<TriMesh, String> {
    let [nx, ny, nz] = grid.dims();
    let mut vid = vec![u32::MAX; grid.nodes()];
    let mut mesh = TriMesh::new();
    let is_solid = |i: isize, j: isize, k: isize| {
        i >= 0
            && j >= 0
            && k >= 0
            && (i as usize) < nx
            && (j as usize) < ny
            && (k as usize) < nz
            && solid[grid.cell(i as usize, j as usize, k as usize)]
    };
    for e in 0..grid.cells() {
        if !solid[e] {
            continue;
        }
        let [i, j, k] = grid.cell_ijk(e);
        let tag = if classes[e] == CellClass::Preserve {
            TAG_PRESERVE
        } else {
            0
        };
        let (ii, jj, kk) = (i as isize, j as isize, k as isize);
        // (neighbour offset, axis, side, the two in-plane axes in
        // right-handed order (a, b) with a x b = outward normal).
        for (axis, side) in [(0usize, 1usize), (0, 0), (1, 1), (1, 0), (2, 1), (2, 0)] {
            let mut d = [0isize; 3];
            d[axis] = if side == 1 { 1 } else { -1 };
            if is_solid(ii + d[0], jj + d[1], kk + d[2]) {
                continue;
            }
            let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
            let corner = |da: usize, db: usize| {
                let mut p = [i, j, k];
                p[axis] += side;
                p[a] += da;
                p[b] += db;
                grid.node(p[0], p[1], p[2])
            };
            let mut quad = [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)];
            if side == 0 {
                quad.reverse();
            }
            let mut ids = [0u32; 4];
            for (slot, &node) in ids.iter_mut().zip(&quad) {
                if vid[node] == u32::MAX {
                    let p = grid.node_mm(node);
                    vid[node] = mesh.push_vertex([0, 1, 2].map(|q| p[q] + shift_mm[q]))?;
                }
                *slot = vid[node];
            }
            mesh.push_triangle([ids[0], ids[1], ids[2]], tag);
            mesh.push_triangle([ids[0], ids[2], ids[3]], tag);
        }
    }
    Ok(mesh)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use gendesign_meshops::check;

    #[test]
    fn diagonal_contacts_are_repaired_to_a_manifold() {
        let g = StructuredGrid {
            nx: 4,
            ny: 4,
            nz: 4,
            h_mm: 1.0,
            origin_mm: [0.0; 3],
        };
        let classes = vec![CellClass::Design; g.cells()];
        let mut rho = vec![0.0; g.cells()];
        // Edge contact, vertex contact and a lone fragment.
        for p in [[0, 0, 0], [1, 1, 0], [2, 2, 1], [3, 3, 3]] {
            rho[g.cell(p[0], p[1], p[2])] = 1.0;
        }
        let part = extract(&g, &classes, &rho, 0.5);
        assert_eq!(part.report.unresolved_critical, 0);
        let m = mesh(&g, &classes, &part.solid, [0.0; 3]).unwrap();
        let c = check(&m);
        assert!(c.watertight, "{c:?}");
        assert!((c.volume - part.report.volume_mm3).abs() < 1e-9);
        assert_eq!(c.components, part.report.components);
    }

    #[test]
    fn single_cube_mesh() {
        let g = StructuredGrid {
            nx: 1,
            ny: 1,
            nz: 1,
            h_mm: 2.0,
            origin_mm: [1.0, 1.0, 1.0],
        };
        let m = mesh(&g, &[CellClass::Preserve], &[true], [0.0, 0.0, -1.0]).unwrap();
        let c = check(&m);
        assert!(c.watertight);
        assert!((c.volume - 8.0).abs() < 1e-12);
        assert_eq!(c.bbox_min, [1.0, 1.0, 0.0]);
    }
}
