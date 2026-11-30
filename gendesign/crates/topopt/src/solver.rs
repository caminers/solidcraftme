//! Linear solver seam and the M1 Jacobi-PCG backend.
//!
//! The backend owns the operator for one grid. `update` receives element
//! stiffness scales E_e/E0 (SIMP is applied by the caller, so a backend is
//! independent of the interpolation scheme); `solve` is warm-started from `x`.
use crate::grid::StructuredGrid;
use crate::ke::Ke0;
use crate::operator::HexOperator;
use crate::par;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct SolveStats {
    pub iterations: usize,
    /// ||b - K x|| / ||b|| on free DOFs.
    pub relative_residual: f64,
    pub converged: bool,
}

pub trait SolverBackend: Send + Sync {
    fn name(&self) -> &'static str;
    /// One-line description for reports (after `setup`).
    fn description(&self) -> String {
        self.name().into()
    }
    /// Additional execution identity required for checkpoint compatibility.
    fn checkpoint_identity(&self) -> Option<String> {
        None
    }
    /// `frozen_void` marks cells frozen at rho = 0 (used by multigrid
    /// backends for coarsening; Jacobi-PCG ignores it).
    fn setup(
        &mut self,
        grid: &StructuredGrid,
        frozen_void: &[bool],
        fixed_dofs: &[bool],
        ke0: &Ke0,
    ) -> Result<(), String>;
    /// Per TO iteration: element stiffness scales.
    fn update(&mut self, element_scale: &[f64]) -> Result<(), String>;
    /// Solve K x = b from the initial guess in `x`. `b` and `x` must be zero on
    /// fixed DOFs.
    fn solve(
        &self,
        b: &[f64],
        x: &mut [f64],
        rtol: f64,
        max_it: usize,
    ) -> Result<SolveStats, String>;
    /// `y = K x`.
    fn apply(&self, x: &[f64], y: &mut [f64]);
    /// Element energies x_e^T KE0 x_e at unit scale.
    fn element_energies(&self, x: &[f64], out: &mut [f64]);
    /// Structured backend details for report.json (`null` if none).
    fn info(&self) -> serde_json::Value {
        serde_json::Value::Null
    }
    /// Warnings for report.json (e.g. a preconditioner fallback).
    fn warnings(&self) -> Vec<String> {
        Vec::new()
    }
    /// Several right-hand sides, each warm-started from its own `x`.
    fn solve_many(
        &self,
        b: &[&[f64]],
        x: &mut [Vec<f64>],
        rtol: f64,
        max_it: usize,
    ) -> Result<Vec<SolveStats>, String> {
        b.iter()
            .zip(x.iter_mut())
            .map(|(b, x)| self.solve(b, x, rtol, max_it))
            .collect()
    }
}

/// Matrix-free CG with a 3x3 block-Jacobi preconditioner.
#[derive(Default)]
pub struct JacobiPcg {
    op: Option<HexOperator>,
    inv_diag: Vec<[f64; 9]>,
}

impl JacobiPcg {
    pub fn new() -> Self {
        Self::default()
    }
    fn op(&self) -> Result<&HexOperator, String> {
        self.op
            .as_ref()
            .ok_or_else(|| "SOLVER_NOT_SET_UP".to_string())
    }
}

/// `z = M^-1 r` for block-Jacobi `inv`, returning `r . z`. Chunks hold whole
/// 3-DOF blocks and have a fixed length, so the sum is thread-count
/// independent.
fn precondition_dot(inv: &[[f64; 9]], r: &[f64], z: &mut [f64]) -> f64 {
    let partials: Vec<f64> = z
        .par_chunks_mut(FUSED_CHUNK)
        .zip(r.par_chunks(FUSED_CHUNK))
        .enumerate()
        .map(|(c, (zc, rc))| {
            let mut s = 0.0;
            for (l, (z, r)) in zc.chunks_mut(3).zip(rc.chunks(3)).enumerate() {
                let m = &inv[c * (FUSED_CHUNK / 3) + l];
                z[0] = m[0] * r[0] + m[1] * r[1] + m[2] * r[2];
                z[1] = m[3] * r[0] + m[4] * r[1] + m[5] * r[2];
                z[2] = m[6] * r[0] + m[7] * r[1] + m[8] * r[2];
                s += r[0] * z[0] + r[1] * z[1] + r[2] * z[2];
            }
            s
        })
        .collect();
    partials.iter().sum()
}

/// `r = b - K x` on free DOFs (zero on fixed DOFs); returns `r . r`.
fn true_residual(op: &HexOperator, b: &[f64], x: &[f64], r: &mut [f64]) -> f64 {
    op.apply(x, r);
    // Fixed rows of the operator are identity and x is zero there.
    r.par_iter_mut()
        .zip(b.par_iter())
        .zip(op.fixed.par_iter())
        .for_each(|((r, b), f)| *r = if *f { 0.0 } else { b - *r });
    par::dot(r, r)
}

