//! Banded Cholesky in FP64 for the multigrid coarsest level.
//!
//! The matrix is stored as its lower band, row by row: row `i` holds columns
//! `i - bw ..= i`. A structured grid numbered with its two shortest axes
//! fastest has a narrow band, so factoring costs about `n * bw^2 / 2` and
//! runs sequentially in a fixed order (bit-identical for any thread count).

/// A pivot at or below `PIVOT_REL` times its original diagonal (or a
/// non-finite one) is a breakdown.
const PIVOT_REL: f64 = 1e-14;
/// First diagonal shift tried after a breakdown, the factor between tries,
/// and the largest shift tried.
const SHIFT_FIRST: f64 = 1e-12;
const SHIFT_STEP: f64 = 100.0;
const SHIFT_MAX: f64 = 1.0;

#[derive(Clone, Debug)]
pub struct BandCholesky {
    n: usize,
    bw: usize,
    a: Vec<f64>,
    /// The assembled matrix, kept for a shifted refactorization.
    orig: Vec<f64>,
    /// `tau` of the last factorization, which factored `A + tau diag(A)`
    /// (0 unless `A` broke down).
    pub shift: f64,
}

impl BandCholesky {
    pub fn new(n: usize, bw: usize) -> Self {
        Self {
            n,
            bw,
            a: vec![0.0; n * (bw + 1)],
            orig: Vec::new(),
            shift: 0.0,
        }
    }

    pub fn n(&self) -> usize {
        self.n
    }

    pub fn bandwidth(&self) -> usize {
        self.bw
    }

    pub fn clear(&mut self) {
        self.a.fill(0.0);
        self.shift = 0.0;
    }

    #[inline]
    fn idx(&self, i: usize, j: usize) -> usize {
        i * (self.bw + 1) + (j + self.bw - i)
    }

    /// `A[i][j] += v` (and its mirror). `|i - j|` must not exceed the band.
    #[inline]
    pub fn add(&mut self, i: usize, j: usize, v: f64) {
        let (i, j) = if i >= j { (i, j) } else { (j, i) };
        debug_assert!(i - j <= self.bw);
        let k = self.idx(i, j);
        self.a[k] += v;
    }

    /// In-place `A = L L^T`. If a pivot breaks down (`A` is not numerically
    /// SPD), the factorization restarts on `A + tau diag(A)` with `tau` from
    /// 1e-12, raised 100x per try up to 1; `shift` records the `tau` used.
    pub fn factor(&mut self) -> Result<(), String> {
        self.shift = 0.0;
        self.orig.clone_from(&self.a);
        if self.factor_in_place().is_ok() {
            return Ok(());
        }
        let w = self.bw + 1;
        let mut tau = SHIFT_FIRST;
        while tau <= SHIFT_MAX {
            self.a.copy_from_slice(&self.orig);
            for i in 0..self.n {
                let d = &mut self.a[i * w + self.bw];
                *d += tau * d.abs();
            }
            if self.factor_in_place().is_ok() {
                self.shift = tau;
                return Ok(());
            }
            tau *= SHIFT_STEP;
        }
        Err("BAND_CHOLESKY_NOT_SPD".into())
    }

    /// Crout, row by row. The inner dot products use four fixed partial
    /// sums (deterministic, and about 2.5x faster than one running sum).
    /// Returns the first row whose pivot broke down.
    fn factor_in_place(&mut self) -> Result<(), usize> {
        let (n, bw) = (self.n, self.bw);
        let w = bw + 1;
        for i in 0..n {
            let lo = i.saturating_sub(bw);
            let (before, rest) = self.a.split_at_mut(i * w);
            let row_i = &mut rest[..w];
            // Row r stores column c at position c + bw - r.
            for j in lo..i {
                let row_j = &before[j * w..(j + 1) * w];
                let len = j - lo;
                let s = dot4(
                    &row_i[lo + bw - i..lo + bw - i + len],
                    &row_j[lo + bw - j..lo + bw - j + len],
                );
                row_i[j + bw - i] = (row_i[j + bw - i] - s) / row_j[bw];
            }
            let orig = row_i[bw];
            let s = dot4(&row_i[lo + bw - i..bw], &row_i[lo + bw - i..bw]);
            let d = orig - s;
            if !(d.is_finite() && d > PIVOT_REL * orig.abs()) {
                return Err(i);
            }
            row_i[bw] = d.sqrt();
        }
        Ok(())
    }

