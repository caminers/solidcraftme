//! Heaviside (tanh) projection with threshold eta and sharpness beta.

pub fn project(x: f64, beta: f64, eta: f64) -> f64 {
    let d = (beta * eta).tanh() + (beta * (1.0 - eta)).tanh();
    ((beta * eta).tanh() + (beta * (x - eta)).tanh()) / d
}

/// The `x` in [0, 1] with `project(x, beta, eta) == y`, by bisection (the
/// projection is increasing). `y` outside [0, 1] clamps to an end.
pub fn inverse(y: f64, beta: f64, eta: f64) -> f64 {
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for _ in 0..100 {
        let mid = 0.5 * (lo + hi);
        if project(mid, beta, eta) < y {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// dH/dx in the sech^2 form: `1 - tanh^2` rounds to exactly 0 once
/// beta |x - eta| exceeds about 19, while `1 / cosh^2` stays accurate until
/// cosh overflows (argument above about 710).
pub fn derivative(x: f64, beta: f64, eta: f64) -> f64 {
    let d = (beta * eta).tanh() + (beta * (1.0 - eta)).tanh();
    let c = (beta * (x - eta)).cosh();
    beta / (c * c * d)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoints_and_derivative() {
        for beta in [1.0, 4.0, 16.0] {
            assert!(project(0.0, beta, 0.5).abs() < 1e-15);
            assert!((project(1.0, beta, 0.5) - 1.0).abs() < 1e-15);
            let x = 0.37;
            let h = 1e-6;
            let fd = (project(x + h, beta, 0.5) - project(x - h, beta, 0.5)) / (2.0 * h);
            assert!((fd - derivative(x, beta, 0.5)).abs() < 1e-6 * fd.abs().max(1.0));
        }
        // Saturated cells keep a positive (tiny) derivative at large beta.
        for beta in [32.0, 64.0, 128.0] {
            assert!(derivative(0.0, beta, 0.5) > 0.0);
            assert!(derivative(1.0, beta, 0.5) > 0.0);
        }
    }
}
