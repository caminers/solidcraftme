//! Support reactions `K u` on fixed DOFs and the equilibrium check (M3).
//!
//! With `K u = f + r` and `u = 0` on fixed DOFs, the reaction on the part at a
//! fixed DOF is `r_i = (K u)_i - f_i`, where `f_i` is the load deposited there
//! and absorbed ([`CaseRhs::absorbed`]). `K` is the full operator with the
//! element scales of the analysed design, so frozen void cells at Emin pin
//! their inactive nodes too: those reactions are counted and reported
//! separately (`inactive_force_n`). Every fixed DOF belongs to the first
//! support patch, in spec order, that fixes it.
use crate::boundary::SupportSet;
use crate::grid::StructuredGrid;
use crate::ke::Ke;
use crate::operator::HexOperator;
use crate::problem::{CaseRhs, Transform};
use serde::Serialize;

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn add(a: &mut [f64; 3], b: [f64; 3]) {
    for d in 0..3 {
        a[d] += b[d];
    }
}

/// `r_i = (K u)_i - absorbed_i` on fixed DOFs, 0 on free ones. `scale` holds
/// the element stiffness scales E_e / E0 the displacement `u` was solved with.
pub fn reaction_forces(
    grid: &StructuredGrid,
    ke: &Ke,
    scale: &[f64],
    fixed: &[bool],
    u: &[f64],
    absorbed: &[(usize, f64)],
) -> Result<Vec<f64>, String> {
    if scale.len() != grid.cells() || fixed.len() != grid.dofs() || u.len() != grid.dofs() {
        return Err("REACTIONS_SIZE_MISMATCH".into());
    }
    let mut op = HexOperator::new(grid, *ke, vec![false; grid.dofs()])?;
    op.scale = scale.to_vec();
    let mut ku = vec![0.0; grid.dofs()];
    op.apply(u, &mut ku);
    for (r, f) in ku.iter_mut().zip(fixed) {
        if !f {
            *r = 0.0;
        }
    }
    for &(d, f) in absorbed {
        ku[d] -= f;
    }
    Ok(ku)
}

