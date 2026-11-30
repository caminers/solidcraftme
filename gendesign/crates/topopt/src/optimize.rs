//! SIMP + density filter + Heaviside projection + OC loop (plan step 6).
use crate::am_filter::{AmCache, AmFilter};
use crate::filter::DensityFilter;
use crate::grid::CellClass;
use crate::oc::{self, OcInput};
use crate::par;
use crate::problem::Problem;
use crate::projection;
use crate::solver::{SolveStats, SolverBackend};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::sync::Mutex;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryRow {
    pub iteration: usize,
    pub beta: f64,
    pub objective: f64,
    pub compliance_j: Vec<f64>,
    /// Mean physical density over Design cells of the analysed field.
    pub volume_fraction: f64,
    pub gray_fraction: f64,
    /// Max |x_new - x| over Design cells.
    pub change: f64,
    /// Max |rho_phys(x_new) - rho_phys(x)| over Design cells.
    pub change_phys: f64,
    /// OC volume evaluations in this update.
    pub oc_trials: usize,
    /// Projected volume of x_new minus the target; nonzero beyond the OC
    /// tolerance only when the move limits made the target unreachable.
    pub oc_volume_error: f64,
    pub rtol: f64,
    /// Linear solver backend (`SolverBackend::name`).
    pub solver: Cow<'static, str>,
    /// PCG iterations per solve (one per load case).
    pub pcg_iterations: Vec<usize>,
    pub relative_residuals: Vec<f64>,
    /// Wall time of the backend update (operator and preconditioner
    /// rebuild) and of the solves in this iteration.
    pub update_s: f64,
    pub solve_s: f64,
    pub seconds: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Evaluation {
    pub objective: f64,
    pub compliance_j: Vec<f64>,
    pub stats: Vec<SolveStats>,
    pub volume_fraction: f64,
    /// Fraction of Design cells with 0.1 < rho < 0.9.
    pub gray_fraction: f64,
    /// 4 * mean rho (1 - rho) over Design cells.
    pub nondiscreteness: f64,
    pub update_s: f64,
    pub solve_s: f64,
}

pub struct Outcome {
    pub history: Vec<HistoryRow>,
    pub x: Vec<f64>,
    pub rho_phys: Vec<f64>,
    /// The filtered density of `x` before projection (0 on void cells). Smooth,
    /// so the exact output contours it instead of the near-binary `rho_phys`.
    pub rho_tilde: Vec<f64>,
    pub final_eval: Evaluation,
    pub max_displacement_mm: Vec<f64>,
    pub converged: bool,
    pub iterations: usize,
    pub beta: f64,
    pub unconverged_solves: usize,
    /// OC updates that missed the volume target (move limits too tight).
    pub oc_volume_misses: usize,
}

/// Loop state after one iteration (beta already advanced), enough for a
/// faithful resume apart from the warm-start displacements.
pub struct RunState<'s> {
    /// Completed iterations.
    pub iteration: usize,
    pub beta: f64,
    pub at_beta: usize,
    pub lambda: Option<f64>,
    pub normalizers: &'s [f64],
    pub x: &'s [f64],
    pub moves: &'s [f64],
    pub prev_step: &'s [f64],
}

/// An owned [`RunState`] read back from a checkpoint, plus the history rows
/// before it (the stagnation test looks back over them). A resume starts its
/// solves cold, so it is close to, not bitwise equal to, an uninterrupted run.
#[derive(Clone, Debug)]
pub struct ResumeState {
    pub iteration: usize,
    pub beta: f64,
    pub at_beta: usize,
    pub lambda: Option<f64>,
    pub normalizers: Vec<f64>,
    pub x: Vec<f64>,
    pub moves: Vec<f64>,
    pub prev_step: Vec<f64>,
    pub history: Vec<HistoryRow>,
}

/// Error a run returns when its iteration callback asked it to stop.
pub const STOPPED: &str = "OPTIMIZE_STOPPED";