    /// Solve `L L^T x = b` in place.
    pub fn solve(&self, x: &mut [f64]) {
        let (n, bw) = (self.n, self.bw);
        let w = bw + 1;
        for i in 0..n {
            let lo = i.saturating_sub(bw);
            let row = &self.a[i * w..(i + 1) * w];
            let mut s = 0.0;
            for c in lo..i {
                s += row[c + bw - i] * x[c];
            }
            x[i] = (x[i] - s) / row[bw];
        }
        for i in (0..n).rev() {
            let lo = i.saturating_sub(bw);
            let row = &self.a[i * w..(i + 1) * w];
            x[i] /= row[bw];
            let xi = x[i];
            for c in lo..i {
                x[c] -= row[c + bw - i] * xi;
            }
        }
    }
}

/// `a . b` (equal lengths) with four fixed partial sums.
#[inline]
fn dot4(a: &[f64], b: &[f64]) -> f64 {
    let (ac, ar) = a.as_chunks::<4>();
    let (bc, br) = b.as_chunks::<4>();
    let mut s4 = [0.0f64; 4];
    for (x, y) in ac.iter().zip(bc) {
        for k in 0..4 {
            s4[k] += x[k] * y[k];
        }
    }
    let mut s = (s4[0] + s4[1]) + (s4[2] + s4[3]);
    for (x, y) in ar.iter().zip(br) {
        s += x * y;
    }
    s
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::needless_range_loop)]
mod tests {
    use super::*;

    #[test]
    fn solves_banded_spd_system() {
        let (n, bw) = (40, 5);
        let mut dense = vec![vec![0.0; n]; n];
        let mut m = BandCholesky::new(n, bw);
        for i in 0..n {
            for j in i.saturating_sub(bw)..=i {
                let v = if i == j {
                    20.0 + i as f64 * 0.1
                } else {
                    ((i * 7 + j * 3) % 5) as f64 * 0.3 - 0.6
                };
                dense[i][j] = v;
                dense[j][i] = v;
                m.add(i, j, v);
            }
        }
        m.factor().unwrap();
        assert_eq!(m.shift, 0.0);
        let b: Vec<f64> = (0..n).map(|i| (i as f64 * 0.37).sin()).collect();
        let mut x = b.clone();
        m.solve(&mut x);
        for i in 0..n {
            let ax: f64 = (0..n).map(|j| dense[i][j] * x[j]).sum();
            assert!((ax - b[i]).abs() < 1e-12, "row {i}: {ax} vs {}", b[i]);
        }
    }

    /// A singular matrix is factored with a small diagonal shift (the
    /// factor stays consistent and finite); an indefinite one is refused.
    #[test]
    fn breakdown_shifts_the_diagonal() {
        let mut m = BandCholesky::new(3, 2);
        // [[1, 1, 0], [1, 1, 0], [0, 0, 2]] is singular.
        m.add(0, 0, 1.0);
        m.add(1, 0, 1.0);
        m.add(1, 1, 1.0);
        m.add(2, 2, 2.0);
        m.factor().unwrap();
        assert!(m.shift > 0.0 && m.shift <= 1e-6, "{}", m.shift);
        let mut x = vec![1.0, 1.0, 2.0];
        m.solve(&mut x);
        assert!(x.iter().all(|v| v.is_finite()));
        assert!((x[2] - 1.0).abs() < 1e-9);
        // [[1, 2], [2, 1]] has eigenvalue -1; a shift up to diag(A) cannot fix it.
        let mut m = BandCholesky::new(2, 1);
        m.add(0, 0, 1.0);
        m.add(1, 0, 2.0);
        m.add(1, 1, 1.0);
        assert!(m.factor().is_err());
    }
}
