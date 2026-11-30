//! Deterministic parallel reductions.
//!
//! Every reduction splits its input into fixed-size chunks (independent of the
//! thread count), sums each chunk sequentially and then sums the chunk
//! partials sequentially in chunk order. Results are therefore bit-identical
//! for any number of threads. Element-wise kernels write disjoint outputs and
//! are deterministic without further care.
use rayon::prelude::*;

/// Reduction chunk length. Changing it changes results in the last bits.
pub const CHUNK: usize = 4096;

pub fn sum(a: &[f64]) -> f64 {
    let partials: Vec<f64> = a.par_chunks(CHUNK).map(|c| c.iter().sum::<f64>()).collect();
    partials.iter().sum()
}

pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    let partials: Vec<f64> = a
        .par_chunks(CHUNK)
        .zip(b.par_chunks(CHUNK))
        .map(|(x, y)| x.iter().zip(y).map(|(p, q)| p * q).sum::<f64>())
        .collect();
    partials.iter().sum()
}

/// Sum of `f(i)` over `0..n` in fixed chunks.
pub fn sum_by<F: Fn(usize) -> f64 + Sync>(n: usize, f: F) -> f64 {
    let chunks = n.div_ceil(CHUNK);
    let partials: Vec<f64> = (0..chunks)
        .into_par_iter()
        .map(|c| (c * CHUNK..((c + 1) * CHUNK).min(n)).map(&f).sum::<f64>())
        .collect();
    partials.iter().sum()
}

/// Maximum of `f(i)` over `0..n` (order-independent; NaN propagates as NaN).
pub fn max_by<F: Fn(usize) -> f64 + Sync + Send>(n: usize, f: F) -> f64 {
    (0..n).into_par_iter().map(f).reduce(
        || f64::NEG_INFINITY,
        |a, b| {
            if a.is_nan() || b.is_nan() {
                f64::NAN
            } else {
                a.max(b)
            }
        },
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn thread_count_independent() {
        let v: Vec<f64> = (0..100_003)
            .map(|i| ((i as f64) * 0.37).sin() * 1e-3)
            .collect();
        let one = crate::thread_pool(1)
            .unwrap()
            .install(|| (sum(&v), dot(&v, &v), sum_by(v.len(), |i| v[i] * 3.0)));
        let many = crate::thread_pool(7)
            .unwrap()
            .install(|| (sum(&v), dot(&v, &v), sum_by(v.len(), |i| v[i] * 3.0)));
        assert_eq!(one.0.to_bits(), many.0.to_bits());
        assert_eq!(one.1.to_bits(), many.1.to_bits());
        assert_eq!(one.2.to_bits(), many.2.to_bits());
    }
}
