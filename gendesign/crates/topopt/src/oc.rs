//! Optimality-criteria update with bisection on the projected volume.
use rayon::prelude::*;

pub struct OcInput<'a> {
    pub x: &'a [f64],
    /// Objective gradient w.r.t. x (only entries in `design` are used).
    pub dc: &'a [f64],
    /// Volume-fraction gradient w.r.t. x.
    pub dv: &'a [f64],
    pub design: &'a [usize],
    /// Per-cell move limit.
    pub move_limit: &'a [f64],
    pub target: f64,
    /// Multiplier of the previous update (warm start); `None` starts at 1.
    pub lambda_hint: Option<f64>,
    /// Stop bisecting once |volume - target| <= this.
    pub volume_tol: f64,
}

pub struct OcResult {
    pub x: Vec<f64>,
    pub lambda: f64,
    /// Projected design volume fraction of `x`.
    pub volume: f64,
    /// |volume - target| <= volume_tol. False when the move limits make the
    /// target unreachable in this step.
    pub reached: bool,
    /// Number of volume evaluations.
    pub trials: usize,
}

/// `volume(x_new)` must evaluate the projected design volume fraction; it is
/// monotone non-increasing in lambda. Working in s = ln(lambda), the root is
/// bracketed around the hint with growing steps (starting at 5%) and then
/// found by Illinois regula falsi, which needs a few trials when lambda
/// changes little between iterations. The returned `x` is always the
/// argument of the last `volume` call.
pub fn update<F: FnMut(&[f64]) -> f64>(inp: &OcInput, mut volume: F) -> OcResult {
    let mut x_new = inp.x.to_vec();
    let mut trials = 0;
    let (target, tol) = (inp.target, inp.volume_tol);
    let mut vals = vec![0.0; inp.design.len()];
    // f(s) = volume at lambda = e^s, minus the target (non-increasing in s).
    let mut f = |s: f64, x_new: &mut Vec<f64>| {
        trials += 1;
        let lambda = s.exp();
        // Per-cell values in parallel (no reduction), then a serial scatter.
        vals.par_iter_mut()
            .zip(inp.design.par_iter())
            .for_each(|(v, &i)| {
                let x = inp.x[i];
                let lo = (x - inp.move_limit[i]).max(0.0);
                let hi = (x + inp.move_limit[i]).min(1.0);
                // A cell without volume sensitivity (fully saturated
                // projection) keeps its value instead of being driven down.
                let b = if inp.dv[i] > 0.0 {
                    (-inp.dc[i]).max(0.0) / (lambda * inp.dv[i])
                } else {
                    1.0
                };
                *v = (x * b.sqrt()).clamp(lo, hi);
            });
        for (&i, v) in inp.design.iter().zip(&vals) {
            x_new[i] = *v;
        }
        volume(x_new) - target
    };
    let s0 = inp
        .lambda_hint
        .filter(|l| l.is_finite() && *l > 0.0)
        .map_or(0.0, f64::ln);
    let f0 = f(s0, &mut x_new);
    let result = |x: Vec<f64>, s: f64, fs: f64, trials: usize| OcResult {
        x,
        lambda: s.exp(),
        volume: fs + target,
        reached: fs.abs() <= tol,
        trials,
    };
    if f0.abs() <= tol {
        return result(x_new, s0, f0, trials);
    }
    // Bracket: f(lo) > 0 >= f(hi). ln(1e-300) is about -690.
    const S_LIMIT: f64 = 690.0;
    let up = f0 > 0.0;
    let (mut lo, mut f_lo, mut hi, mut f_hi) = (s0, f0, s0, f0);
    let mut step = 0.05;
    loop {
        let s = if up {
            (hi + step).min(S_LIMIT)
        } else {
            (lo - step).max(-S_LIMIT)
        };
        let fs = f(s, &mut x_new);
        if fs.abs() <= tol {
            return result(x_new, s, fs, trials);
        }
        if up {
            (lo, f_lo) = (hi, f_hi);
            (hi, f_hi) = (s, fs);
            if fs <= 0.0 {
                break;
            }
        } else {
            (hi, f_hi) = (lo, f_lo);
            (lo, f_lo) = (s, fs);
            if fs > 0.0 {
                break;
            }
        }
        if s.abs() >= S_LIMIT {
            // Unreachable within the move limits: return the extreme step.
            return result(x_new, s, fs, trials);
        }
        step *= 2.0;
    }
    // Illinois regula falsi on [lo, hi]; `last` remembers which end moved.
    let (mut s_at, mut f_at) = if up { (hi, f_hi) } else { (lo, f_lo) };
    let mut last = 0i8;
    for _ in 0..200 {
        if hi - lo <= 1e-12 {
            break;
        }
        let mut s = (lo * f_hi - hi * f_lo) / (f_hi - f_lo);
        if !(s > lo && s < hi) {
            s = 0.5 * (lo + hi);
        }
        let fs = f(s, &mut x_new);
        (s_at, f_at) = (s, fs);
        if fs.abs() <= tol {
            break;
        }
        if fs > 0.0 {
            (lo, f_lo) = (s, fs);
            if last == 1 {
                f_hi *= 0.5;
            }
            last = 1;
        } else {
            (hi, f_hi) = (s, fs);
            if last == -1 {
                f_lo *= 0.5;
            }
            last = -1;
        }
    }
    if f_at.abs() > tol && s_at != hi {
        // Interval exhausted without meeting the tolerance: take the
        // feasible (volume <= target) side.
        f_at = f(hi, &mut x_new);
        s_at = hi;
    }
    result(x_new, s_at, f_at, trials)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Linear "volume" of x: hits the target, warm start needs few trials,
    /// and an unreachable target is reported.
    #[test]
    fn bisection_reaches_target_and_flags_unreachable() {
        let n = 100;
        let x: Vec<f64> = (0..n).map(|i| 0.2 + 0.006 * i as f64).collect();
        let dc: Vec<f64> = (0..n).map(|i| -1.0 - 0.01 * i as f64).collect();
        let dv = vec![1.0 / n as f64; n];
        let design: Vec<usize> = (0..n).collect();
        let moves = vec![0.2; n];
        let vol = |x: &[f64]| x.iter().sum::<f64>() / x.len() as f64;
        let mut inp = OcInput {
            x: &x,
            dc: &dc,
            dv: &dv,
            design: &design,
            move_limit: &moves,
            target: 0.4,
            lambda_hint: None,
            volume_tol: 1e-9,
        };
        let a = update(&inp, vol);
        assert!(a.reached && (a.volume - 0.4).abs() <= 1e-9);
        inp.lambda_hint = Some(a.lambda * 1.1);
        let b = update(&inp, vol);
        assert!(
            b.reached && b.trials < a.trials,
            "{} vs {}",
            b.trials,
            a.trials
        );
        let small = vec![0.001; n];
        inp.move_limit = &small;
        inp.target = 0.2;
        let c = update(&inp, vol);
        assert!(!c.reached && c.volume > 0.3);
        // Saturated cells (dv = 0) keep their value.
        let dv0 = vec![0.0; n];
        inp.dv = &dv0;
        inp.move_limit = &moves;
        let d = update(&inp, vol);
        assert!(d.x.iter().zip(&x).all(|(p, q)| p == q));
    }
}
