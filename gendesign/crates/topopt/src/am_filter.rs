//! Layer-wise additive-manufacturing (overhang) filter after Langelaar,
//! "An additive manufacturing filter for topology optimization of print-ready
//! designs" (Struct. Multidisc. Optim. 55, 2017; 2D version in 54, 2016).
//! Implemented from the paper's equations; no code was copied.
//!
//! The grid is in the printer frame, so layers are k = const (printer +Z up),
//! printed from k = 0, which lies on the bed. With `x` the blueprint density
//! (here the density-filtered field) and `xi` the printed density:
//!
//! ```text
//! xi_i = x_i                          (layer 0: the bed supports everything)
//! xi_i = smin(x_i, Xi_i)              (layers above)
//! Xi_i = smax(xi_j, j in S_i)         (S_i: the supporting cells one layer down)
//! smax(xi) = (sum_j xi_j^P)^(1/Q),    Q = P + ln(N_i) / ln(xi_0)
//! smin(x, Xi) = (x + Xi - sqrt((x - Xi)^2 + eps) + sqrt(eps)) / 2
//! ```
//!
//! with P = 40, xi_0 = 0.5, eps = 1e-4 (the paper's values) and N_i the number
//! of supporting cells inside the grid. A cell can therefore only be solid when
//! a cell in its supporting region below is solid. S_i is the disc of
//! horizontal radius `h / tan(angle)` one layer down: for the default 45 deg it
//! is the cell straight below and its four face neighbours (Langelaar's 3D
//! stencil), so a wall may lean out one cell per layer.
//!
//! Frozen cells: Preserve cells print as 1 whatever is below them (they are
//! modelled; their own overhangs are reported, not filtered) and support the
//! cells above. Obstacle and Outside cells are 0 and support nothing.
//!
//! Known properties (see SPEC.md): because Q < P, xi can reach about 1.004
//! over several solid supports (the projection absorbs it; it is not clamped,
//! which would break the adjoint), and smax's slope at an all-zero support set
//! is taken as its limit 0, so FD and adjoint disagree there and a design
//! variable at exactly 0 under an empty support region gets no gradient.
//!
//! The adjoint runs the layers top-down (the paper's Eq. for the multiplier
//! lambda): `lambda_j` collects `df/dxi_j` directly and through every cell of
//! the layer above that `j` supports. Both passes gather in a fixed order, so
//! results do not depend on the thread count.
use crate::grid::{CellClass, StructuredGrid};
use rayon::prelude::*;

pub const P: f64 = 40.0;
pub const XI0: f64 = 0.5;
pub const EPS: f64 = 1e-4;

pub struct AmFilter {
    dims: [usize; 3],
    /// Horizontal offsets (di, dj) of the supporting cells one layer down.
    stencil: Vec<(isize, isize)>,
    classes: Vec<CellClass>,
    pub angle_deg: f64,
}

/// What the adjoint needs from a forward pass.
pub struct AmCache {
    xi: Vec<f64>,
    /// d xi / d x (design cells above layer 0; 1 in layer 0).
    dx: Vec<f64>,
    /// d xi / d Xi.
    dsup: Vec<f64>,
    /// Xi * P / (Q * R) and the scale m of each cell's smax, where
    /// R = sum (xi_j / m)^P and m = max xi_j: d Xi / d xi_j = coef (xi_j/m)^(P-1).
    coef: Vec<f64>,
    scale: Vec<f64>,
}

impl AmCache {
    pub fn printed(&self) -> &[f64] {
        &self.xi
    }
}

impl AmFilter {
    /// `angle_deg`: the shallowest self-supporting wall, from horizontal, in
    /// (0, 45]. Steeper limits would need supports more than one layer down.
    pub fn new(
        grid: &StructuredGrid,
        classes: &[CellClass],
        angle_deg: f64,
    ) -> Result<Self, String> {
        if !(angle_deg.is_finite() && angle_deg > 0.0 && angle_deg <= 45.0) {
            return Err(format!(
                "OVERHANG_ANGLE_INVALID: {angle_deg}; need 0 < angle_deg <= 45 (one-layer support \
                 region)"
            ));
        }
        let r = 1.0 / angle_deg.to_radians().tan();
        let reach = (r + 1e-9).floor() as isize;
        let mut stencil = Vec::new();
        for dj in -reach..=reach {
            for di in -reach..=reach {
                if ((di * di + dj * dj) as f64) <= r * r + 1e-9 {
                    stencil.push((di, dj));
                }
            }
        }
        Ok(Self {
            dims: grid.dims(),
            stencil,
            classes: classes.to_vec(),
            angle_deg,
        })
    }