pub struct Optimizer<'a, B: SolverBackend> {
    pub problem: &'a Problem,
    backend: B,
    filter: DensityFilter,
    design: Vec<usize>,
    is_design: Vec<bool>,
    /// Displacements per case (m), warm starts for the next solve.
    pub u: Vec<Vec<f64>>,
    normalizers: Option<Vec<f64>>,
    pub rho_phys: Vec<f64>,
    /// Gradients w.r.t. x of the objective and the volume fraction.
    pub grad: Vec<f64>,
    pub dv: Vec<f64>,
    /// Layer-wise overhang filter, between the density filter and the
    /// projection (`optimizer.overhang_filter`).
    am: Option<AmFilter>,
    /// The last filter input, its (printed) output and the overhang filter's
    /// forward pass: the last OC trial is the next x, so `physical(x_new)` and
    /// the next `evaluate` reuse it.
    filtered: Mutex<Filtered>,
    /// Volume fraction target; `problem.volume_fraction` unless an
    /// auto-strengthen attempt raised it.
    target: f64,
}

#[derive(Default)]
struct Filtered {
    input: Vec<f64>,
    tilde: Vec<f64>,
    am: Option<AmCache>,
}

/// The field the projection sees: the density filter of `x`, then the
/// overhang filter when the spec turns it on. Used by the optimizer and by
/// tools that rebuild the contoured field from a saved `x`.
pub fn printed_field(problem: &Problem, x: &[f64]) -> Result<Vec<f64>, String> {
    let filter = DensityFilter::new(&problem.grid, &problem.classes, problem.filter_radius_mm)?;
    let mut tilde = vec![0.0; x.len()];
    filter.apply(x, &mut tilde);
    Ok(match problem.params.overhang_angle() {
        Some(a) => AmFilter::new(&problem.grid, &problem.classes, a)?
            .forward(&tilde)
            .printed()
            .to_vec(),
        None => tilde,
    })
}

impl<'a, B: SolverBackend> Optimizer<'a, B> {
    pub fn new(problem: &'a Problem, mut backend: B) -> Result<Self, String> {
        let frozen: Vec<bool> = problem.classes.iter().map(|c| c.is_void()).collect();
        backend.setup(&problem.grid, &frozen, &problem.fixed, &problem.ke0)?;
        let filter = DensityFilter::new(&problem.grid, &problem.classes, problem.filter_radius_mm)?;
        let is_design: Vec<bool> = problem
            .classes
            .iter()
            .map(|c| *c == CellClass::Design)
            .collect();
        let design: Vec<usize> = (0..is_design.len()).filter(|&e| is_design[e]).collect();
        let am = match problem.params.overhang_angle() {
            Some(a) => Some(AmFilter::new(&problem.grid, &problem.classes, a)?),
            None => None,
        };
        if design.is_empty() {
            return Err("OPTIMIZE_NO_DESIGN_CELLS".into());
        }
        let n = problem.grid.cells();
        let ndof = problem.grid.dofs();
        Ok(Self {
            problem,
            backend,
            filter,
            am,
            design,
            is_design,
            u: vec![vec![0.0; ndof]; problem.cases.len()],
            normalizers: None,
            rho_phys: vec![0.0; n],
            grad: vec![0.0; n],
            dv: vec![0.0; n],
            filtered: Mutex::new(Filtered::default()),
            target: problem.volume_fraction,
        })
    }

    /// `f(filtered x)` (after the overhang filter when it is on), filtering
    /// only when `x` differs (bitwise) from the last input.
    fn with_filtered<R>(&self, x: &[f64], f: impl FnOnce(&[f64]) -> R) -> R {
        self.with_filtered_cache(x, |tilde, _| f(tilde))
    }

    fn with_filtered_cache<R>(
        &self,
        x: &[f64],
        f: impl FnOnce(&[f64], Option<&AmCache>) -> R,
    ) -> R {
        let mut c = self.filtered.lock().unwrap_or_else(|e| e.into_inner());
        let Filtered { input, tilde, am } = &mut *c;
        let same =
            input.len() == x.len() && input.iter().zip(x).all(|(a, b)| a.to_bits() == b.to_bits());
        if !same {
            tilde.resize(x.len(), 0.0);
            self.filter.apply(x, tilde);
            input.clear();
            input.extend_from_slice(x);
            *am = self.am.as_ref().map(|a| a.forward(tilde));
        }
        match am {
            Some(cache) => f(cache.printed(), Some(cache)),
            None => f(tilde, None),
        }
    }

