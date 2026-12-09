//! Checked small-strain orthotropic constitutive operations for Stage 2.
//! This crate is a numerical component, not yet an available analysis backend.
#![forbid(unsafe_code)]
#[cfg(feature = "exact-jacobian")]
pub mod exact_cell_injectivity;
#[cfg(feature = "exact-jacobian")]
pub mod exact_cell_p_matrix;
#[cfg(feature = "exact-jacobian")]
pub mod exact_jacobian;

pub mod analysis_worker;
#[cfg(feature = "exact-jacobian")]
pub mod boundary_separation;
pub mod calibration_fit;
#[cfg(feature = "exact-jacobian")]
pub mod dyadic_hex;
pub mod equilibrium;
pub mod fem;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::needless_range_loop)]
mod fem_tests;
pub mod field_output;
pub mod geometry;
#[cfg(feature = "exact-jacobian")]
pub mod global_median;
#[cfg(feature = "exact-jacobian")]
pub mod median_hex;
pub mod mesh_policy;
pub mod mesh_topology;
pub mod multicase;
#[cfg(feature = "exact-jacobian")]
pub mod native_preparation;
#[cfg(feature = "exact-jacobian")]
pub mod native_prism;
pub mod near_nodes;
pub mod nonshared_cell_boxes;
pub mod planar_overlap;
pub mod profile;
pub mod rectilinear;
pub mod request_binding;
pub mod shear_fit;
pub mod surface;
#[cfg(feature = "exact-jacobian")]
pub mod surface_intersections;
#[cfg(feature = "exact-jacobian")]
pub mod swept_hex;
pub mod tetra;
pub mod voxel;
mod voxel_index;
pub mod worker_input;
pub mod worker_parent;
pub mod worker_resource;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub type Matrix6 = [[f64; 6]; 6];
pub type Matrix3 = [[f64; 3]; 3];

/// Uses the SolidCraft physical-material-card ordering and reciprocal convention.
/// `poisson_ratios` is [nu12, nu23, nu31], where nu_ij = -epsilon_j/epsilon_i
/// for uniaxial stress in direction i. All moduli are in pascals.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OrthotropicElastic {
    pub young_moduli_pa: [f64; 3],
    pub shear_moduli_pa: [f64; 3],
    pub poisson_ratios: [f64; 3],
    /// Column i is material axis i expressed in the part frame.
    pub material_to_part: Matrix3,
}

fn finite_positive(x: f64) -> bool {
    x.is_finite() && x > 0.0
}

fn check_rotation(r: &Matrix3) -> Result<(), String> {
    if r.iter().flatten().any(|v| !v.is_finite()) {
        return Err("FRAME_NONFINITE".into());
    }
    for i in 0..3 {
        for j in 0..3 {
            let dot: f64 = (0..3).map(|k| r[k][i] * r[k][j]).sum();
            if (dot - if i == j { 1.0 } else { 0.0 }).abs() > 1e-10 {
                return Err("FRAME_NOT_ORTHONORMAL".into());
            }
        }
    }
    let det = r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1])
        - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
        + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0]);
    if (det - 1.0).abs() > 1e-10 {
        return Err("FRAME_NOT_RIGHT_HANDED".into());
    }
    Ok(())
}

