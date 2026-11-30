//! Matrix-free Hex8 stiffness operator on a structured grid.
//!
//! `y = K(s) u` is computed by node gather: every output node sums the rows of
//! its (up to eight) incident elements in a fixed order, so each output entry
//! is computed by exactly one thread in one order. The result is bit-identical
//! for any thread count. Fixed DOFs act as identity rows; callers keep input
//! vectors zero on fixed DOFs.
use crate::grid::{StructuredGrid, local_corner};
use crate::ke::Ke;
use rayon::prelude::*;

/// Nodes per parallel work item.
const NODE_CHUNK: usize = 512;

#[derive(Clone, Debug)]
pub struct HexOperator {
    pub dims: [usize; 3],
    pub ke: Ke,
    /// Per-element stiffness scale E_e / E0.
    pub scale: Vec<f64>,
    /// Per-DOF Dirichlet mask (homogeneous).
    pub fixed: Vec<bool>,
    /// Nodes with all three DOFs fixed (derived from `fixed` in `new`);
    /// their rows are identity, so `apply` skips the element gather.
    node_fixed: Vec<bool>,
}

impl HexOperator {
    pub fn new(grid: &StructuredGrid, ke: Ke, fixed: Vec<bool>) -> Result<Self, String> {
        if fixed.len() != grid.dofs() {
            return Err("OPERATOR_FIXED_MASK_SIZE".into());
        }
        let node_fixed = fixed.chunks(3).map(|f| f.iter().all(|v| *v)).collect();
        Ok(Self {
            dims: grid.dims(),
            ke,
            scale: vec![1.0; grid.cells()],
            fixed,
            node_fixed,
        })
    }

    fn grid(&self) -> StructuredGrid {
        StructuredGrid {
            nx: self.dims[0],
            ny: self.dims[1],
            nz: self.dims[2],
            h_mm: 1.0,
            origin_mm: [0.0; 3],
        }
    }

    pub fn dofs(&self) -> usize {
        3 * (self.dims[0] + 1) * (self.dims[1] + 1) * (self.dims[2] + 1)
    }

    /// Visit the incident elements of node `n` in fixed order as
    /// (element, local corner of n, element base node).
    #[inline]
    fn for_incident<F: FnMut(usize, usize, usize)>(&self, g: &StructuredGrid, n: usize, mut f: F) {
        let [i, j, k] = g.node_ijk(n);
        let [nx, ny, nz] = self.dims;
        for dz in 0..2 {
            if k < dz || k - dz >= nz {
                continue;
            }
            for dy in 0..2 {
                if j < dy || j - dy >= ny {
                    continue;
                }
                for dx in 0..2 {
                    if i < dx || i - dx >= nx {
                        continue;
                    }
                    let (ex, ey, ez) = (i - dx, j - dy, k - dz);
                    f(
                        g.cell(ex, ey, ez),
                        local_corner(dx, dy, dz),
                        g.node(ex, ey, ez),
                    );
                }
            }
        }
    }

    /// `y = K u` on free DOFs, `y = u` on fixed DOFs.
    pub fn apply(&self, u: &[f64], y: &mut [f64]) {
        let g = self.grid();
        let offs = g.corner_offsets();
        y.par_chunks_mut(3 * NODE_CHUNK)
            .enumerate()
            .for_each(|(c, yc)| {
                for (local, yn) in yc.chunks_mut(3).enumerate() {
                    let n = c * NODE_CHUNK + local;
                    if self.node_fixed[n] {
                        yn.copy_from_slice(&u[3 * n..3 * n + 3]);
                        continue;
                    }
                    let mut acc = [0.0; 3];
                    self.for_incident(&g, n, |e, loc, base| {
                        let rows = &self.ke[3 * loc..3 * loc + 3];
                        let mut t = [0.0; 3];
                        for (b, off) in offs.iter().enumerate() {
                            let m = 3 * (base + off);
                            let (u0, u1, u2) = (u[m], u[m + 1], u[m + 2]);
                            for d in 0..3 {
                                let r = &rows[d][3 * b..3 * b + 3];
                                t[d] += r[0] * u0 + r[1] * u1 + r[2] * u2;
                            }
                        }
                        let s = self.scale[e];
                        for d in 0..3 {
                            acc[d] += s * t[d];
                        }
                    });
                    for d in 0..3 {
                        let dof = 3 * n + d;
                        yn[d] = if self.fixed[dof] { u[dof] } else { acc[d] };
                    }
                }
            });
    }