/// Block-Jacobi PCG on `op` (the M1 Jacobi-PCG, also the GMG fallback).
/// The first pass runs CG until the recurrence residual meets `rtol`; the
/// true residual `||b - K x|| / ||b||` then decides, and CG restarts from it
/// while it is above `rtol` and iterations remain. A restart pass runs to
/// half its starting residual (or rtol); if the true residual did not
/// follow, it is at the round-off floor and the solve stops. When the first pass suffices (the usual case), `x` is bit-identical
/// to the M1 solver's.
pub(crate) fn jacobi_pcg(
    op: &HexOperator,
    inv_diag: &[[f64; 9]],
    b: &[f64],
    x: &mut [f64],
    rtol: f64,
    max_it: usize,
) -> Result<SolveStats, String> {
    let n = op.dofs();
    if b.len() != n || x.len() != n || inv_diag.len() * 3 != n {
        return Err("SOLVER_VECTOR_SIZE".into());
    }
    let b_norm = par::dot(b, b).sqrt();
    if !b_norm.is_finite() {
        return Err("SOLVER_RHS_NONFINITE".into());
    }
    if b_norm == 0.0 {
        x.fill(0.0);
        return Ok(SolveStats {
            iterations: 0,
            relative_residual: 0.0,
            converged: true,
        });
    }
    let mut r = vec![0.0; n];
    let mut z = vec![0.0; n];
    let mut p = vec![0.0; n];
    let mut q = vec![0.0; n];
    let mut rel = true_residual(op, b, x, &mut r).sqrt() / b_norm;
    let mut it = 0;
    let mut pass = 0;
    while rel > rtol && it < max_it {
        let pass_start = rel;
        // A restart pass must at least halve the true residual.
        let target = if pass == 0 {
            rtol
        } else {
            rtol.min(0.5 * pass_start)
        };
        let mut rz = precondition_dot(inv_diag, &r, &mut z);
        p.copy_from_slice(&z);
        let mut rec = rel;
        while rec > target && it < max_it {
            op.apply(&p, &mut q);
            let pq = par::dot(&p, &q);
            if !(pq.is_finite() && pq > 0.0) {
                return Err(format!("PCG_BREAKDOWN at iteration {it} (p.Kp = {pq})"));
            }
            let alpha = rz / pq;
            let rr = update_xr(alpha, x, &mut r, &p, &q);
            it += 1;
            rec = rr.sqrt() / b_norm;
            if rec <= target {
                break;
            }
            let rz_new = precondition_dot(inv_diag, &r, &mut z);
            let beta = rz_new / rz;
            rz = rz_new;
            p.par_iter_mut()
                .zip(z.par_iter())
                .for_each(|(p, z)| *p = z + beta * *p);
        }
        if !rec.is_finite() {
            return Err("PCG_NONFINITE_RESIDUAL".into());
        }
        rel = true_residual(op, b, x, &mut r).sqrt() / b_norm;
        if pass > 0 && rel > rtol && rel > 0.5 * pass_start {
            break;
        }
        pass += 1;
    }
    if !rel.is_finite() {
        return Err("PCG_NONFINITE_RESIDUAL".into());
    }
    Ok(SolveStats {
        iterations: it,
        relative_residual: rel,
        converged: rel <= rtol,
    })
}

/// Fixed chunk length (a multiple of 3) of the fused PCG vector passes.
/// Changing it changes results in the last bits.
pub(crate) const FUSED_CHUNK: usize = 3 * 1024;

/// `x += a p; r -= a q`, returning `r . r` (one pass, fixed chunks).
pub(crate) fn update_xr(alpha: f64, x: &mut [f64], r: &mut [f64], p: &[f64], q: &[f64]) -> f64 {
    let partials: Vec<f64> = x
        .par_chunks_mut(FUSED_CHUNK)
        .zip(r.par_chunks_mut(FUSED_CHUNK))
        .zip(p.par_chunks(FUSED_CHUNK).zip(q.par_chunks(FUSED_CHUNK)))
        .map(|((xc, rc), (pc, qc))| {
            let mut s = 0.0;
            for ((x, r), (p, q)) in xc.iter_mut().zip(rc.iter_mut()).zip(pc.iter().zip(qc)) {
                *x += alpha * p;
                *r -= alpha * q;
                s += *r * *r;
            }
            s
        })
        .collect();
    partials.iter().sum()
}