    pub fn stencil_len(&self) -> usize {
        self.stencil.len()
    }

    /// Supporting cells of cell (i, j) of layer k (k >= 1), in layer k - 1.
    fn supports(&self, i: usize, j: usize, k: usize) -> impl Iterator<Item = usize> + '_ {
        let [nx, ny, _] = self.dims;
        self.stencil.iter().filter_map(move |&(di, dj)| {
            let (a, b) = (i as isize + di, j as isize + dj);
            (a >= 0 && b >= 0 && (a as usize) < nx && (b as usize) < ny)
                .then(|| a as usize + nx * (b as usize + ny * (k - 1)))
        })
    }

    /// Printed density of the blueprint `x` (one value per cell).
    pub fn forward(&self, x: &[f64]) -> AmCache {
        let [nx, ny, nz] = self.dims;
        let layer = nx * ny;
        let n = x.len();
        let mut c = AmCache {
            xi: vec![0.0; n],
            dx: vec![0.0; n],
            dsup: vec![0.0; n],
            coef: vec![0.0; n],
            scale: vec![0.0; n],
        };
        let sq_eps = EPS.sqrt();
        for k in 0..nz {
            let base = k * layer;
            let (below, here) = c.xi.split_at_mut(base);
            let rows: Vec<(f64, f64, f64, f64, f64)> = (0..layer)
                .into_par_iter()
                .map(|q| {
                    let e = base + q;
                    match self.classes[e] {
                        CellClass::Preserve => (1.0, 0.0, 0.0, 0.0, 0.0),
                        CellClass::Design if k == 0 => (x[e], 1.0, 0.0, 0.0, 0.0),
                        CellClass::Design => {
                            let (i, j) = (q % nx, q / nx);
                            let mut m: f64 = 0.0;
                            let mut count = 0usize;
                            for s in self.supports(i, j, k) {
                                m = m.max(below[s]);
                                count += 1;
                            }
                            let (sup, coef) = if m > 0.0 && count > 0 {
                                let r: f64 =
                                    self.supports(i, j, k).map(|s| (below[s] / m).powf(P)).sum();
                                let q_exp = P + (count as f64).ln() / XI0.ln();
                                let sup = ((P * m.ln() + r.ln()) / q_exp).exp();
                                (sup, sup * P / (q_exp * r))
                            } else {
                                (0.0, 0.0)
                            };
                            let d = x[e] - sup;
                            let root = (d * d + EPS).sqrt();
                            let xi = 0.5 * (x[e] + sup - root + sq_eps);
                            (xi, 0.5 * (1.0 - d / root), 0.5 * (1.0 + d / root), coef, m)
                        }
                        _ => (0.0, 0.0, 0.0, 0.0, 0.0),
                    }
                })
                .collect();
            for (q, (xi, dx, ds, coef, m)) in rows.into_iter().enumerate() {
                here[q] = xi;
                c.dx[base + q] = dx;
                c.dsup[base + q] = ds;
                c.coef[base + q] = coef;
                c.scale[base + q] = m;
            }
        }
        c
    }

    /// d f / d x from d f / d xi (`g`, one value per cell), for the forward
    /// pass `cache`.
    pub fn adjoint(&self, cache: &AmCache, g: &[f64]) -> Vec<f64> {
        let [nx, ny, nz] = self.dims;
        let layer = nx * ny;
        let mut lambda = g.to_vec();
        // Per cell of the layer above: lambda * dxi/dXi * coef / m^(P-1) is
        // the factor on (xi_j)^(P-1) for each of its supports j.
        let mut out = vec![0.0; g.len()];
        for k in (0..nz).rev() {
            let base = k * layer;
            if k + 1 < nz {
                let above = base + layer;
                let (low, high) = lambda.split_at_mut(above);
                let high = &high[..layer];
                let add: Vec<f64> = (0..layer)
                    .into_par_iter()
                    .map(|q| {
                        let jcell = base + q;
                        if self.classes[jcell] != CellClass::Design {
                            return 0.0;
                        }
                        let xj = cache.xi[jcell];
                        if xj <= 0.0 {
                            return 0.0;
                        }
                        let (i, j) = ((q % nx) as isize, (q / nx) as isize);
                        let mut sum = 0.0;
                        // Cells above that j supports: offsets negated (the
                        // stencil is symmetric, so the same list).
                        for &(di, dj) in &self.stencil {
                            let (a, b) = (i - di, j - dj);
                            if a < 0 || b < 0 || a as usize >= nx || b as usize >= ny {
                                continue;
                            }
                            let u = a as usize + nx * b as usize;
                            let ucell = above + u;
                            if self.classes[ucell] != CellClass::Design {
                                continue;
                            }
                            let m = cache.scale[ucell];
                            if m <= 0.0 {
                                continue;
                            }
                            sum += high[u]
                                * cache.dsup[ucell]
                                * cache.coef[ucell]
                                * (xj / m).powf(P - 1.0)
                                / m;
                        }
                        sum
                    })
                    .collect();
                for (q, a) in add.into_iter().enumerate() {
                    low[base + q] += a;
                }
            }
            for q in 0..layer {
                let e = base + q;
                if self.classes[e] == CellClass::Design {
                    out[e] = lambda[e] * cache.dx[e];
                }
            }
        }
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn grid(nx: usize, ny: usize, nz: usize) -> StructuredGrid {
        StructuredGrid {
            nx,
            ny,
            nz,
            h_mm: 1.0,
            origin_mm: [0.0; 3],
        }
    }

    #[test]
    fn stencil_sizes() {
        let g = grid(3, 3, 3);
        let c = vec![CellClass::Design; 27];
        assert_eq!(AmFilter::new(&g, &c, 45.0).unwrap().stencil_len(), 5);
        assert_eq!(AmFilter::new(&g, &c, 30.0).unwrap().stencil_len(), 9);
        assert!(AmFilter::new(&g, &c, 50.0).is_err());
    }

    /// A floating block is erased; material on the bed, or on a preserve body,
    /// stays; a wall leaning one cell per layer (45 deg) stays, a cell two
    /// cells out from its support is erased.
    #[test]
    fn supported_material_only() {
        let (nx, ny, nz) = (9, 1, 6);
        let g = grid(nx, ny, nz);
        let mut classes = vec![CellClass::Design; nx * ny * nz];
        let cell = |i: usize, k: usize| i + nx * ny * k;
        // Floating at k >= 3, i = 0..2 over nothing.
        let mut x = vec![0.0; nx * ny * nz];
        for k in 3..6 {
            for i in 0..2 {
                x[cell(i, k)] = 1.0;
            }
        }
        // A column on the bed at i = 4, leaning +1 per layer up to i = 7: 45 deg.
        for k in 0..6 {
            x[cell(4 + k.min(3), k)] = 1.0;
        }
        // Two cells in from the column (i = 7 at k = 4): unsupported.
        x[cell(5, 5)] = 1.0;
        // A preserve cell at (8, 2) supports (8, 3).
        classes[cell(8, 2)] = CellClass::Preserve;
        x[cell(8, 3)] = 1.0;
        let f = AmFilter::new(&g, &classes, 45.0).unwrap();
        let c = f.forward(&x);
        let xi = c.printed();
        for k in 3..6 {
            for i in 0..2 {
                assert!(
                    xi[cell(i, k)] < 0.05,
                    "floating ({i},{k}) {}",
                    xi[cell(i, k)]
                );
            }
        }
        for k in 0..6 {
            assert!(xi[cell(4 + k.min(3), k)] > 0.9, "column layer {k}");
        }
        assert!(xi[cell(8, 3)] > 0.9);
        assert!(xi[cell(5, 5)] < 0.05, "ledge {}", xi[cell(5, 5)]);
        assert_eq!(xi[cell(8, 2)], 1.0);
    }

    #[test]
    fn adjoint_matches_finite_differences() {
        let (nx, ny, nz) = (4, 3, 4);
        let g = grid(nx, ny, nz);
        let n = nx * ny * nz;
        let mut classes = vec![CellClass::Design; n];
        classes[5] = CellClass::Preserve;
        classes[nx * ny + 6] = CellClass::Obstacle;
        let mut seed = 99u64;
        let mut rnd = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        let x: Vec<f64> = (0..n).map(|_| 0.05 + 0.9 * rnd()).collect();
        let w: Vec<f64> = (0..n).map(|_| rnd() - 0.3).collect();
        let f = AmFilter::new(&g, &classes, 45.0).unwrap();
        let obj = |x: &[f64]| -> f64 {
            f.forward(x)
                .printed()
                .iter()
                .zip(&w)
                .map(|(a, b)| a * b)
                .sum()
        };
        let c = f.forward(&x);
        let grad = f.adjoint(&c, &w);
        let step = 1e-6;
        for e in 0..n {
            let mut xp = x.clone();
            xp[e] += step;
            let mut xm = x.clone();
            xm[e] -= step;
            let fd = (obj(&xp) - obj(&xm)) / (2.0 * step);
            assert!(
                (fd - grad[e]).abs() < 1e-6 * fd.abs().max(1e-3),
                "cell {e}: fd {fd} adjoint {}",
                grad[e]
            );
        }
    }
}
