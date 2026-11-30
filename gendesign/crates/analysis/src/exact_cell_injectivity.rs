//! Research-only sufficient injectivity screen for trilinear Hex8 maps.
//! Strict diagonal dominance of the symmetric, scaled Jacobian at all corners
//! implies strict monotonicity on the reference box. This checks cells only.
use crate::{exact_jacobian::components, fem::HexMesh};
use num_bigint::{BigInt, Sign};
use serde::{Deserialize, Serialize};

pub(crate) const BITS: [[u8; 3]; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [1, 1, 0],
    [0, 1, 0],
    [0, 0, 1],
    [1, 0, 1],
    [1, 1, 1],
    [0, 1, 1],
];
const MAX_CELLS: usize = 120_000;
const MAX_EXPONENT_SPAN: i32 = 256;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CellInjectivityReport {
    pub cells: usize,
    pub monotonicity_certified_cells: usize,
    /// Inconclusive cells are not necessarily folded.
    pub inconclusive_cells: usize,
    pub first_inconclusive_cells: Vec<usize>,
    pub qualification: String,
}

pub(crate) fn integer_points(points: &[[f64; 3]; 8]) -> Result<[[BigInt; 3]; 8], String> {
    let mut parts = [[(0_i64, 0_i32); 3]; 8];
    let (mut low, mut high) = (i32::MAX, i32::MIN);
    for i in 0..8 {
        for j in 0..3 {
            parts[i][j] = components(points[i][j]).map_err(|_| "CELL_INJECTIVITY_NONFINITE")?;
            if parts[i][j].0 != 0 {
                low = low.min(parts[i][j].1);
                high = high.max(parts[i][j].1);
            }
        }
    }
    if low == i32::MAX {
        low = 0;
        high = 0;
    }
    if high - low > MAX_EXPONENT_SPAN {
        return Err("CELL_INJECTIVITY_EXPONENT_SPAN_UNSUPPORTED".into());
    }
    Ok(std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let (mantissa, exponent) = parts[i][j];
            if mantissa == 0 {
                BigInt::from(0)
            } else {
                BigInt::from(mantissa) << ((exponent - low) as usize)
            }
        })
    }))
}
fn absolute(value: BigInt) -> BigInt {
    if value.sign() == Sign::Minus {
        -value
    } else {
        value
    }
}
pub(crate) fn monotonic(points: &[[BigInt; 3]; 8]) -> bool {
    let scales: [BigInt; 3] = std::array::from_fn(|axis| {
        let mut low = &points[0][axis];
        let mut high = low;
        for point in &points[1..] {
            if &point[axis] < low {
                low = &point[axis];
            }
            if &point[axis] > high {
                high = &point[axis];
            }
        }
        high - low
    });
    if scales.iter().any(|x| x.sign() != Sign::Plus) {
        return false;
    }
    let factors = [
        &scales[1] * &scales[2],
        &scales[0] * &scales[2],
        &scales[0] * &scales[1],
    ];
    for bits in BITS {
        let mut jac: [[BigInt; 3]; 3] =
            std::array::from_fn(|_| std::array::from_fn(|_| BigInt::from(0)));
        for direction in 0..3 {
            let mut lower = bits;
            let mut upper = bits;
            lower[direction] = 0;
            upper[direction] = 1;
            let Some(lo) = BITS.iter().position(|v| *v == lower) else {
                return false;
            };
            let Some(hi) = BITS.iter().position(|v| *v == upper) else {
                return false;
            };
            for row in 0..3 {
                jac[row][direction] = (&points[hi][row] - &points[lo][row]) * &factors[direction];
            }
        }
        for (i, row) in jac.iter().enumerate() {
            let diagonal = &row[i] * 2;
            let off = (0..3)
                .filter(|j| *j != i)
                .map(|j| absolute(&row[j] + &jac[j][i]))
                .sum::<BigInt>();
            if diagonal <= off {
                return false;
            }
        }
    }
    true
}

/// Bounded, opt-in sufficient screen. This does not check orientation, cell
/// contacts, CAD correspondence, material applicability or physical behavior.
pub fn inspect(mesh: &HexMesh) -> Result<CellInjectivityReport, String> {
    if mesh.nodes_m.is_empty()
        || mesh.nodes_m.len() > 135_000
        || mesh.cells.is_empty()
        || mesh.cells.len() > MAX_CELLS
    {
        return Err("CELL_INJECTIVITY_INPUT_LIMIT".into());
    }
    let mut certified = 0;
    let mut first = Vec::new();
    for (index, cell) in mesh.cells.iter().enumerate() {
        if cell.iter().any(|n| *n >= mesh.nodes_m.len()) {
            return Err("CELL_INJECTIVITY_CONNECTIVITY_INVALID".into());
        }
        let points = std::array::from_fn(|i| mesh.nodes_m[cell[i]]);
        if monotonic(&integer_points(&points)?) {
            certified += 1;
        } else if first.len() < 25 {
            first.push(index);
        }
    }
    Ok(CellInjectivityReport {
        cells: mesh.cells.len(),
        monotonicity_certified_cells: certified,
        inconclusive_cells: mesh.cells.len() - certified,
        first_inconclusive_cells: first,
        qualification: "research_only_unqualified".into(),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn monotonicity_is_sufficient_and_refuses_invalid_inputs() {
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
        let check = |p: [[f64; 3]; 8]| {
            inspect(&HexMesh {
                nodes_m: p.to_vec(),
                cells: vec![[0, 1, 2, 3, 4, 5, 6, 7]],
            })
        };
        assert_eq!(check(cube).unwrap().monotonicity_certified_cells, 1);
        let mut reflected = cube;
        for p in &mut reflected {
            p[0] = -p[0];
        }
        assert_eq!(check(reflected).unwrap().inconclusive_cells, 1);
        let mut flat = cube;
        for p in &mut flat {
            p[2] = 0.;
        }
        assert_eq!(check(flat).unwrap().inconclusive_cells, 1);
        let mut invalid = cube;
        invalid[0][0] = f64::NAN;
        assert_eq!(check(invalid).unwrap_err(), "CELL_INJECTIVITY_NONFINITE");
        let mut extreme = cube;
        extreme[0][0] = f64::from_bits(1);
        assert_eq!(
            check(extreme).unwrap_err(),
            "CELL_INJECTIVITY_EXPONENT_SPAN_UNSUPPORTED"
        );
    }
}
