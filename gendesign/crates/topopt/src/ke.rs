//! Element stiffness KE0 of one cubic Hex8 voxel (2x2x2 Gauss), computed
//! independently of `gendesign_analysis::fem` (whose strain matrix is
//! private). Test T1 checks the two agree.
use gendesign_analysis::Matrix6;

pub type Ke = [[f64; 24]; 24];
pub type BMatrix = [[f64; 24]; 6];

const SIGNS: [[f64; 3]; 8] = [
    [-1., -1., -1.],
    [1., -1., -1.],
    [1., 1., -1.],
    [-1., 1., -1.],
    [-1., -1., 1.],
    [1., -1., 1.],
    [1., 1., 1.],
    [-1., 1., 1.],
];
const GAUSS: f64 = 0.577_350_269_189_625_8;

/// Unit-density element matrices for a cube of side `h_m` metres.
#[derive(Clone, Debug)]
pub struct Ke0 {
    pub h_m: f64,
    /// Stiffness in N/m, DOF order 3*corner + axis.
    pub k: Ke,
    /// Strain-displacement matrix at the centroid, engineering Voigt order.
    pub b_centroid: BMatrix,
    pub c: Matrix6,
}

/// Engineering strain-displacement matrix of a cube at natural point `xi`.
pub fn strain_matrix(h_m: f64, xi: [f64; 3]) -> BMatrix {
    let mut b = [[0.0; 24]; 6];
    let scale = 2.0 / h_m;
    for a in 0..8 {
        let s = SIGNS[a];
        let mut g = [0.0; 3];
        for (k, gk) in g.iter_mut().enumerate() {
            let (l, m) = ((k + 1) % 3, (k + 2) % 3);
            *gk = scale * s[k] * (1.0 + s[l] * xi[l]) * (1.0 + s[m] * xi[m]) / 8.0;
        }
        b[0][3 * a] = g[0];
        b[1][3 * a + 1] = g[1];
        b[2][3 * a + 2] = g[2];
        b[3][3 * a] = g[1];
        b[3][3 * a + 1] = g[0];
        b[4][3 * a + 1] = g[2];
        b[4][3 * a + 2] = g[1];
        b[5][3 * a] = g[2];
        b[5][3 * a + 2] = g[0];
    }
    b
}

#[allow(clippy::needless_range_loop)]
pub fn hex8_cube(h_m: f64, c: &Matrix6) -> Ke0 {
    let det = (h_m / 2.0).powi(3);
    let mut k = [[0.0; 24]; 24];
    for x in [-GAUSS, GAUSS] {
        for y in [-GAUSS, GAUSS] {
            for z in [-GAUSS, GAUSS] {
                let b = strain_matrix(h_m, [x, y, z]);
                let mut cb = [[0.0; 24]; 6];
                for i in 0..6 {
                    for j in 0..24 {
                        cb[i][j] = (0..6).map(|q| c[i][q] * b[q][j]).sum();
                    }
                }
                for i in 0..24 {
                    for j in 0..24 {
                        k[i][j] += det * (0..6).map(|q| b[q][i] * cb[q][j]).sum::<f64>();
                    }
                }
            }
        }
    }
    // Exact symmetry keeps the operator exactly symmetric.
    for i in 0..24 {
        for j in 0..i {
            let v = 0.5 * (k[i][j] + k[j][i]);
            k[i][j] = v;
            k[j][i] = v;
        }
    }
    Ke0 {
        h_m,
        k,
        b_centroid: strain_matrix(h_m, [0.0; 3]),
        c: *c,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::needless_range_loop)]
mod tests {
    use super::*;
    use crate::material::{PLA_NOMINAL_V1, preset};

    #[test]
    fn rigid_modes_and_uniform_strain_energy() {
        let c = preset(PLA_NOMINAL_V1).unwrap().stiffness().unwrap();
        let h = 1.5e-3;
        let ke = hex8_cube(h, &c);
        // Rigid translation and rotation produce no force.
        let corner = |a: usize| [0, 1, 2].map(|d| (SIGNS[a][d] + 1.0) * h / 2.0);
        for mode in 0..6 {
            let mut u = [0.0; 24];
            for a in 0..8 {
                let p = corner(a);
                let v = match mode {
                    0 => [1.0, 0.0, 0.0],
                    1 => [0.0, 1.0, 0.0],
                    2 => [0.0, 0.0, 1.0],
                    3 => [0.0, -p[2], p[1]],
                    4 => [p[2], 0.0, -p[0]],
                    _ => [-p[1], p[0], 0.0],
                };
                u[3 * a..3 * a + 3].copy_from_slice(&v);
            }
            for i in 0..24 {
                let f: f64 = (0..24).map(|j| ke.k[i][j] * u[j]).sum();
                assert!(f.abs() < 1e-6 * ke.k[0][0] * h, "mode {mode} row {i}: {f}");
            }
        }
        // Uniform strain eps_xx = 1e-3: energy = 0.5 C11 eps^2 V.
        let mut u = [0.0; 24];
        for a in 0..8 {
            u[3 * a] = 1e-3 * corner(a)[0];
        }
        let mut e = 0.0;
        for i in 0..24 {
            for j in 0..24 {
                e += 0.5 * u[i] * ke.k[i][j] * u[j];
            }
        }
        let expected = 0.5 * c[0][0] * 1e-6 * h.powi(3);
        assert!((e - expected).abs() < 1e-10 * expected);
    }
}