impl SolverBackend for JacobiPcg {
    fn name(&self) -> &'static str {
        "jacobi-pcg"
    }

    fn description(&self) -> String {
        "jacobi-pcg (matrix-free, 3x3 block Jacobi, warm-started; converged on the true residual)"
            .into()
    }

    fn setup(
        &mut self,
        grid: &StructuredGrid,
        frozen_void: &[bool],
        fixed_dofs: &[bool],
        ke0: &Ke0,
    ) -> Result<(), String> {
        if frozen_void.len() != grid.cells() {
            return Err("SOLVER_FROZEN_MASK_SIZE".into());
        }
        self.op = Some(HexOperator::new(grid, ke0.k, fixed_dofs.to_vec())?);
        self.update(&vec![1.0; grid.cells()])
    }

    fn update(&mut self, element_scale: &[f64]) -> Result<(), String> {
        let op = self.op.as_mut().ok_or("SOLVER_NOT_SET_UP")?;
        if element_scale.len() != op.scale.len()
            || element_scale.iter().any(|s| !s.is_finite() || *s <= 0.0)
        {
            return Err("SOLVER_SCALE_INVALID".into());
        }
        op.scale.copy_from_slice(element_scale);
        self.inv_diag = op.block_diagonal_inverse()?;
        Ok(())
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        if let Some(op) = &self.op {
            op.apply(x, y);
        }
    }

    fn element_energies(&self, x: &[f64], out: &mut [f64]) {
        if let Some(op) = &self.op {
            op.element_energies(x, out);
        }
    }

    fn solve(
        &self,
        b: &[f64],
        x: &mut [f64],
        rtol: f64,
        max_it: usize,
    ) -> Result<SolveStats, String> {
        jacobi_pcg(self.op()?, &self.inv_diag, b, x, rtol, max_it)
    }
}

/// Backend choice of a `generate` run (`solver` in the spec, `--solver` on
/// the CLI).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SolverKind {
    Jacobi,
    Gmg,
    /// Explicit optional CUDA process backend with CPU fallback.
    Cuda,
    /// GMG from `AUTO_GMG_MIN_CELLS` cells, Jacobi-PCG below.
    #[default]
    Auto,
}

/// Cell count from which `auto` picks GMG (measured in M1b after the review
/// fixes: GMG is 1.6x faster per TO iteration at 6,144 cells and 3x at
/// 14,400; see outputs/stage3-m1b-20261029/README.md).
pub const AUTO_GMG_MIN_CELLS: usize = 6_000;

impl SolverKind {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "jacobi" => Ok(Self::Jacobi),
            "gmg" => Ok(Self::Gmg),
            "auto" => Ok(Self::Auto),
            "cuda" => Ok(Self::Cuda),
            _ => Err(format!("SOLVER_UNKNOWN: {s} (jacobi|gmg|auto|cuda)")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Jacobi => "jacobi",
            Self::Gmg => "gmg",
            Self::Auto => "auto",
            Self::Cuda => "cuda",
        }
    }

    /// The concrete backend (`Jacobi` or `Gmg`) for a grid of `cells`.
    pub fn resolve(self, cells: usize) -> Self {
        match self {
            Self::Auto if cells >= AUTO_GMG_MIN_CELLS => Self::Gmg,
            Self::Auto => Self::Jacobi,
            k => k,
        }
    }

    /// A fresh backend for a grid of `cells`.
    pub fn backend(self, cells: usize) -> Box<dyn SolverBackend> {
        match self.resolve(cells) {
            Self::Gmg => Box::new(crate::gmg::GmgPcg32::new()),
            Self::Cuda => Box::new(crate::cuda::CudaPcg::default()),
            _ => Box::new(JacobiPcg::new()),
        }
    }
}

impl SolverBackend for Box<dyn SolverBackend> {
    fn checkpoint_identity(&self) -> Option<String> {
        (**self).checkpoint_identity()
    }
    fn name(&self) -> &'static str {
        (**self).name()
    }
    fn description(&self) -> String {
        (**self).description()
    }
    fn info(&self) -> serde_json::Value {
        (**self).info()
    }
    fn warnings(&self) -> Vec<String> {
        (**self).warnings()
    }
    fn setup(
        &mut self,
        grid: &StructuredGrid,
        frozen_void: &[bool],
        fixed_dofs: &[bool],
        ke0: &Ke0,
    ) -> Result<(), String> {
        (**self).setup(grid, frozen_void, fixed_dofs, ke0)
    }
    fn update(&mut self, element_scale: &[f64]) -> Result<(), String> {
        (**self).update(element_scale)
    }
    fn solve(
        &self,
        b: &[f64],
        x: &mut [f64],
        rtol: f64,
        max_it: usize,
    ) -> Result<SolveStats, String> {
        (**self).solve(b, x, rtol, max_it)
    }
    fn apply(&self, x: &[f64], y: &mut [f64]) {
        (**self).apply(x, y)
    }
    fn element_energies(&self, x: &[f64], out: &mut [f64]) {
        (**self).element_energies(x, out)
    }
    fn solve_many(
        &self,
        b: &[&[f64]],
        x: &mut [Vec<f64>],
        rtol: f64,
        max_it: usize,
    ) -> Result<Vec<SolveStats>, String> {
        (**self).solve_many(b, x, rtol, max_it)
    }
}
