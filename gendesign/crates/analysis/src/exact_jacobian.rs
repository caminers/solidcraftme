//! Optional research-only exact dyadic Bernstein sign test for Hex8 determinants.
//! Positive coefficients imply a positive determinant throughout the reference
//! element, but do not establish global injectivity or mesh nonintersection.
use crate::fem::HexMesh;
use num_bigint::{BigInt, Sign};
use serde::{Deserialize, Serialize};

const SIGNS: [[i32; 3]; 8] = [
    [-1, -1, -1],
    [1, -1, -1],
    [1, 1, -1],
    [-1, 1, -1],
    [-1, -1, 1],
    [1, -1, 1],
    [1, 1, 1],
    [-1, 1, 1],
];
const T: [[i32; 3]; 3] = [[2, 0, 0], [-1, 4, -1], [0, 0, 2]];
const MAX_CELLS: usize = 120_000;
const MAX_EXPONENT_SPAN: i32 = 256;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExactJacobianReport {
    pub cells: usize,
    pub strictly_positive_cells: usize,
    /// Nonpositive coefficients do not alone prove inversion.
    pub inconclusive_cells: usize,
    pub first_inconclusive_cells: Vec<usize>,
    pub qualification: String,
}

pub(crate) fn components(value: f64) -> Result<(i64, i32), String> {
    if !value.is_finite() {
        return Err("EXACT_JACOBIAN_NONFINITE".into());
    }
    let bits = value.to_bits();
    let fraction = bits & ((1_u64 << 52) - 1);
    let exp = ((bits >> 52) & 0x7ff) as i32;
    if exp == 0 && fraction == 0 {
        return Ok((0, 0));
    }
    let mantissa = if exp == 0 {
        fraction
    } else {
        fraction | (1_u64 << 52)
    };
    let signed = if bits >> 63 == 0 {
        mantissa as i64
    } else {
        -(mantissa as i64)
    };
    Ok((signed, if exp == 0 { -1074 } else { exp - 1023 - 52 }))
}
fn determinant(a: &[BigInt; 3], b: &[BigInt; 3], c: &[BigInt; 3]) -> BigInt {
    &a[0] * (&b[1] * &c[2] - &b[2] * &c[1]) - &a[1] * (&b[0] * &c[2] - &b[2] * &c[0])
        + &a[2] * (&b[0] * &c[1] - &b[1] * &c[0])
}
fn coefficients_positive(points: &[[f64; 3]; 8]) -> Result<bool, String> {
    let mut values = [[(0_i64, 0_i32); 3]; 8];
    let (mut low, mut high) = (i32::MAX, i32::MIN);
    for i in 0..8 {
        for j in 0..3 {
            values[i][j] = components(points[i][j])?;
            if values[i][j].0 != 0 {
                low = low.min(values[i][j].1);
                high = high.max(values[i][j].1);
            }
        }
    }
    if low == i32::MAX {
        return Ok(false);
    }
    if high - low > MAX_EXPONENT_SPAN {
        return Err("EXACT_JACOBIAN_EXPONENT_SPAN_UNSUPPORTED".into());
    }
    let p: [[BigInt; 3]; 8] = std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let (mantissa, exp) = values[i][j];
            if mantissa == 0 {
                BigInt::from(0)
            } else {
                BigInt::from(mantissa) << ((exp - low) as usize)
            }
        })
    });
    let grid: Vec<BigInt> = (0..27)
        .map(|index| {
            let (r, s, t) = ((index / 9) - 1, ((index / 3) % 3) - 1, (index % 3) - 1);
            let mut cols: [[BigInt; 3]; 3] =
                std::array::from_fn(|_| std::array::from_fn(|_| BigInt::from(0)));
            for n in 0..8 {
                let [a, b, c] = SIGNS[n];
                let g = [
                    a * (1 + b * s) * (1 + c * t),
                    b * (1 + a * r) * (1 + c * t),
                    c * (1 + a * r) * (1 + b * s),
                ];
                for axis in 0..3 {
                    for j in 0..3 {
                        if g[axis] != 0 {
                            cols[axis][j] += (&p[n][j] - &p[0][j]) * g[axis];
                        }
                    }
                }
            }
            determinant(&cols[0], &cols[1], &cols[2])
        })
        .collect();
    for ti in &T {
        for tj in &T {
            for tk in &T {
                let mut coeff = BigInt::from(0);
                for a in 0..3 {
                    for b in 0..3 {
                        for c in 0..3 {
                            let factor = ti[a] * tj[b] * tk[c];
                            if factor != 0 {
                                coeff += &grid[a * 9 + b * 3 + c] * factor;
                            }
                        }
                    }
                }
                if coeff.sign() != Sign::Plus {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}
/// Bounded, opt-in sign diagnostic. `inconclusive` includes degenerate and
/// potentially valid cells with nonpositive Bernstein coefficients.
pub fn inspect(mesh: &HexMesh) -> Result<ExactJacobianReport, String> {
    if mesh.nodes_m.is_empty()
        || mesh.cells.is_empty()
        || mesh.cells.len() > MAX_CELLS
        || mesh.nodes_m.len() > 135_000
    {
        return Err("EXACT_JACOBIAN_INPUT_LIMIT".into());
    }
    let mut positive = 0;
    let mut first = Vec::new();
    for (index, cell) in mesh.cells.iter().enumerate() {
        if cell.iter().any(|n| *n >= mesh.nodes_m.len()) {
            return Err("EXACT_JACOBIAN_CONNECTIVITY_INVALID".into());
        }
        let points = std::array::from_fn(|i| mesh.nodes_m[cell[i]]);
        if coefficients_positive(&points)? {
            positive += 1;
        } else if first.len() < 25 {
            first.push(index);
        }
    }
    Ok(ExactJacobianReport {
        cells: mesh.cells.len(),
        strictly_positive_cells: positive,
        inconclusive_cells: mesh.cells.len() - positive,
        first_inconclusive_cells: first,
        qualification: "research_only_unqualified".into(),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn cube_reflection_collapse_and_limits() {
        let cube = [
            [0., 0., 0.],
            [1., 0., 0.],
            [1., 1., 0.],
            [0., 1., 0.],
            [0., 0., 1.],
            [1., 0., 1.],
            [1., 1., 1.],
            [0., 1., 1.],
        ];
        assert!(coefficients_positive(&cube).unwrap());
        let mut reflected = cube;
        for p in &mut reflected {
            p[0] = -p[0];
        }
        assert!(!coefficients_positive(&reflected).unwrap());
        let mut flat = cube;
        for p in &mut flat {
            p[2] = 0.;
        }
        assert!(!coefficients_positive(&flat).unwrap());
        let mut nonfinite = cube;
        nonfinite[0][0] = f64::NAN;
        assert!(coefficients_positive(&nonfinite).is_err());
        let mut extreme = cube;
        extreme[0][0] = f64::from_bits(1);
        assert_eq!(
            coefficients_positive(&extreme).unwrap_err(),
            "EXACT_JACOBIAN_EXPONENT_SPAN_UNSUPPORTED"
        );
        let mesh = HexMesh {
            nodes_m: cube.to_vec(),
            cells: vec![[0, 1, 2, 3, 4, 5, 6, 8]],
        };
        assert!(inspect(&mesh).is_err());
    }
}
