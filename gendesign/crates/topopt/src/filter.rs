//! Density filter (cone weights, radius in mm) restricted to non-void cells:
//! Design and Preserve cells form the filter support; frozen-void cells
//! (Obstacle, Outside) neither contribute nor receive. Gather form in both
//! directions, so results are independent of the thread count.
use crate::grid::{CellClass, StructuredGrid};
use rayon::prelude::*;

pub struct DensityFilter {
    dims: [usize; 3],
    /// (dx, dy, dz, weight) with weight = r - distance > 0.
    stencil: Vec<([isize; 3], f64)>,
    /// The same as (linear cell offset, weight), for interior cells.
    linear: Vec<(isize, f64)>,
    /// Stencil reach in cells; cells at least this far from every face are
    /// interior (no bounds checks needed).
    reach: usize,
    member: Vec<bool>,
    hs: Vec<f64>,
    /// 1 / hs (0 where hs is 0), for the adjoint.
    inv_hs: Vec<f64>,
    pub radius_mm: f64,
}

impl DensityFilter {
    pub fn new(
        grid: &StructuredGrid,
        classes: &[CellClass],
        radius_mm: f64,
    ) -> Result<Self, String> {
        if !(radius_mm.is_finite() && radius_mm > 0.0) {
            return Err("FILTER_RADIUS_INVALID".into());
        }
        let reach = (radius_mm / grid.h_mm).ceil() as isize;
        let mut stencil = Vec::new();
        for dz in -reach..=reach {
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    let d = grid.h_mm * ((dx * dx + dy * dy + dz * dz) as f64).sqrt();
                    if d < radius_mm {
                        stencil.push(([dx, dy, dz], radius_mm - d));
                    }
                }
            }
        }
        let member: Vec<bool> = classes.iter().map(|c| !c.is_void()).collect();
        let (nx, ny) = (grid.nx as isize, grid.ny as isize);
        let linear = stencil
            .iter()
            .map(|(o, w)| (o[0] + nx * (o[1] + ny * o[2]), *w))
            .collect();
        let mut f = Self {
            dims: grid.dims(),
            stencil,
            linear,
            reach: reach.max(0) as usize,
            member,
            hs: Vec::new(),
            inv_hs: Vec::new(),
            radius_mm,
        };
        let ones = vec![1.0; grid.cells()];
        f.hs = (0..grid.cells())
            .into_par_iter()
            .map(|e| f.gather(e, |_| 1.0, &ones))
            .collect();
        f.inv_hs =
            f.hs.iter()
                .map(|h| if *h != 0.0 { 1.0 / h } else { 0.0 })
                .collect();
        Ok(f)
    }

    pub fn stencil_len(&self) -> usize {
        self.stencil.len()
    }

    /// `sum_n w_en * scale_n * v_n` over member neighbours `n` of member
    /// cell `e` (stencil order, so interior and boundary cells sum alike).
    #[inline]
    fn gather<F: Fn(usize) -> f64>(&self, e: usize, scale: F, v: &[f64]) -> f64 {
        if !self.member[e] {
            return 0.0;
        }
        let [nx, ny, nz] = self.dims;
        let (i, j, k) = (e % nx, (e / nx) % ny, e / (nx * ny));
        let r = self.reach;
        let mut sum = 0.0;
        if i >= r && j >= r && k >= r && i + r < nx && j + r < ny && k + r < nz {
            for &(o, w) in &self.linear {
                let n = e.wrapping_add_signed(o);
                if self.member[n] {
                    sum += w * scale(n) * v[n];
                }
            }
            return sum;
        }
        let (i, j, k) = (i as isize, j as isize, k as isize);
        for (o, w) in &self.stencil {
            let (a, b, c) = (i + o[0], j + o[1], k + o[2]);
            if a < 0 || b < 0 || c < 0 || a >= nx as isize || b >= ny as isize || c >= nz as isize {
                continue;
            }
            let n = a as usize + nx * (b as usize + ny * c as usize);
            if self.member[n] {
                sum += w * scale(n) * v[n];
            }
        }
        sum
    }

    /// rho_tilde_e = sum_n w_en x_n / Hs_e (0 on void cells).
    pub fn apply(&self, x: &[f64], out: &mut [f64]) {
        out.par_iter_mut().enumerate().for_each(|(e, o)| {
            *o = if self.member[e] {
                self.gather(e, |_| 1.0, x) / self.hs[e]
            } else {
                0.0
            };
        });
    }

    /// Adjoint: out_i = sum_e w_ie g_e / Hs_e.
    pub fn adjoint(&self, g: &[f64], out: &mut [f64]) {
        out.par_iter_mut().enumerate().for_each(|(i, o)| {
            *o = self.gather(i, |e| self.inv_hs[e], g);
        });
    }
}