/// Bolt bearing on a cylindrical support patch (hole wall).
#[derive(Clone, Debug, Serialize)]
pub struct Bearing {
    pub diameter_mm: f64,
    /// Wall length along the axis (t).
    pub length_mm: f64,
    /// Reaction component along the hole axis (N).
    pub axial_force_n: f64,
    /// Reaction magnitude across the axis (N): what the bolt bears on.
    pub inplane_force_n: f64,
    /// `inplane_force / (d t)` (Pa).
    pub stress_pa: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct PatchReaction {
    pub region: String,
    /// Fixed printer axes.
    pub dofs: String,
    pub nodes: usize,
    /// Printer frame, N.
    pub force_n: [f64; 3],
    /// About `ReactionReport::about_mm`, printer frame, N*m.
    pub moment_nm: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bearing: Option<Bearing>,
}

/// Reactions and equilibrium of one case on one support set. Vectors are in
/// the printer frame; moments are about `about_mm` (the part-frame origin).
#[derive(Clone, Debug, Serialize)]
pub struct ReactionReport {
    pub case: String,
    /// Support set: "case" or the variant name.
    pub supports: String,
    pub about_mm: [f64; 3],
    pub about_part_mm: [f64; 3],
    /// Every load deposited for the case, including what fixed DOFs absorbed.
    pub applied_force_n: [f64; 3],
    pub applied_moment_nm: [f64; 3],
    /// The part of the applied load that landed on fixed DOFs.
    pub absorbed_force_n: [f64; 3],
    /// Sum over every fixed DOF (supports and inactive nodes).
    pub reaction_force_n: [f64; 3],
    pub reaction_moment_nm: [f64; 3],
    pub support_force_n: [f64; 3],
    /// On nodes fixed only because no Design or Preserve cell touches them.
    pub inactive_force_n: [f64; 3],
    /// Sum of |nodal reaction| on those inactive nodes over the sum of
    /// |nodal applied load|: the share of the load the pinned void carries
    /// (a couple counts even when `inactive_force_n` cancels to zero).
    pub inactive_share: f64,
    /// |applied + reaction|.
    pub force_imbalance_n: f64,
    pub moment_imbalance_nm: f64,
    /// Over the sum of nodal load magnitudes.
    pub relative_force_imbalance: f64,
    /// Over the sum of |lever arm| x |nodal load|.
    pub relative_moment_imbalance: f64,
    pub patches: Vec<PatchReaction>,
}

/// Report the reactions `reaction` (from [`reaction_forces`]) of `case` on
/// `supports`, with the equilibrium of applied loads and reactions.
pub fn report(
    grid: &StructuredGrid,
    transform: &Transform,
    supports: &SupportSet,
    fixed: &[bool],
    case: &CaseRhs,
    reaction: &[f64],
) -> ReactionReport {
    let about = transform.point([0.0; 3]);
    let lever = |n: usize| {
        let x = grid.node_mm(n);
        [0, 1, 2].map(|d| (x[d] - about[d]) * 1e-3)
    };
    // Applied loads, node by node (rhs plus what fixed DOFs absorbed).
    let mut applied = case.rhs.clone();
    let mut absorbed_f = [0.0; 3];
    for &(d, f) in &case.absorbed {
        applied[d] += f;
        absorbed_f[d % 3] += f;
    }
    let (mut af, mut am, mut f_scale, mut m_scale) = ([0.0; 3], [0.0; 3], 0.0, 0.0);
    for (n, f) in applied.chunks(3).enumerate() {
        let f = [f[0], f[1], f[2]];
        if f == [0.0; 3] {
            continue;
        }
        let r = lever(n);
        add(&mut af, f);
        add(&mut am, cross(r, f));
        f_scale += norm(f);
        m_scale += norm(r) * norm(f);
    }
    // Owner of each fixed DOF: the first patch that fixes it.
    let mut owner = vec![usize::MAX; grid.dofs()];
    for (k, p) in supports.patches.iter().enumerate() {
        for &a in &p.axes {
            for &n in &p.nodes {
                let d = 3 * n + a;
                if owner[d] == usize::MAX {
                    owner[d] = k;
                }
            }
        }
    }
    let np = supports.patches.len();
    let mut pf = vec![[0.0; 3]; np];
    let mut pm = vec![[0.0; 3]; np];
    let (mut sf, mut inf, mut rf, mut rm) = ([0.0; 3], [0.0; 3], [0.0; 3], [0.0; 3]);
    for (d, is_fixed) in fixed.iter().enumerate() {
        if !is_fixed || reaction[d] == 0.0 {
            continue;
        }
        let mut f = [0.0; 3];
        f[d % 3] = reaction[d];
        let m = cross(lever(d / 3), f);
        add(&mut rf, f);
        add(&mut rm, m);
        match owner[d] {
            usize::MAX => add(&mut inf, f),
            k => {
                add(&mut sf, f);
                add(&mut pf[k], f);
                add(&mut pm[k], m);
            }
        }
    }
    let mut inactive_abs = 0.0;
    for n in 0..grid.nodes() {
        let f = [0, 1, 2].map(|a| {
            let d = 3 * n + a;
            if fixed[d] && owner[d] == usize::MAX {
                reaction[d]
            } else {
                0.0
            }
        });
        inactive_abs += norm(f);
    }
    let patches = supports
        .patches
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let f = pf[k];
            let bearing = p.cylinder.map(|c| {
                let axial = f[0] * c.axis[0] + f[1] * c.axis[1] + f[2] * c.axis[2];
                let inplane = norm([0, 1, 2].map(|d| f[d] - axial * c.axis[d]));
                let d_m = 2.0 * c.radius_mm * 1e-3;
                let t_m = c.length_mm * 1e-3;
                Bearing {
                    diameter_mm: 2.0 * c.radius_mm,
                    length_mm: c.length_mm,
                    axial_force_n: axial,
                    inplane_force_n: inplane,
                    stress_pa: if d_m * t_m > 0.0 {
                        inplane / (d_m * t_m)
                    } else {
                        f64::INFINITY
                    },
                }
            });
            PatchReaction {
                region: p.region.clone(),
                dofs: p.axes.iter().map(|&a| ['x', 'y', 'z'][a]).collect(),
                nodes: p.nodes.len(),
                force_n: f,
                moment_nm: pm[k],
                bearing,
            }
        })
        .collect();
    let fi = norm([0, 1, 2].map(|d| af[d] + rf[d]));
    let mi = norm([0, 1, 2].map(|d| am[d] + rm[d]));
    ReactionReport {
        case: case.name.clone(),
        supports: supports.name.clone(),
        about_mm: about,
        about_part_mm: [0.0; 3],
        applied_force_n: af,
        applied_moment_nm: am,
        absorbed_force_n: absorbed_f,
        reaction_force_n: rf,
        reaction_moment_nm: rm,
        support_force_n: sf,
        inactive_force_n: inf,
        inactive_share: if f_scale > 0.0 {
            inactive_abs / f_scale
        } else {
            0.0
        },
        force_imbalance_n: fi,
        moment_imbalance_nm: mi,
        relative_force_imbalance: if f_scale > 0.0 { fi / f_scale } else { 0.0 },
        relative_moment_imbalance: if m_scale > 0.0 { mi / m_scale } else { 0.0 },
        patches,
    }
}

/// Reactions of every case of a solved design on one support set: element
/// scales `scale`, displacements `u` per case (same order as `cases`).
#[allow(clippy::too_many_arguments)]
pub fn case_reports(
    grid: &StructuredGrid,
    transform: &Transform,
    ke: &Ke,
    scale: &[f64],
    supports: &SupportSet,
    fixed: &[bool],
    cases: &[CaseRhs],
    u: &[Vec<f64>],
) -> Result<Vec<ReactionReport>, String> {
    cases
        .iter()
        .zip(u)
        .map(|(c, u)| {
            let r = reaction_forces(grid, ke, scale, fixed, u, &c.absorbed)?;
            Ok(report(grid, transform, supports, fixed, c, &r))
        })
        .collect()
}
