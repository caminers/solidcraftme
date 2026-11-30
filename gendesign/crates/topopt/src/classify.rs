//! Cell classification for box-domain specs (M1).
//!
//! Precedence, highest first:
//! 1. Obstacle core: any positive-volume overlap with an obstacle box
//!    (conservative, so holes are never smaller than modelled).
//! 2. Preserve: any positive-volume overlap with a preserve box (conservative,
//!    so thin preserved features survive voxelization).
//! 3. Dilated obstacle: overlap with an obstacle grown by the dilation.
//! 4. Design: cell centre inside a design-space box.
//! 5. Outside.
use crate::grid::{CellClass, StructuredGrid};
use rayon::prelude::*;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Aabb {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Aabb {
    pub fn grow(&self, d: f64) -> Self {
        Self {
            min: self.min.map(|v| v - d),
            max: self.max.map(|v| v + d),
        }
    }
    pub fn contains_closed(&self, p: [f64; 3], tol: f64) -> bool {
        (0..3).all(|a| p[a] >= self.min[a] - tol && p[a] <= self.max[a] + tol)
    }
    pub fn contains_open(&self, p: [f64; 3]) -> bool {
        (0..3).all(|a| p[a] > self.min[a] && p[a] < self.max[a])
    }
    /// Positive overlap on every axis beyond `eps`.
    pub fn overlaps(&self, lo: [f64; 3], hi: [f64; 3], eps: f64) -> bool {
        (0..3).all(|a| hi[a].min(self.max[a]) - lo[a].max(self.min[a]) > eps)
    }
    pub fn union(&self, o: &Aabb) -> Aabb {
        Aabb {
            min: [0, 1, 2].map(|a| self.min[a].min(o.min[a])),
            max: [0, 1, 2].map(|a| self.max[a].max(o.max[a])),
        }
    }
    pub fn extent(&self) -> [f64; 3] {
        [0, 1, 2].map(|a| self.max[a] - self.min[a])
    }
}

pub struct Domain<'a> {
    pub design: &'a [Aabb],
    pub preserve: &'a [Aabb],
    pub obstacles: &'a [Aabb],
    pub dilation_mm: f64,
}

pub fn classify(grid: &StructuredGrid, d: &Domain) -> Vec<CellClass> {
    let eps = 1e-6 * grid.h_mm;
    let grown: Vec<Aabb> = d.obstacles.iter().map(|o| o.grow(d.dilation_mm)).collect();
    (0..grid.cells())
        .into_par_iter()
        .map(|e| {
            let ijk = grid.cell_ijk(e);
            let lo = [0, 1, 2].map(|a| grid.origin_mm[a] + ijk[a] as f64 * grid.h_mm);
            let hi = lo.map(|v| v + grid.h_mm);
            let centre = grid.cell_center_mm(e);
            if d.obstacles.iter().any(|b| b.overlaps(lo, hi, eps)) {
                CellClass::Obstacle
            } else if d.preserve.iter().any(|b| b.overlaps(lo, hi, eps)) {
                CellClass::Preserve
            } else if grown.iter().any(|b| b.overlaps(lo, hi, eps)) {
                CellClass::Obstacle
            } else if d.design.iter().any(|b| b.contains_closed(centre, 0.0)) {
                CellClass::Design
            } else {
                CellClass::Outside
            }
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ClassCounts {
    pub design: usize,
    pub preserve: usize,
    pub obstacle: usize,
    pub outside: usize,
}

pub fn counts(classes: &[CellClass]) -> ClassCounts {
    let mut c = ClassCounts::default();
    for k in classes {
        match k {
            CellClass::Design => c.design += 1,
            CellClass::Preserve => c.preserve += 1,
            CellClass::Obstacle => c.obstacle += 1,
            CellClass::Outside => c.outside += 1,
        }
    }
    c
}

/// Grid-index bounding box of the cells of one class overlapping `b`
/// (for reporting the voxelized size of a primitive), in mm.
pub fn voxelized_extent(
    grid: &StructuredGrid,
    classes: &[CellClass],
    b: &Aabb,
    class: CellClass,
) -> Option<Aabb> {
    let eps = 1e-6 * grid.h_mm;
    let mut out: Option<Aabb> = None;
    for (e, c) in classes.iter().enumerate() {
        if *c != class {
            continue;
        }
        let ijk = grid.cell_ijk(e);
        let lo = [0, 1, 2].map(|a| grid.origin_mm[a] + ijk[a] as f64 * grid.h_mm);
        let hi = lo.map(|v| v + grid.h_mm);
        if b.overlaps(lo, hi, eps) {
            let cell = Aabb { min: lo, max: hi };
            out = Some(out.map_or(cell, |o| o.union(&cell)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn precedence_and_conservatism() {
        let g = StructuredGrid {
            nx: 10,
            ny: 1,
            nz: 1,
            h_mm: 1.0,
            origin_mm: [0.0; 3],
        };
        let design = [Aabb {
            min: [0.0; 3],
            max: [8.0, 1.0, 1.0],
        }];
        let preserve = [Aabb {
            min: [0.0, 0.0, 0.0],
            max: [3.2, 1.0, 1.0],
        }];
        let obstacles = [Aabb {
            min: [1.1, 0.0, 0.0],
            max: [1.9, 1.0, 1.0],
        }];
        let c = classify(
            &g,
            &Domain {
                design: &design,
                preserve: &preserve,
                obstacles: &obstacles,
                dilation_mm: 2.5,
            },
        );
        use CellClass::*;
        // 0: preserve beats the dilated obstacle; 1: obstacle core; 2, 3:
        // preserve (3 overlaps by 0.2 mm); 4 dilated obstacle; 5-7 design;
        // 8, 9 outside.
        assert_eq!(
            c,
            vec![
                Preserve, Obstacle, Preserve, Preserve, Obstacle, Design, Design, Design, Outside,
                Outside
            ]
        );
    }
}