/// Cholesky factorization of a symmetric positive definite 6x6 matrix.
/// Scaled compliance avoids underflow and rejects extreme ill-conditioning.
#[allow(clippy::needless_range_loop)]
fn inverse_spd(s: Matrix6) -> Result<Matrix6, String> {
    let scale = (0..6).map(|i| s[i][i]).fold(0.0_f64, f64::max);
    if !finite_positive(scale) {
        return Err("ELASTIC_COMPLIANCE_INVALID".into());
    }
    let mut l = [[0.0; 6]; 6];
    for i in 0..6 {
        for j in 0..=i {
            let mut value = s[i][j] / scale;
            for k in 0..j {
                value -= l[i][k] * l[j][k];
            }
            if i == j {
                if !value.is_finite() || value <= 1e-12 {
                    return Err("ELASTIC_NOT_POSITIVE_DEFINITE_OR_ILL_CONDITIONED".into());
                }
                l[i][j] = value.sqrt();
            } else {
                l[i][j] = value / l[j][j];
            }
        }
    }
    let mut inv = [[0.0; 6]; 6];
    for col in 0..6 {
        let mut y = [0.0; 6];
        for i in 0..6 {
            let mut v = if i == col { 1.0 } else { 0.0 };
            for k in 0..i {
                v -= l[i][k] * y[k];
            }
            y[i] = v / l[i][i];
        }
        let mut x = [0.0; 6];
        for i in (0..6).rev() {
            let mut v = y[i];
            for k in i + 1..6 {
                v -= l[k][i] * x[k];
            }
            x[i] = v / l[i][i];
        }
        for i in 0..6 {
            inv[i][col] = x[i] / scale;
        }
    }
    if inv.iter().flatten().any(|v| !v.is_finite()) {
        return Err("ELASTIC_OVERFLOW".into());
    }
    Ok(inv)
}

