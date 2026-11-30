//! Global force and moment screen for the research Hex8 path.
//! This is not physical, material, or CAD qualification.
use crate::fem::{HexMesh, NodalForce, accumulate_forces};

/// Reconstructed global balance, reported for a passed research screen.
#[derive(Clone, Debug, serde::Serialize)]
pub struct GlobalEquilibriumReport {
    pub moment_origin_m: [f64; 3],
    pub characteristic_length_m: f64,
    pub force_scale_n: f64,
    pub moment_scale_nm: f64,
    pub net_force_n: [f64; 3],
    pub net_moment_nm: [f64; 3],
    pub relative_force_imbalance: f64,
    pub relative_moment_imbalance: f64,
    pub limit: f64,
    pub qualification: &'static str,
}
#[derive(Default)]
struct Sum {
    sum: f64,
    correction: f64,
}
impl Sum {
    fn add(&mut self, v: f64) {
        let next = self.sum + v;
        self.correction += if self.sum.abs() >= v.abs() {
            (self.sum - next) + v
        } else {
            (v - next) + self.sum
        };
        self.sum = next;
    }
    fn value(&self) -> f64 {
        self.sum + self.correction
    }
}
fn norm(v: [f64; 3]) -> f64 {
    v[0].hypot(v[1]).hypot(v[2])
}

