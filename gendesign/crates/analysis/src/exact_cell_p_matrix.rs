//! Research-only sufficient P-matrix screen for individual Hex8 maps.
//! A fixed invertible output transform preserves injectivity. Strictly positive
//! Bernstein coefficients for every principal minor imply the transformed
//! Jacobian is a P-matrix throughout the rectangular reference domain.
use crate::{
    exact_cell_injectivity::{BITS, integer_points, monotonic},
    fem::HexMesh,
};
use num_bigint::{BigInt, Sign};
use serde::{Deserialize, Serialize};

const T: [[i32; 3]; 3] = [[2, 0, 0], [-1, 4, -1], [0, 0, 2]];
const MAX_P_MATRIX_ATTEMPTS: usize = 10_000;
type Matrix = [[BigInt; 3]; 3];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CellPMatrixReport {
    pub cells: usize,
    pub monotonicity_certified_cells: usize,
    pub p_matrix_certified_cells: usize,
    pub affine_certified_cells: usize,
    pub inconclusive_cells: usize,
    pub first_inconclusive_cells: Vec<usize>,
    pub p_matrix_attempt_limit: usize,
    pub qualification: String,
}

fn zeros() -> Matrix {
    std::array::from_fn(|_| std::array::from_fn(|_| BigInt::from(0)))
}
fn determinant(m: &Matrix) -> BigInt {
    &m[0][0] * (&m[1][1] * &m[2][2] - &m[1][2] * &m[2][1])
        - &m[0][1] * (&m[1][0] * &m[2][2] - &m[1][2] * &m[2][0])
        + &m[0][2] * (&m[1][0] * &m[2][1] - &m[1][1] * &m[2][0])
}
fn adjugate(m: &Matrix) -> Matrix {
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let rows: Vec<_> = (0..3).filter(|k| *k != j).collect();
            let cols: Vec<_> = (0..3).filter(|k| *k != i).collect();
            let value = &m[rows[0]][cols[0]] * &m[rows[1]][cols[1]]
                - &m[rows[0]][cols[1]] * &m[rows[1]][cols[0]];
            if (i + j) % 2 == 0 { value } else { -value }
        })
    })
}
/// An exactly affine Hex8 map is injective iff its three edge vectors are
/// linearly independent. All comparisons use the exact parsed binary64 values.
fn affine_injective(points: &[[BigInt; 3]; 8]) -> bool {
    let edges: Matrix =
        std::array::from_fn(|row| [1, 3, 4].map(|index| &points[index][row] - &points[0][row]));
    for (index, bits) in BITS.iter().enumerate() {
        for (row, edge) in edges.iter().enumerate() {
            let mut predicted = points[0][row].clone();
            for axis in 0..3 {
                if bits[axis] == 1 {
                    predicted += &edge[axis];
                }
            }
            if predicted != points[index][row] {
                return false;
            }
        }
    }
    determinant(&edges).sign() != Sign::NoSign
}

#[allow(clippy::needless_range_loop)]
fn p_matrix(points: &[[BigInt; 3]; 8]) -> bool {
    // Four times the Jacobian at the center is the sum of four parallel edges.
    let mut center = zeros();
    for col in 0..3 {
        for bits in BITS {
            if bits[col] != 0 {
                continue;
            }
            let mut other = bits;
            other[col] = 1;
            let Some(lo) = BITS.iter().position(|x| *x == bits) else {
                return false;
            };
            let Some(hi) = BITS.iter().position(|x| *x == other) else {
                return false;
            };
            for row in 0..3 {
                center[row][col] += &points[hi][row] - &points[lo][row];
            }
        }
    }
    let d = determinant(&center);
    if d.sign() == Sign::NoSign {
        return false;
    }
    let mut transform = adjugate(&center);
    if d.sign() == Sign::Minus {
        for row in &mut transform {
            for x in row {
                *x = -x.clone();
            }
        }
    }
    let mut values: [Vec<BigInt>; 7] = std::array::from_fn(|_| Vec::with_capacity(27));
    for x in 0..3_i32 {
        for y in 0..3_i32 {
            for z in 0..3_i32 {
                let position = [x, y, z];
                let mut jac = zeros();
                for n in 0..8 {
                    for col in 0..3 {
                        let mut weight = if BITS[n][col] == 1 { 1 } else { -1 };
                        for axis in 0..3 {
                            if axis != col {
                                weight *= if BITS[n][axis] == 1 {
                                    position[axis]
                                } else {
                                    2 - position[axis]
                                };
                            }
                        }
                        if weight != 0 {
                            for row in 0..3 {
                                jac[row][col] += &points[n][row] * weight;
                            }
                        }
                    }
                }
                let mut matrix = zeros();
                for i in 0..3 {
                    for j in 0..3 {
                        for k in 0..3 {
                            matrix[i][j] += &transform[i][k] * &jac[k][j];
                        }
                    }
                }
                let minors = [
                    matrix[0][0].clone(),
                    matrix[1][1].clone(),
                    matrix[2][2].clone(),
                    &matrix[0][0] * &matrix[1][1] - &matrix[0][1] * &matrix[1][0],
                    &matrix[0][0] * &matrix[2][2] - &matrix[0][2] * &matrix[2][0],
                    &matrix[1][1] * &matrix[2][2] - &matrix[1][2] * &matrix[2][1],
                    determinant(&matrix),
                ];
                for (v, m) in values.iter_mut().zip(minors) {
                    v.push(m);
                }
            }
        }
    }
    // Tensor degree <= 2 in each parameter. T converts 0,1/2,1 samples to
    // twice each univariate Bernstein coefficient; three axes scale by 8.
    for polynomial in values {
        for ti in &T {
            for tj in &T {
                for tk in &T {
                    let mut coefficient = BigInt::from(0);
                    for i in 0..3 {
                        for j in 0..3 {
                            for k in 0..3 {
                                let weight = ti[i] * tj[j] * tk[k];
                                if weight != 0 {
                                    coefficient += &polynomial[i * 9 + j * 3 + k] * weight;
                                }
                            }
                        }
                    }
                    if coefficient.sign() != Sign::Plus {
                        return false;
                    }
                }
            }
        }
    }
    true
}