impl OrthotropicElastic {
    pub fn local_stiffness(&self) -> Result<Matrix6, String> {
        check_rotation(&self.material_to_part)?;
        if self
            .young_moduli_pa
            .iter()
            .chain(self.shear_moduli_pa.iter())
            .any(|v| !finite_positive(*v))
            || self
                .poisson_ratios
                .iter()
                .any(|v| !v.is_finite() || v.abs() > 1e6)
        {
            return Err("ELASTIC_CONSTANT_INVALID".into());
        }
        let e = self.young_moduli_pa;
        let g = self.shear_moduli_pa;
        let n = self.poisson_ratios;
        let mut s = [[0.0; 6]; 6];
        for i in 0..3 {
            s[i][i] = 1.0 / e[i];
            s[i + 3][i + 3] = 1.0 / g[i];
        }
        s[0][1] = -n[0] / e[0];
        s[1][0] = s[0][1];
        s[1][2] = -n[1] / e[1];
        s[2][1] = s[1][2];
        s[2][0] = -n[2] / e[2];
        s[0][2] = s[2][0];
        inverse_spd(s)
    }
    /// Rotate the complete fourth-order operator, preserving engineering shear.
    pub fn part_stiffness(&self) -> Result<Matrix6, String> {
        let c = self.local_stiffness()?;
        let r = &self.material_to_part;
        let mut out = [[0.0; 6]; 6];
        for col in 0..6 {
            let mut strain = [[0.0; 3]; 3];
            let (a, b) = voigt_pair(col);
            strain[a][b] = if a == b { 1.0 } else { 0.5 };
            strain[b][a] = strain[a][b];
            let mut local = [[0.0; 3]; 3];
            for i in 0..3 {
                for j in 0..3 {
                    for p in 0..3 {
                        for q in 0..3 {
                            local[i][j] += r[p][i] * strain[p][q] * r[q][j];
                        }
                    }
                }
            }
            let ev = [
                local[0][0],
                local[1][1],
                local[2][2],
                2.0 * local[0][1],
                2.0 * local[1][2],
                2.0 * local[2][0],
            ];
            let mut sv = [0.0; 6];
            for i in 0..6 {
                for j in 0..6 {
                    sv[i] += c[i][j] * ev[j];
                }
            }
            let mut stress = [[0.0; 3]; 3];
            for (i, &value) in sv.iter().enumerate() {
                let (p, q) = voigt_pair(i);
                stress[p][q] = value;
                stress[q][p] = value;
            }
            for (row, orow) in out.iter_mut().enumerate() {
                let (p, q) = voigt_pair(row);
                for i in 0..3 {
                    for j in 0..3 {
                        orow[col] += r[p][i] * stress[i][j] * r[q][j];
                    }
                }
            }
        }
        if out.iter().flatten().any(|v| !v.is_finite()) {
            return Err("ELASTIC_OVERFLOW".into());
        }
        Ok(out)
    }
}
fn voigt_pair(i: usize) -> (usize, usize) {
    [(0, 0), (1, 1), (2, 2), (0, 1), (1, 2), (2, 0)][i]
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::needless_range_loop)]
mod tests {
    use super::*;
    fn close(a: f64, b: f64) {
        assert!(
            (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(3000.0),
            "{a} != {b}"
        );
    }
    fn iso() -> OrthotropicElastic {
        let e = 3e9;
        let nu = 0.3;
        OrthotropicElastic {
            young_moduli_pa: [e; 3],
            shear_moduli_pa: [e / (2.0 * (1.0 + nu)); 3],
            poisson_ratios: [nu; 3],
            material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        }
    }
    #[test]
    fn isotropic_limit_and_rotations() {
        let mut m = iso();
        let e = 3e9;
        let nu = 0.3;
        let lambda = e * nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
        let mu = e / (2.0 * (1.0 + nu));
        let c = m.part_stiffness().unwrap();
        for i in 0..3 {
            for j in 0..3 {
                close(c[i][j], lambda + if i == j { 2.0 * mu } else { 0.0 });
            }
            close(c[i + 3][i + 3], mu);
        }
        m.material_to_part = [[0.6, -0.8, 0.0], [0.8, 0.6, 0.0], [0., 0., 1.]];
        let d = m.part_stiffness().unwrap();
        for i in 0..6 {
            for j in 0..6 {
                close(c[i][j], d[i][j]);
            }
        }
    }
    #[test]
    fn principal_axis_permutation() {
        let mut m = OrthotropicElastic {
            young_moduli_pa: [10e9, 5e9, 3e9],
            shear_moduli_pa: [2e9, 1.2e9, 1.5e9],
            poisson_ratios: [0.2, 0.15, 0.1],
            material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        };
        let local = m.part_stiffness().unwrap();
        m.material_to_part = [[0., -1., 0.], [1., 0., 0.], [0., 0., 1.]];
        let c = m.part_stiffness().unwrap();
        close(c[0][0], local[1][1]);
        close(c[1][1], local[0][0]);
        close(c[3][3], local[3][3]);
        close(c[4][4], local[5][5]);
        close(c[5][5], local[4][4]);
    }
    #[test]
    fn off_axis_orthotropic_uniaxial_state_matches_rotated_tensor() {
        let m = OrthotropicElastic {
            young_moduli_pa: [10e9, 5e9, 3e9],
            shear_moduli_pa: [2e9, 1.2e9, 1.5e9],
            poisson_ratios: [0.2, 0.15, 0.1],
            material_to_part: [[0.6, -0.8, 0.0], [0.8, 0.6, 0.0], [0.0, 0.0, 1.0]],
        };
        // A known material-axis uniaxial stress produces these strains from
        // compliance. Rotate strain and stress analytically, independently of
        // the production rotation path.
        let stress = 1e6;
        let e1 = stress / 10e9;
        let e2 = -0.2 * e1;
        let e3 = -0.1 * stress / 3e9;
        let eps = [
            0.36 * e1 + 0.64 * e2,
            0.64 * e1 + 0.36 * e2,
            e3,
            0.96 * (e1 - e2),
            0.0,
            0.0,
        ];
        let expected = [0.36 * stress, 0.64 * stress, 0.0, 0.48 * stress, 0.0, 0.0];
        let c = m.part_stiffness().unwrap();
        for i in 0..6 {
            let actual: f64 = (0..6).map(|j| c[i][j] * eps[j]).sum();
            assert!((actual - expected[i]).abs() < 1e-6);
        }
    }
    #[test]
    fn rejects_invalid_inputs() {
        let mut m = iso();
        m.material_to_part[0][0] = -1.;
        assert!(m.part_stiffness().is_err());
        m = iso();
        m.young_moduli_pa[1] = 0.;
        assert!(m.part_stiffness().is_err());
        m = iso();
        m.poisson_ratios = [2.; 3];
        assert!(m.part_stiffness().is_err());
        m = iso();
        m.shear_moduli_pa[0] = f64::NAN;
        assert!(m.part_stiffness().is_err());
    }
}

/// Printed-material inputs and the generation solver's resolved material model.
pub mod generation_material;
