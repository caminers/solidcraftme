//! Structured cubic-voxel grid in the printer frame.
use serde::{Deserialize, Serialize};

/// `nx * ny * nz` cubic cells of side `h_mm`, cell (0,0,0) with its minimum
/// corner at `origin_mm`. Cells and nodes are numbered x-fastest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StructuredGrid {
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    pub h_mm: f64,
    pub origin_mm: [f64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellClass {
    Design,
    Preserve,
    Obstacle,
    Outside,
}

impl CellClass {
    /// Frozen at rho = 0 during optimization.
    pub fn is_void(self) -> bool {
        matches!(self, CellClass::Obstacle | CellClass::Outside)
    }
    pub fn code(self) -> u8 {
        match self {
            CellClass::Design => 0,
            CellClass::Preserve => 1,
            CellClass::Obstacle => 2,
            CellClass::Outside => 3,
        }
    }
}

/// Hex8 corner offsets in the standard order used by `gendesign_analysis::fem`
/// (bottom face 0,1,2,3 counter-clockwise from above, then top face).
pub const CORNERS: [[usize; 3]; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [1, 1, 0],
    [0, 1, 0],
    [0, 0, 1],
    [1, 0, 1],
    [1, 1, 1],
    [0, 1, 1],
];

/// Local corner index for offset (dx, dy, dz).
pub const fn local_corner(dx: usize, dy: usize, dz: usize) -> usize {
    match (dx, dy, dz) {
        (0, 0, 0) => 0,
        (1, 0, 0) => 1,
        (1, 1, 0) => 2,
        (0, 1, 0) => 3,
        (0, 0, 1) => 4,
        (1, 0, 1) => 5,
        (1, 1, 1) => 6,
        _ => 7,
    }
}

impl StructuredGrid {
    pub fn cells(&self) -> usize {
        self.nx * self.ny * self.nz
    }
    pub fn nodes(&self) -> usize {
        (self.nx + 1) * (self.ny + 1) * (self.nz + 1)
    }
    pub fn dofs(&self) -> usize {
        3 * self.nodes()
    }
    pub fn cell(&self, i: usize, j: usize, k: usize) -> usize {
        i + self.nx * (j + self.ny * k)
    }
    pub fn cell_ijk(&self, e: usize) -> [usize; 3] {
        [
            e % self.nx,
            (e / self.nx) % self.ny,
            e / (self.nx * self.ny),
        ]
    }
    pub fn node(&self, i: usize, j: usize, k: usize) -> usize {
        i + (self.nx + 1) * (j + (self.ny + 1) * k)
    }
    pub fn node_ijk(&self, n: usize) -> [usize; 3] {
        let (sx, sy) = (self.nx + 1, self.ny + 1);
        [n % sx, (n / sx) % sy, n / (sx * sy)]
    }
    /// Node index offsets of the eight corners relative to corner 0.
    pub fn corner_offsets(&self) -> [usize; 8] {
        let sx = self.nx + 1;
        let sxy = sx * (self.ny + 1);
        CORNERS.map(|c| c[0] + sx * c[1] + sxy * c[2])
    }
    pub fn cell_nodes(&self, e: usize) -> [usize; 8] {
        let [i, j, k] = self.cell_ijk(e);
        let base = self.node(i, j, k);
        self.corner_offsets().map(|o| base + o)
    }
    pub fn node_mm(&self, n: usize) -> [f64; 3] {
        let ijk = self.node_ijk(n);
        [0, 1, 2].map(|a| self.origin_mm[a] + ijk[a] as f64 * self.h_mm)
    }
    pub fn cell_center_mm(&self, e: usize) -> [f64; 3] {
        let ijk = self.cell_ijk(e);
        [0, 1, 2].map(|a| self.origin_mm[a] + (ijk[a] as f64 + 0.5) * self.h_mm)
    }
    pub fn dims(&self) -> [usize; 3] {
        [self.nx, self.ny, self.nz]
    }
    pub fn max_mm(&self) -> [f64; 3] {
        let d = self.dims();
        [0, 1, 2].map(|a| self.origin_mm[a] + d[a] as f64 * self.h_mm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn indexing_round_trips() {
        let g = StructuredGrid {
            nx: 4,
            ny: 3,
            nz: 2,
            h_mm: 1.5,
            origin_mm: [1.0, 2.0, 3.0],
        };
        for e in 0..g.cells() {
            let [i, j, k] = g.cell_ijk(e);
            assert_eq!(g.cell(i, j, k), e);
            let nodes = g.cell_nodes(e);
            for (c, &n) in nodes.iter().enumerate() {
                assert_eq!(
                    g.node_ijk(n),
                    [i + CORNERS[c][0], j + CORNERS[c][1], k + CORNERS[c][2]]
                );
                assert_eq!(local_corner(CORNERS[c][0], CORNERS[c][1], CORNERS[c][2]), c);
            }
        }
        assert_eq!(g.node_mm(g.node(4, 3, 2)), [7.0, 6.5, 6.0]);
    }
}