/// Require balance relative to total applied and reaction forces and mesh extent.
/// Reactions must already have been checked against the frozen constraints.
pub fn check(
    mesh: &HexMesh,
    loads: &[NodalForce],
    reactions: &[[f64; 3]],
) -> Result<GlobalEquilibriumReport, String> {
    if mesh.nodes_m.is_empty()
        || reactions.len() != mesh.nodes_m.len()
        || mesh.nodes_m.iter().flatten().any(|v| !v.is_finite())
        || reactions.iter().flatten().any(|v| !v.is_finite())
        || loads
            .iter()
            .any(|f| f.node >= mesh.nodes_m.len() || f.force_n.iter().any(|v| !v.is_finite()))
    {
        return Err("GLOBAL_EQUILIBRIUM_INPUT_INVALID".into());
    }
    let mut lo = mesh.nodes_m[0];
    let mut hi = lo;
    for p in &mesh.nodes_m {
        for axis in 0..3 {
            lo[axis] = lo[axis].min(p[axis]);
            hi[axis] = hi[axis].max(p[axis]);
        }
    }
    let extent = std::array::from_fn(|i| hi[i] - lo[i]);
    let center = std::array::from_fn::<_, 3, _>(|i| lo[i] + extent[i] * 0.5);
    let length = norm(extent);
    if !length.is_finite() || length <= 0.0 || center.iter().any(|v| !v.is_finite()) {
        return Err("GLOBAL_EQUILIBRIUM_SCALE_INVALID".into());
    }
    let f = accumulate_forces(mesh.nodes_m.len(), loads)?;
    let mut net_force: [Sum; 3] = std::array::from_fn(|_| Sum::default());
    let mut net_moment: [Sum; 3] = std::array::from_fn(|_| Sum::default());
    let mut force_scale = Sum::default();
    for (i, p) in mesh.nodes_m.iter().enumerate() {
        let applied = [f[3 * i], f[3 * i + 1], f[3 * i + 2]];
        let reaction = reactions[i];
        force_scale.add(norm(applied));
        force_scale.add(norm(reaction));
        let q = std::array::from_fn::<_, 3, _>(|axis| p[axis] - center[axis]);
        // Accumulate applied and reaction contributions separately to avoid
        // losing a small load by adding it to a large reaction at the same node.
        for v in [applied, reaction] {
            for axis in 0..3 {
                net_force[axis].add(v[axis]);
            }
            for (axis, a, b) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)] {
                net_moment[axis].add(q[a] * v[b]);
                net_moment[axis].add(-q[b] * v[a]);
            }
        }
    }
    let scale = force_scale.value();
    let moment_scale = scale * length;
    let force = norm(net_force.each_ref().map(Sum::value));
    let moment = norm(net_moment.each_ref().map(Sum::value));
    if [scale, moment_scale, force, moment]
        .iter()
        .any(|v| !v.is_finite())
        || scale < 0.0
        || (scale > 0.0 && moment_scale == 0.0)
    {
        return Err("GLOBAL_EQUILIBRIUM_SCALE_INVALID".into());
    }
    if (scale == 0.0 && force != 0.0) || (scale > 0.0 && force / scale > 1e-6) {
        return Err("GLOBAL_FORCE_IMBALANCE".into());
    }
    if (moment_scale == 0.0 && moment != 0.0)
        || (moment_scale > 0.0 && moment / moment_scale > 1e-6)
    {
        return Err("GLOBAL_MOMENT_IMBALANCE".into());
    }
    Ok(GlobalEquilibriumReport {
        moment_origin_m: center,
        characteristic_length_m: length,
        force_scale_n: scale,
        moment_scale_nm: moment_scale,
        net_force_n: net_force.each_ref().map(Sum::value),
        net_moment_nm: net_moment.each_ref().map(Sum::value),
        relative_force_imbalance: if scale > 0.0 { force / scale } else { 0.0 },
        relative_moment_imbalance: if moment_scale > 0.0 {
            moment / moment_scale
        } else {
            0.0
        },
        limit: 1e-6,
        qualification: "research_only_unqualified",
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn force_torque_translation_displacement_and_zero() {
        let mut mesh = HexMesh {
            nodes_m: vec![[0., 0., 0.], [0., 1., 0.]],
            cells: vec![],
        };
        let load = vec![NodalForce {
            node: 0,
            force_n: [1., 0., 0.],
        }];
        let balanced = vec![[-1., 0., 0.], [0.; 3]];
        assert!(check(&mesh, &load, &balanced).is_ok());
        assert_eq!(
            check(&mesh, &load, &[[0.; 3], [0.; 3]]).unwrap_err(),
            "GLOBAL_FORCE_IMBALANCE"
        );
        assert_eq!(
            check(&mesh, &load, &[[0.; 3], [-1., 0., 0.]]).unwrap_err(),
            "GLOBAL_MOMENT_IMBALANCE"
        );
        for p in &mut mesh.nodes_m {
            p[0] += 1000.;
            p[1] -= 500.;
            p[2] += 20.;
        }
        assert!(check(&mesh, &load, &balanced).is_ok());
        assert_eq!(
            check(&mesh, &load, &[[0.; 3], [-1., 0., 0.]]).unwrap_err(),
            "GLOBAL_MOMENT_IMBALANCE"
        );
        assert!(check(&mesh, &[], &[[0.; 3], [0.; 3]]).is_ok());
        // No applied force: self-equilibrating reactions from prescribed displacements.
        assert!(check(&mesh, &[], &[[1., 0., 0.], [-1., 0., 0.]]).is_err());
        assert!(check(&mesh, &[], &[[0., 1., 0.], [0., -1., 0.]]).is_ok());
        assert!(
            check(
                &mesh,
                &[NodalForce {
                    node: 9,
                    force_n: [1., 0., 0.]
                }],
                &balanced
            )
            .is_err()
        );
    }
    #[test]
    fn refuses_small_distributed_imbalance() {
        let mut mesh = HexMesh {
            nodes_m: vec![[0., 0., 0.]; 100_002],
            cells: vec![],
        };
        mesh.nodes_m[1] = [1., 0., 0.];
        let mut loads = vec![NodalForce {
            node: 0,
            force_n: [1., 0., 0.],
        }];
        loads.extend((2..100_002).map(|node| NodalForce {
            node,
            force_n: [3e-11, 0., 0.],
        }));
        assert!((100_000_f64).sqrt() * 3e-11 < 1e-8);
        let mut reactions = vec![[0.; 3]; 100_002];
        reactions[1] = [-1., 0., 0.];
        assert_eq!(
            check(&mesh, &loads, &reactions).unwrap_err(),
            "GLOBAL_FORCE_IMBALANCE"
        );
    }
}