    /// Inverse 3x3 diagonal blocks (row-major), fixed DOFs as identity.
    pub fn block_diagonal_inverse(&self) -> Result<Vec<[f64; 9]>, String> {
        let g = self.grid();
        let n_nodes = g.nodes();
        (0..n_nodes)
            .into_par_iter()
            .map(|n| {
                if self.node_fixed[n] {
                    return Ok([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
                }
                let mut a = [[0.0; 3]; 3];
                self.for_incident(&g, n, |e, loc, _| {
                    let s = self.scale[e];
                    for (r, row) in a.iter_mut().enumerate() {
                        for (c, v) in row.iter_mut().enumerate() {
                            *v += s * self.ke[3 * loc + r][3 * loc + c];
                        }
                    }
                });
                for d in (0..3).filter(|d| self.fixed[3 * n + d]) {
                    a[d] = [0.0; 3];
                    for row in a.iter_mut() {
                        row[d] = 0.0;
                    }
                    a[d][d] = 1.0;
                }
                invert3(&a).ok_or_else(|| format!("OPERATOR_SINGULAR_DIAGONAL_BLOCK node {n}"))
            })
            .collect()
    }

    /// Element energies u_e^T KE0 u_e (unit scale), one per element.
    pub fn element_energies(&self, u: &[f64], out: &mut [f64]) {
        let g = self.grid();
        let offs = g.corner_offsets();
        out.par_iter_mut().enumerate().for_each(|(e, w)| {
            let [i, j, k] = g.cell_ijk(e);
            let base = g.node(i, j, k);
            let mut ue = [0.0; 24];
            for (b, off) in offs.iter().enumerate() {
                let m = 3 * (base + off);
                ue[3 * b..3 * b + 3].copy_from_slice(&u[m..m + 3]);
            }
            let mut sum = 0.0;
            for (r, row) in self.ke.iter().enumerate() {
                let kr: f64 = row.iter().zip(&ue).map(|(a, b)| a * b).sum();
                sum += ue[r] * kr;
            }
            *w = sum;
        });
    }
}

pub fn invert3(a: &[[f64; 3]; 3]) -> Option<[f64; 9]> {
    let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
        - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
        + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
    if !det.is_finite() || det <= 0.0 {
        return None;
    }
    let inv = [
        (a[1][1] * a[2][2] - a[1][2] * a[2][1]) / det,
        (a[0][2] * a[2][1] - a[0][1] * a[2][2]) / det,
        (a[0][1] * a[1][2] - a[0][2] * a[1][1]) / det,
        (a[1][2] * a[2][0] - a[1][0] * a[2][2]) / det,
        (a[0][0] * a[2][2] - a[0][2] * a[2][0]) / det,
        (a[0][2] * a[1][0] - a[0][0] * a[1][2]) / det,
        (a[1][0] * a[2][1] - a[1][1] * a[2][0]) / det,
        (a[0][1] * a[2][0] - a[0][0] * a[2][1]) / det,
        (a[0][0] * a[1][1] - a[0][1] * a[1][0]) / det,
    ];
    Some(inv)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::needless_range_loop)]
mod tests {
    use super::*;
    use crate::ke::hex8_cube;
    use crate::material::{PLA_NOMINAL_V1, preset};

    /// The node-gather operator equals element-by-element scatter assembly.
    #[test]
    fn gather_equals_scatter() {
        let g = StructuredGrid {
            nx: 3,
            ny: 2,
            nz: 2,
            h_mm: 1.0,
            origin_mm: [0.0; 3],
        };
        let c = preset(PLA_NOMINAL_V1).unwrap().stiffness().unwrap();
        let ke = hex8_cube(1e-3, &c).k;
        // Pin node 0 fully and one DOF of node 1 (identity rows).
        let mut fixed = vec![false; g.dofs()];
        fixed[0..3].fill(true);
        fixed[4] = true;
        let mut op = HexOperator::new(&g, ke, fixed.clone()).unwrap();
        op.scale = (0..g.cells()).map(|e| 0.1 + e as f64 * 0.07).collect();
        let u: Vec<f64> = (0..g.dofs())
            .map(|i| ((i * 7 % 11) as f64 - 5.0) * 1e-4)
            .collect();
        let mut y = vec![0.0; g.dofs()];
        op.apply(&u, &mut y);
        let mut expected = vec![0.0; g.dofs()];
        for e in 0..g.cells() {
            let nodes = g.cell_nodes(e);
            for a in 0..24 {
                for b in 0..24 {
                    expected[3 * nodes[a / 3] + a % 3] +=
                        op.scale[e] * ke[a][b] * u[3 * nodes[b / 3] + b % 3];
                }
            }
        }
        for i in 0..g.dofs() {
            if fixed[i] {
                expected[i] = u[i];
            }
            assert!((y[i] - expected[i]).abs() <= 1e-9 * expected[i].abs().max(1.0));
        }
        let inv = op.block_diagonal_inverse().unwrap();
        assert_eq!(inv[0], [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
    }
}