    /// Chain d/d(printed) back through the overhang filter (identity when off)
    /// for the current filter input `x`.
    fn am_adjoint(&self, x: &[f64], g: Vec<f64>) -> Vec<f64> {
        match &self.am {
            None => g,
            Some(am) => self.with_filtered_cache(x, |_, cache| match cache {
                Some(c) => am.adjoint(c, &g),
                None => g,
            }),
        }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn design_cells(&self) -> &[usize] {
        &self.design
    }

    pub fn set_normalizers(&mut self, n: Vec<f64>) {
        self.normalizers = Some(n);
    }

    pub fn normalizers(&self) -> Option<&[f64]> {
        self.normalizers.as_deref()
    }

    /// Replace the volume fraction target (auto-strengthen).
    pub fn set_volume_target(&mut self, vf: f64) {
        self.target = vf;
    }

    pub fn volume_target(&self) -> f64 {
        self.target
    }

    /// Filtered and physical densities for design variables `x`.
    pub fn physical(&self, x: &[f64], beta: f64) -> (Vec<f64>, Vec<f64>) {
        let eta = self.problem.params.eta;
        let tilde = self.with_filtered(x, <[f64]>::to_vec);
        let phys: Vec<f64> = tilde
            .par_iter()
            .zip(self.problem.classes.par_iter())
            .map(|(t, c)| match c {
                CellClass::Design => projection::project(*t, beta, eta),
                CellClass::Preserve => 1.0,
                _ => 0.0,
            })
            .collect();
        (tilde, phys)
    }

    fn design_mean(&self, f: impl Fn(usize) -> f64 + Sync) -> f64 {
        let d = &self.design;
        par::sum_by(d.len(), |k| f(d[k])) / d.len() as f64
    }

    /// Projected design volume fraction of `x`.
    pub fn volume_of(&self, x: &[f64], beta: f64) -> f64 {
        let eta = self.problem.params.eta;
        self.with_filtered(x, |tilde| {
            self.design_mean(|e| projection::project(tilde[e], beta, eta))
        })
    }

    /// Analyse `x`; when `gradients`, fill `grad` and `dv`.
    pub fn evaluate(
        &mut self,
        x: &[f64],
        beta: f64,
        rtol: f64,
        gradients: bool,
    ) -> Result<Evaluation, String> {
        let p = &self.problem.params;
        let (penal, emin, eta) = (p.penal, p.emin, p.eta);
        let (tilde, phys) = self.physical(x, beta);
        let scale: Vec<f64> = phys
            .par_iter()
            .map(|r| emin + r.powf(penal) * (1.0 - emin))
            .collect();
        let t_update = std::time::Instant::now();
        self.backend.update(&scale)?;
        let update_s = t_update.elapsed().as_secs_f64();
        let problem = self.problem;
        let rhs: Vec<&[f64]> = problem.cases.iter().map(|c| c.rhs.as_slice()).collect();
        let t_solve = std::time::Instant::now();
        let stats = self
            .backend
            .solve_many(&rhs, &mut self.u, rtol, p.max_pcg_iterations)?;
        let solve_s = t_solve.elapsed().as_secs_f64();
        let compliance: Vec<f64> = rhs
            .iter()
            .zip(&self.u)
            .map(|(b, u)| par::dot(b, u))
            .collect();
        if self.normalizers.is_none() {
            self.normalizers = Some(if p.normalize_cases {
                compliance
                    .iter()
                    .map(|c| if *c > 0.0 { *c } else { 1.0 })
                    .collect()
            } else {
                vec![1.0; compliance.len()]
            });
        }
        let norms = self.normalizers.clone().unwrap_or_default();
        let objective: f64 = self
            .problem
            .cases
            .iter()
            .zip(&compliance)
            .zip(&norms)
            .map(|((c, v), n)| c.weight * v / n)
            .sum();
        if gradients {
            let n = phys.len();
            let mut dphys = vec![0.0; n];
            let mut energy = vec![0.0; n];
            for (i, case) in self.problem.cases.iter().enumerate() {
                self.backend.element_energies(&self.u[i], &mut energy);
                let w = case.weight / norms[i];
                dphys
                    .par_iter_mut()
                    .zip(energy.par_iter())
                    .zip(phys.par_iter())
                    .for_each(|((d, e), r)| {
                        *d -= w * penal * r.powf(penal - 1.0) * (1.0 - emin) * e;
                    });
            }
            let nd = self.design.len() as f64;
            let is_design = &self.is_design;
            let g_tilde: Vec<f64> = (0..n)
                .into_par_iter()
                .map(|e| {
                    if is_design[e] {
                        dphys[e] * projection::derivative(tilde[e], beta, eta)
                    } else {
                        0.0
                    }
                })
                .collect();
            let v_tilde: Vec<f64> = (0..n)
                .into_par_iter()
                .map(|e| {
                    if is_design[e] {
                        projection::derivative(tilde[e], beta, eta) / nd
                    } else {
                        0.0
                    }
                })
                .collect();
            let g_tilde = self.am_adjoint(x, g_tilde);
            let v_tilde = self.am_adjoint(x, v_tilde);
            self.filter.adjoint(&g_tilde, &mut self.grad);
            self.filter.adjoint(&v_tilde, &mut self.dv);
            for ((g, v), d) in self.grad.iter_mut().zip(self.dv.iter_mut()).zip(is_design) {
                if !d {
                    *g = 0.0;
                    *v = 0.0;
                }
            }
        }
        let volume_fraction = self.design_mean(|e| phys[e]);
        let gray_fraction =
            self.design_mean(|e| f64::from(u8::from(phys[e] > 0.1 && phys[e] < 0.9)));
        let nondiscreteness = 4.0 * self.design_mean(|e| phys[e] * (1.0 - phys[e]));
        self.rho_phys = phys;
        Ok(Evaluation {
            objective,
            compliance_j: compliance,
            stats,
            volume_fraction,
            gray_fraction,
            nondiscreteness,
            update_s,
            solve_s,
        })
    }

    pub fn max_displacement_mm(&self) -> Vec<f64> {
        self.u
            .iter()
            .map(|u| {
                1e3 * par::max_by(u.len() / 3, |n| {
                    (u[3 * n] * u[3 * n]
                        + u[3 * n + 1] * u[3 * n + 1]
                        + u[3 * n + 2] * u[3 * n + 2])
                        .sqrt()
                })
            })
            .collect()
    }

    /// Run the optimization from `problem.initial_x`. `on_iteration` sees each
    /// history row and the loop state after that iteration.
    pub fn run<F: FnMut(&HistoryRow, &RunState)>(
        &mut self,
        on_iteration: F,
    ) -> Result<Outcome, String> {
        let x0 = self.problem.initial_x.clone();
        self.run_from(x0, on_iteration)
    }

    /// Run from the design `x0` (a warm start) with the beta schedule from
    /// `beta_start`.
    pub fn run_from<F: FnMut(&HistoryRow, &RunState)>(
        &mut self,
        x0: Vec<f64>,
        mut on_iteration: F,
    ) -> Result<Outcome, String> {
        self.run_controlled(x0, None, |row, st| {
            on_iteration(row, st);
            true
        })
    }

    /// [`Self::run_from`], optionally continuing from `resume` (which then
    /// replaces `x0`). `on_iteration` returns false to stop the run, which
    /// then fails with [`STOPPED`] after the callback has seen that
    /// iteration's state.
    pub fn run_controlled<F: FnMut(&HistoryRow, &RunState) -> bool>(
        &mut self,
        x0: Vec<f64>,
        resume: Option<ResumeState>,
        mut on_iteration: F,
    ) -> Result<Outcome, String> {
        if x0.len() != self.problem.grid.cells() {
            return Err("OPTIMIZE_X0_SIZE".into());
        }
        let start = std::time::Instant::now();
        let p = self.problem.params.clone();
        let n = x0.len();
        let mut x = x0;
        let mut beta = p.beta_start;
        let mut at_beta = 0;
        let mut history: Vec<HistoryRow> = Vec::new();
        let mut converged = false;
        let mut moves = vec![p.move_limit; n];
        let mut prev_step = vec![0.0; n];
        let mut unconverged = 0;
        let mut lambda: Option<f64> = None;
        let mut volume_misses = 0;
        let mut first = 0;
        if let Some(r) = resume {
            if [r.x.len(), r.moves.len(), r.prev_step.len()] != [n; 3]
                || r.normalizers.len() != self.problem.cases.len()
                || r.history.len() != r.iteration
            {
                return Err("OPTIMIZE_RESUME_MISMATCH".into());
            }
            x = r.x;
            beta = r.beta;
            at_beta = r.at_beta;
            lambda = r.lambda;
            moves = r.moves;
            prev_step = r.prev_step;
            history = r.history;
            first = r.iteration;
            self.normalizers = Some(r.normalizers);
        }
        let target = self.target;
        for it in first..p.max_iterations {
            let rtol = if beta >= 8.0 {
                p.rtol_late
            } else {
                p.rtol_early
            };
            let ev = self.evaluate(&x, beta, rtol, true)?;
            unconverged += ev.stats.iter().filter(|s| !s.converged).count();
            let oc = {
                let input = OcInput {
                    x: &x,
                    dc: &self.grad,
                    dv: &self.dv,
                    design: &self.design,
                    move_limit: &moves,
                    target,
                    lambda_hint: lambda,
                    volume_tol: p.oc_volume_tol,
                };
                oc::update(&input, |xn| self.volume_of(xn, beta))
            };
            lambda = Some(oc.lambda);
            if !oc.reached {
                volume_misses += 1;
            }
            let x_new = oc.x;
            let design = &self.design;
            let change = par::max_by(design.len(), |k| {
                let e = design[k];
                (x_new[e] - x[e]).abs()
            });
            let (_, phys_new) = self.physical(&x_new, beta);
            let rho = &self.rho_phys;
            let change_phys = par::max_by(design.len(), |k| {
                let e = design[k];
                (phys_new[e] - rho[e]).abs()
            });
            if p.adaptive_move {
                for &e in &self.design {
                    let step = x_new[e] - x[e];
                    let trend = step * prev_step[e];
                    if trend < 0.0 {
                        moves[e] = (moves[e] * 0.7).max(p.min_move);
                    } else if trend > 0.0 {
                        moves[e] = (moves[e] * 1.2).min(p.move_limit);
                    }
                    prev_step[e] = step;
                }
            }
            x = x_new;
            let row = HistoryRow {
                iteration: it,
                beta,
                objective: ev.objective,
                compliance_j: ev.compliance_j.clone(),
                volume_fraction: ev.volume_fraction,
                gray_fraction: ev.gray_fraction,
                change,
                change_phys,
                oc_trials: oc.trials,
                oc_volume_error: oc.volume - target,
                rtol,
                solver: Cow::Borrowed(self.backend.name()),
                pcg_iterations: ev.stats.iter().map(|s| s.iterations).collect(),
                relative_residuals: ev.stats.iter().map(|s| s.relative_residual).collect(),
                update_s: ev.update_s,
                solve_s: ev.solve_s,
                seconds: start.elapsed().as_secs_f64(),
            };
            history.push(row);
            at_beta += 1;
            // Settled: max |dx| < change_tol, or, over each of the last
            // objective_window iterations at this beta, max |d rho_phys| <
            // change_tol and an objective range within objective_tol
            // (relative). The second form ignores design variables whose
            // filtered density is saturated by the projection.
            let w = p.objective_window;
            let stagnant = w > 0 && at_beta >= w && {
                let rows = &history[history.len() - w..];
                let (lo, hi) = rows
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |a, r| {
                        (a.0.min(r.objective), a.1.max(r.objective))
                    });
                rows.iter().all(|r| r.change_phys < p.change_tol)
                    && hi - lo <= p.objective_tol * hi.abs()
            };
            let settled = change < p.change_tol || stagnant;
            if beta >= p.beta_max && settled && at_beta >= p.min_iterations_at_beta_max {
                converged = true;
            } else if beta < p.beta_max && (settled || at_beta >= p.beta_interval) {
                beta = (2.0 * beta).min(p.beta_max);
                at_beta = 0;
                moves.fill(p.move_limit);
                prev_step.fill(0.0);
            }
            let norms = self.normalizers.clone().unwrap_or_default();
            let mut go_on = true;
            if let Some(row) = history.last() {
                go_on = on_iteration(
                    row,
                    &RunState {
                        iteration: it + 1,
                        beta,
                        at_beta,
                        lambda,
                        normalizers: &norms,
                        x: &x,
                        moves: &moves,
                        prev_step: &prev_step,
                    },
                );
            }
            if !go_on {
                return Err(STOPPED.into());
            }
            if converged {
                break;
            }
        }
        let final_eval = self.evaluate(&x, beta, p.rtol_final, false)?;
        unconverged += final_eval.stats.iter().filter(|s| !s.converged).count();
        let rho_tilde = self.with_filtered(&x, <[f64]>::to_vec);
        Ok(Outcome {
            iterations: history.len(),
            history,
            rho_phys: self.rho_phys.clone(),
            rho_tilde,
            x,
            max_displacement_mm: self.max_displacement_mm(),
            final_eval,
            converged,
            beta,
            unconverged_solves: unconverged,
            oc_volume_misses: volume_misses,
        })
    }
}