/// Bounded diagnostic only: no orientation, inter-cell, CAD or physical claim.
pub fn inspect(mesh: &HexMesh) -> Result<CellPMatrixReport, String> {
    if mesh.nodes_m.is_empty()
        || mesh.nodes_m.len() > 135_000
        || mesh.cells.is_empty()
        || mesh.cells.len() > 120_000
    {
        return Err("CELL_INJECTIVITY_INPUT_LIMIT".into());
    }
    let (mut mono, mut affine, mut pcert, mut attempts) = (0, 0, 0, 0);
    let mut first = Vec::new();
    let mut inconclusive = 0;
    for (index, cell) in mesh.cells.iter().enumerate() {
        if cell.iter().any(|n| *n >= mesh.nodes_m.len()) {
            return Err("CELL_INJECTIVITY_CONNECTIVITY_INVALID".into());
        }
        let points = std::array::from_fn(|i| mesh.nodes_m[cell[i]]);
        let points = integer_points(&points)?;
        if monotonic(&points) {
            mono += 1;
            continue;
        }
        if affine_injective(&points) {
            affine += 1;
            continue;
        }
        attempts += 1;
        if attempts > MAX_P_MATRIX_ATTEMPTS {
            return Err("CELL_INJECTIVITY_P_MATRIX_WORK_LIMIT".into());
        }
        if p_matrix(&points) {
            pcert += 1;
        } else {
            inconclusive += 1;
            if first.len() < 25 {
                first.push(index);
            }
        }
    }
    Ok(CellPMatrixReport {
        cells: mesh.cells.len(),
        monotonicity_certified_cells: mono,
        p_matrix_certified_cells: pcert,
        affine_certified_cells: affine,
        inconclusive_cells: inconclusive,
        first_inconclusive_cells: first,
        p_matrix_attempt_limit: MAX_P_MATRIX_ATTEMPTS,
        qualification: "research_only_unqualified".into(),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn affine_certificate_requires_exact_parallel_edges_and_nonzero_determinant() {
        let cube = BITS.map(|b| [f64::from(b[0]), f64::from(b[1]), f64::from(b[2])]);
        let transformed = cube.map(|p| [8. - p[1] + 2. * p[2], 3. + p[0], -4. + p[2]]);
        assert!(affine_injective(&integer_points(&transformed).unwrap()));
        let reflected = cube.map(|p| [-p[0], p[1], p[2]]);
        assert!(affine_injective(&integer_points(&reflected).unwrap()));
        let collapsed = cube.map(|p| [p[0], p[1], 0.]);
        assert!(!affine_injective(&integer_points(&collapsed).unwrap()));
        let mut warped = transformed;
        warped[6][0] += 0.125;
        assert!(!affine_injective(&integer_points(&warped).unwrap()));
    }
    #[test]
    fn affine_cells_do_not_exhaust_fallback_budget() {
        let nodes = BITS.map(|b| [-f64::from(b[1]), f64::from(b[0]), f64::from(b[2])]);
        let mesh = HexMesh {
            nodes_m: nodes.to_vec(),
            cells: vec![[0, 1, 2, 3, 4, 5, 6, 7]; 10_001],
        };
        let report = inspect(&mesh).unwrap();
        assert_eq!(report.affine_certified_cells, 10_001);
        assert_eq!(report.inconclusive_cells, 0);
    }
    #[test]
    fn cube_reflection_and_interior_fold() {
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
            .unwrap()
        };
        assert_eq!(check(cube).monotonicity_certified_cells, 1);
        let mut reflected = cube;
        for p in &mut reflected {
            p[0] = -p[0];
        }
        assert_eq!(check(reflected).affine_certified_cells, 1);
        let mut folded = cube;
        for p in &mut folded {
            p[2] *= 2. - 3. * p[0];
        }
        assert_eq!(check(folded).inconclusive_cells, 1);
        let mut flat = cube;
        for p in &mut flat {
            p[2] = 0.;
        }
        assert_eq!(check(flat).inconclusive_cells, 1);
    }
}
