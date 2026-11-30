//! Boundary conditions from box/plane selectors (M1).
//!
//! Loads: a plane patch (a selector box with exactly one zero-thickness axis)
//! is sampled at h/4 spacing; sample points inside an obstacle (holes) or off
//! every preserve box are dropped. Each point's share of the load is deposited
//! trilinearly onto the active corners of its containing cell, renormalized
//! over active corners, so the total force is conserved exactly. Trilinear
//! weights reproduce linear fields, so the moment is also exact unless
//! renormalization occurred; the moment error is reported either way.
//!
//! Supports: nodes of Preserve cells inside the selector box grown by the
//! capture tolerance (default h/2, i.e. the nearest node layer of a face).
//! A plane patch grows by the tolerance along its normal only, so the fixed
//! node set never extends past the face edges in-plane.
use crate::classify::Aabb;
use crate::grid::{CORNERS, CellClass, StructuredGrid};
use gendesign_meshops::TriMesh;
use gendesign_meshops::spatial::TriBvh;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::BTreeMap;

pub struct NodeMasks {
    /// Node touches a Design or Preserve cell.
    pub active: Vec<bool>,
    /// Node touches a Preserve cell.
    pub preserve: Vec<bool>,
}

pub fn node_masks(grid: &StructuredGrid, classes: &[CellClass]) -> NodeMasks {
    let mut active = vec![false; grid.nodes()];
    let mut preserve = vec![false; grid.nodes()];
    for (e, c) in classes.iter().enumerate() {
        if c.is_void() {
            continue;
        }
        for n in grid.cell_nodes(e) {
            active[n] = true;
            if *c == CellClass::Preserve {
                preserve[n] = true;
            }
        }
    }
    NodeMasks { active, preserve }
}

fn is_zero(v: &usize) -> bool {
    *v == 0
}

#[derive(Clone, Debug, Serialize)]
pub struct LoadReport {
    pub case: String,
    pub region: String,
    pub kind: &'static str,
    pub area_mm2: f64,
    pub centroid_mm: [f64; 3],
    pub sample_points: usize,
    pub dropped_in_obstacle: usize,
    pub dropped_off_preserve: usize,
    pub nodes: usize,
    pub renormalized_points: usize,
    /// Samples whose own cell had no active corner, moved to the nearest active
    /// cell within 2h (exact mode only).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub relocated_points: usize,
    /// Printer frame.
    pub intended_force_n: [f64; 3],
    pub deposited_force_n: [f64; 3],
    /// About the patch centroid, printer frame.
    pub intended_moment_nm: [f64; 3],
    pub deposited_moment_nm: [f64; 3],
    pub force_error_n: f64,
    pub moment_error_nm: f64,
    /// Point the force acts through (printer frame); its moment about the
    /// centroid is in `intended_moment_nm`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_mm: Option<[f64; 3]>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SupportReport {
    pub case: String,
    pub region: String,
    /// Printer-frame axes.
    pub dofs: String,
    pub nodes: usize,
}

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

/// The single zero-thickness axis of a plane patch.
pub fn plane_axis(patch: &Aabb) -> Result<usize, String> {
    let thin: Vec<usize> = (0..3)
        .filter(|&a| (patch.max[a] - patch.min[a]).abs() <= 1e-9)
        .collect();
    if thin.len() != 1 || (0..3).any(|a| patch.max[a] < patch.min[a]) {
        return Err("LOAD_REGION_NOT_A_PLANE_PATCH: exactly one axis needs min == max".into());
    }
    Ok(thin[0])
}

pub struct Deposit {
    pub nodal: Vec<(usize, [f64; 3])>,
    pub report: LoadReport,
}

/// Deposit one load. `force_n` and `moment_nm` are printer-frame vectors;
/// exactly one is given. A moment must be parallel to the patch normal.
#[allow(clippy::too_many_arguments)]
pub fn deposit_load(
    grid: &StructuredGrid,
    masks: &NodeMasks,
    patch: &Aabb,
    obstacles: &[Aabb],
    preserve: &[Aabb],
    force_n: Option<[f64; 3]>,
    moment_nm: Option<[f64; 3]>,
    case: &str,
    region: &str,
) -> Result<Deposit, String> {
    let axis = plane_axis(patch).map_err(|e| format!("{e} [{case}/{region}]"))?;
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    let step = grid.h_mm / 4.0;
    let (lu, lv) = (patch.max[u] - patch.min[u], patch.max[v] - patch.min[v]);
    let (nu, nv) = (
        ((lu / step).ceil() as usize).max(1),
        ((lv / step).ceil() as usize).max(1),
    );
    let (du, dv) = (lu / nu as f64, lv / nv as f64);
    let tol = 1e-6 * grid.h_mm;
    let mut points = Vec::new();
    let (mut in_obstacle, mut off_preserve) = (0, 0);
    for a in 0..nu {
        for b in 0..nv {
            let mut p = [0.0; 3];
            p[axis] = patch.min[axis];
            p[u] = patch.min[u] + (a as f64 + 0.5) * du;
            p[v] = patch.min[v] + (b as f64 + 0.5) * dv;
            if obstacles.iter().any(|o| o.contains_open(p)) {
                in_obstacle += 1;
            } else if !preserve.iter().any(|q| q.contains_closed(p, tol)) {
                off_preserve += 1;
            } else {
                points.push(p);
            }
        }
    }
    if points.is_empty() {
        return Err(format!(
            "LOAD_REGION_EMPTY [{case}/{region}]: no sample point on a preserve body \
             outside every obstacle ({in_obstacle} inside an obstacle, {off_preserve} off \
             every preserve box)"
        ));
    }
    let da = du * dv;
    let area = da * points.len() as f64;
    let mut centroid = [0.0; 3];
    for p in &points {
        for d in 0..3 {
            centroid[d] += p[d] / points.len() as f64;
        }
    }
    // Per-point force (mm lever arms converted to m for moments).
    let forces: Vec<[f64; 3]> = match (force_n, moment_nm) {
        (Some(f), None) => points
            .iter()
            .map(|_| f.map(|x| x / points.len() as f64))
            .collect(),
        (None, Some(m)) => {
            let mut normal = [0.0; 3];
            normal[axis] = 1.0;
            if norm(cross(m, normal)) > 1e-9 * norm(m).max(1e-300) {
                return Err(format!(
                    "LOAD_MOMENT_NOT_NORMAL [{case}/{region}]: M1 supports twist about the patch normal only"
                ));
            }
            let r: Vec<[f64; 3]> = points
                .iter()
                .map(|p| [0, 1, 2].map(|d| (p[d] - centroid[d]) * 1e-3))
                .collect();
            let polar: f64 = r
                .iter()
                .map(|r| r[0] * r[0] + r[1] * r[1] + r[2] * r[2])
                .sum();
            if polar <= 0.0 {
                return Err(format!("LOAD_MOMENT_PATCH_DEGENERATE [{case}/{region}]"));
            }
            r.iter().map(|r| cross(m, *r).map(|x| x / polar)).collect()
        }
        _ => {
            return Err(format!(
                "LOAD_KIND [{case}/{region}]: give exactly one of force_n or moment_nm"
            ));
        }
    };
    let spread = spread_points(grid, masks, &points, &forces, false, case, region)?;
    let mut intended_f = [0.0; 3];
    let mut intended_m = [0.0; 3];
    for (p, f) in points.iter().zip(&forces) {
        let r = [0, 1, 2].map(|d| (p[d] - centroid[d]) * 1e-3);
        let m = cross(r, *f);
        for d in 0..3 {
            intended_f[d] += f[d];
            intended_m[d] += m[d];
        }
    }
    let report = finish_report(
        grid,
        &spread,
        ReportHead {
            case,
            region,
            kind: if force_n.is_some() { "force" } else { "moment" },
            area_mm2: area,
            centroid_mm: centroid,
            sample_points: points.len(),
            dropped_in_obstacle: in_obstacle,
            dropped_off_preserve: off_preserve,
        },
        intended_f,
        intended_m,
    );
    Ok(Deposit {
        nodal: spread.nodal.into_iter().collect(),
        report,
    })
}

/// Result of [`spread_points`].
struct Spread {
    nodal: BTreeMap<usize, [f64; 3]>,
    renormalized: usize,
    relocated: usize,
}

/// The nearest cell with all corners active whose box is within 2h of `p`;
/// ties go to the lowest index. Returns its index triple.
fn nearest_active_cell(
    grid: &StructuredGrid,
    masks: &NodeMasks,
    p: &[f64; 3],
    cell: [usize; 3],
) -> Option<[usize; 3]> {
    let dims = grid.dims();
    let offs = grid.corner_offsets();
    let range = |a: usize| {
        let lo = cell[a].saturating_sub(3);
        let hi = (cell[a] + 3).min(dims[a] - 1);
        lo..=hi
    };
    let mut best: Option<(f64, [usize; 3])> = None;
    for k in range(2) {
        for j in range(1) {
            for i in range(0) {
                let base = grid.node(i, j, k);
                if !offs.iter().all(|o| masks.active[base + o]) {
                    continue;
                }
                let c = [i, j, k];
                let mut d2 = 0.0;
                for a in 0..3 {
                    let lo = grid.origin_mm[a] + c[a] as f64 * grid.h_mm;
                    let gap = (lo - p[a]).max(p[a] - lo - grid.h_mm).max(0.0);
                    d2 += gap * gap;
                }
                if d2.sqrt() <= 2.0 * grid.h_mm && best.is_none_or(|(b, _)| d2 < b) {
                    best = Some((d2, c));
                }
            }
        }
    }
    best.map(|(_, c)| c)
}

/// Deposit point forces trilinearly onto the active corners of each point's
/// cell, renormalized over them. With `relocate`, a point whose cell has no
/// usable corner goes to the nearest active cell within 2h instead of failing.
fn spread_points(
    grid: &StructuredGrid,
    masks: &NodeMasks,
    points: &[[f64; 3]],
    forces: &[[f64; 3]],
    relocate: bool,
    case: &str,
    region: &str,
) -> Result<Spread, String> {
    let mut nodal: BTreeMap<usize, [f64; 3]> = BTreeMap::new();
    let mut renormalized = 0;
    let mut relocated = 0;
    let dims = grid.dims();
    let offs = grid.corner_offsets();
    let weights_in = |cell: [usize; 3], p: &[f64; 3], renorm: &mut usize| {
        let base = grid.node(cell[0], cell[1], cell[2]);
        let mut frac = [0.0; 3];
        for d in 0..3 {
            let t = (p[d] - grid.origin_mm[d]) / grid.h_mm;
            frac[d] = (t - cell[d] as f64).clamp(0.0, 1.0);
        }
        let mut weights = [0.0; 8];
        let mut total = 0.0;
        for (c, w) in weights.iter_mut().enumerate() {
            let o = CORNERS[c];
            let mut x = 1.0;
            for d in 0..3 {
                x *= if o[d] == 1 { frac[d] } else { 1.0 - frac[d] };
            }
            if masks.active[base + offs[c]] {
                *w = x;
                total += x;
            } else if x > 0.0 {
                *renorm += 1;
            }
        }
        (base, weights, total)
    };
    for (p, f) in points.iter().zip(forces) {
        let mut cell = [0usize; 3];
        for d in 0..3 {
            let t = (p[d] - grid.origin_mm[d]) / grid.h_mm;
            cell[d] = (t.floor().max(0.0) as usize).min(dims[d] - 1);
        }
        let (mut base, mut weights, mut total) = weights_in(cell, p, &mut renormalized);
        if total <= 1e-12
            && relocate
            && let Some(c) = nearest_active_cell(grid, masks, p, cell)
        {
            (base, weights, total) = weights_in(c, p, &mut renormalized);
            relocated += 1;
        }
        if total <= 1e-12 {
            return Err(format!(
                "LOAD_POINT_WITHOUT_ACTIVE_NODE [{case}/{region}] at {p:?}"
            ));
        }
        for (c, w) in weights.iter().enumerate() {
            if *w > 0.0 {
                let entry = nodal.entry(base + offs[c]).or_insert([0.0; 3]);
                for d in 0..3 {
                    entry[d] += f[d] * w / total;
                }
            }
        }
    }
    Ok(Spread {
        nodal,
        renormalized,
        relocated,
    })
}

struct ReportHead<'a> {
    case: &'a str,
    region: &'a str,
    kind: &'static str,
    area_mm2: f64,
    centroid_mm: [f64; 3],
    sample_points: usize,
    dropped_in_obstacle: usize,
    dropped_off_preserve: usize,
}

fn finish_report(
    grid: &StructuredGrid,
    spread: &Spread,
    head: ReportHead,
    intended_f: [f64; 3],
    intended_m: [f64; 3],
) -> LoadReport {
    let mut dep_f = [0.0; 3];
    let mut dep_m = [0.0; 3];
    for (n, f) in &spread.nodal {
        let x = grid.node_mm(*n);
        let r = [0, 1, 2].map(|d| (x[d] - head.centroid_mm[d]) * 1e-3);
        let m = cross(r, *f);
        for d in 0..3 {
            dep_f[d] += f[d];
            dep_m[d] += m[d];
        }
    }
    let diff = |a: [f64; 3], b: [f64; 3]| norm([a[0] - b[0], a[1] - b[1], a[2] - b[2]]);
    LoadReport {
        case: head.case.into(),
        region: head.region.into(),
        kind: head.kind,
        area_mm2: head.area_mm2,
        centroid_mm: head.centroid_mm,
        sample_points: head.sample_points,
        dropped_in_obstacle: head.dropped_in_obstacle,
        dropped_off_preserve: head.dropped_off_preserve,
        nodes: spread.nodal.len(),
        renormalized_points: spread.renormalized,
        relocated_points: spread.relocated,
        intended_force_n: intended_f,
        deposited_force_n: dep_f,
        intended_moment_nm: intended_m,
        deposited_moment_nm: dep_m,
        force_error_n: diff(intended_f, dep_f),
        moment_error_nm: diff(intended_m, dep_m),
        at_mm: None,
    }
}

/// Area-weighted sample points of a surface: each triangle is bisected on its
/// longest edge until every edge is at most `step`, and each piece contributes
/// its centroid with its area. Deterministic; slivers cost samples only along
/// their length. Returns (points, weights in mm2).
pub fn sample_patch(mesh: &TriMesh, step: f64) -> (Vec<[f64; 3]>, Vec<f64>) {
    let mut points = Vec::new();
    let mut weights = Vec::new();
    let mut stack = Vec::new();
    for t in &mesh.triangles {
        stack.push(t.map(|v| mesh.positions[v as usize]));
        while let Some([a, b, c]) = stack.pop() {
            let edge = |p: [f64; 3], q: [f64; 3]| norm([p[0] - q[0], p[1] - q[1], p[2] - q[2]]);
            let (ab, bc, ca) = (edge(a, b), edge(b, c), edge(c, a));
            let mid = |p: [f64; 3], q: [f64; 3]| [0, 1, 2].map(|i| 0.5 * (p[i] + q[i]));
            if ab.max(bc).max(ca) > step {
                if ab >= bc && ab >= ca {
                    let m = mid(a, b);
                    stack.push([m, b, c]);
                    stack.push([a, m, c]);
                } else if bc >= ca {
                    let m = mid(b, c);
                    stack.push([a, m, c]);
                    stack.push([a, b, m]);
                } else {
                    let m = mid(c, a);
                    stack.push([m, b, c]);
                    stack.push([a, b, m]);
                }
            } else {
                let u = [0, 1, 2].map(|i| b[i] - a[i]);
                let v = [0, 1, 2].map(|i| c[i] - a[i]);
                let area = 0.5 * norm(cross(u, v));
                if area > 0.0 {
                    points.push([0, 1, 2].map(|i| (a[i] + b[i] + c[i]) / 3.0));
                    weights.push(area);
                }
            }
        }
    }
    (points, weights)
}

/// One load on a surface patch, in the printer frame. `axis` is the patch's
/// plane normal or cylinder axis (recorded; no longer a restriction).
pub struct PatchLoad<'a> {
    pub mesh: &'a TriMesh,
    pub axis: [f64; 3],
    pub force_n: Option<[f64; 3]>,
    pub moment_nm: Option<[f64; 3]>,
    /// Point the force acts through, printer frame, mm.
    pub at_mm: Option<[f64; 3]>,
    pub case: &'a str,
    pub region: &'a str,
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Eigenvalues (ascending) and unit eigenvectors (`vectors[k]` belongs to
/// `values[k]`) of a symmetric 3x3 matrix, by cyclic Jacobi rotations.
/// Deterministic: a fixed sweep order and count.
pub fn sym3_eigen(a: [[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut m = a;
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..50 {
        let off = m[0][1].abs() + m[0][2].abs() + m[1][2].abs();
        let scale = m[0][0].abs() + m[1][1].abs() + m[2][2].abs();
        if off <= 1e-300 || off <= 1e-17 * scale {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if m[p][q] == 0.0 {
                continue;
            }
            let theta = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            // m <- R^T m R with R the rotation in the (p, q) plane.
            for row in m.iter_mut() {
                let (mkp, mkq) = (row[p], row[q]);
                row[p] = c * mkp - s * mkq;
                row[q] = s * mkp + c * mkq;
            }
            let (rp, rq) = (m[p], m[q]);
            m[p] = [0, 1, 2].map(|k| c * rp[k] - s * rq[k]);
            m[q] = [0, 1, 2].map(|k| s * rp[k] + c * rq[k]);
            // Columns of v are the eigenvectors.
            for row in v.iter_mut() {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    let mut order = [0usize, 1, 2];
    order.sort_by(|&i, &j| m[i][i].total_cmp(&m[j][j]));
    let values = order.map(|k| m[k][k]);
    let vectors = order.map(|k| [v[0][k], v[1][k], v[2][k]]);
    (values, vectors)
}

/// Rigid-patch distribution of a force `force_n` and a moment `moment_nm`
/// (about `centroid_mm`, the weighted centroid of the samples) over weighted
/// samples: `f_i = w_i (F / W + (J^-1 M) x r_i)` with `r_i = p_i - c` (m),
/// `W = sum w_i` and `J = sum w_i (|r_i|^2 I - r_i r_i^T)`. Then
/// `sum f_i = F` and `sum r_i x f_i = M` up to round-off for any patch whose J
/// is not singular in the direction of M. A direction of J below 1e-9 of its
/// largest eigenvalue is dropped; if M has a component there above 1e-9 |M|,
/// the patch cannot carry it (all samples on a line) and this fails.
pub fn rigid_patch_forces(
    points: &[[f64; 3]],
    weights: &[f64],
    centroid_mm: [f64; 3],
    force_n: [f64; 3],
    moment_nm: [f64; 3],
) -> Result<Vec<[f64; 3]>, String> {
    let total: f64 = weights.iter().sum();
    if total.is_nan() || total <= 0.0 || points.len() != weights.len() {
        return Err("LOAD_PATCH_DEGENERATE: no weight".into());
    }
    let arms: Vec<[f64; 3]> = points
        .iter()
        .map(|p| [0, 1, 2].map(|d| (p[d] - centroid_mm[d]) * 1e-3))
        .collect();
    // Inertia of the normalized weights, m^2.
    let mut j = [[0.0; 3]; 3];
    for (r, w) in arms.iter().zip(weights) {
        let s = w / total;
        let rr = dot3(*r, *r);
        for a in 0..3 {
            for b in 0..3 {
                j[a][b] += s * (if a == b { rr } else { 0.0 } - r[a] * r[b]);
            }
        }
    }
    let m_len = norm(moment_nm);
    let omega = if m_len == 0.0 {
        [0.0; 3]
    } else {
        let (values, vectors) = sym3_eigen(j);
        let top = values[2];
        if top.is_nan() || top <= 0.0 {
            return Err(format!(
                "LOAD_MOMENT_PATCH_DEGENERATE: the patch is a point and cannot carry the moment                  {moment_nm:?} N*m"
            ));
        }
        let mut omega = [0.0; 3];
        let well_posed = values.iter().all(|l| *l > 1e-9 * top);
        if well_posed {
            // Direct solve: more accurate than the eigen basis.
            if let Some(inv) = crate::operator::invert3(&j) {
                omega = [0, 1, 2].map(|r| {
                    inv[3 * r] * moment_nm[0]
                        + inv[3 * r + 1] * moment_nm[1]
                        + inv[3 * r + 2] * moment_nm[2]
                });
            }
        }
        if !well_posed || omega.iter().any(|x| !x.is_finite()) || norm(omega) == 0.0 {
            omega = [0.0; 3];
            for (l, v) in values.iter().zip(&vectors) {
                let along = dot3(*v, moment_nm);
                if *l > 1e-9 * top {
                    for d in 0..3 {
                        omega[d] += along / l * v[d];
                    }
                } else if along.abs() > 1e-9 * m_len {
                    return Err(format!(
                        "LOAD_MOMENT_PATCH_DEGENERATE: the patch has (almost) no lever arm about                          {v:?}, so it cannot carry the moment component {along:.3e} N*m about it"
                    ));
                }
            }
        }
        omega
    };
    Ok(arms
        .iter()
        .zip(weights)
        .map(|(r, w)| {
            let s = w / total;
            let t = cross(omega, *r);
            [0, 1, 2].map(|d| s * (force_n[d] + t[d]))
        })
        .collect())
}

/// Deposit a load from a surface patch. A force alone is a uniform traction
/// through the patch centroid. A moment, or a force at a stated point (which
/// adds `(at - centroid) x F`), uses [`rigid_patch_forces`], so any direction
/// of moment is carried. Samples at h/4.
pub fn deposit_patch_load(
    grid: &StructuredGrid,
    masks: &NodeMasks,
    load: &PatchLoad,
) -> Result<Deposit, String> {
    let (case, region) = (load.case, load.region);
    let (points, weights) = sample_patch(load.mesh, grid.h_mm / 4.0);
    let area: f64 = weights.iter().sum();
    if points.is_empty() || area <= 0.0 {
        return Err(format!(
            "LOAD_REGION_EMPTY [{case}/{region}]: patch has no area"
        ));
    }
    let mut centroid = [0.0; 3];
    for (p, w) in points.iter().zip(&weights) {
        for d in 0..3 {
            centroid[d] += p[d] * w / area;
        }
    }
    if load.at_mm.is_some() && load.force_n.is_none() {
        return Err(format!(
            "LOAD_AT_NEEDS_FORCE [{case}/{region}]: at_mm is the point a force_n acts through"
        ));
    }
    let (forces, intended_m, kind): (Vec<[f64; 3]>, [f64; 3], _) =
        match (load.force_n, load.moment_nm, load.at_mm) {
            (Some(f), None, None) => (
                weights.iter().map(|w| f.map(|x| x * w / area)).collect(),
                // A force acts through the centroid.
                [0.0; 3],
                "force",
            ),
            (None, None, _) => {
                return Err(format!(
                    "LOAD_KIND [{case}/{region}]: give force_n, moment_nm or both"
                ));
            }
            (f, m, at) => {
                let f = f.unwrap_or([0.0; 3]);
                let mut total_m = m.unwrap_or([0.0; 3]);
                if let Some(at) = at {
                    let arm = [0, 1, 2].map(|d| (at[d] - centroid[d]) * 1e-3);
                    let extra = cross(arm, f);
                    for d in 0..3 {
                        total_m[d] += extra[d];
                    }
                }
                let forces = rigid_patch_forces(&points, &weights, centroid, f, total_m)
                    .map_err(|e| format!("{e} [{case}/{region}]"))?;
                let kind = match (norm(f) > 0.0, at.is_some(), m.is_some()) {
                    (false, _, _) => "moment",
                    (true, true, false) => "force_at_point",
                    _ => "force_and_moment",
                };
                (forces, total_m, kind)
            }
        };
    let spread = spread_points(grid, masks, &points, &forces, true, case, region)?;
    let mut intended_f = [0.0; 3];
    for f in &forces {
        for d in 0..3 {
            intended_f[d] += f[d];
        }
    }
    // The intended force is the requested one, not the sum of the shares.
    if let Some(f) = load.force_n.filter(|_| kind != "force") {
        intended_f = f;
    }
    if kind == "moment" {
        intended_f = [0.0; 3];
    }
    let mut report = finish_report(
        grid,
        &spread,
        ReportHead {
            case,
            region,
            kind,
            area_mm2: area,
            centroid_mm: centroid,
            sample_points: points.len(),
            dropped_in_obstacle: 0,
            dropped_off_preserve: 0,
        },
        intended_f,
        intended_m,
    );
    report.at_mm = load.at_mm;
    Ok(Deposit {
        nodal: spread.nodal.into_iter().collect(),
        report,
    })
}

/// Preserve-touching nodes within `tol_mm` of a surface patch.
pub fn select_patch_support_nodes(
    grid: &StructuredGrid,
    masks: &NodeMasks,
    patch: &TriMesh,
    tol_mm: f64,
) -> Vec<usize> {
    let bvh = TriBvh::new(patch);
    (0..grid.nodes())
        .into_par_iter()
        .filter(|&n| masks.preserve[n] && bvh.closest_within(grid.node_mm(n), tol_mm).is_some())
        .collect()
}

/// Preserve-touching nodes inside `region` grown by `tol_mm` (along the
/// normal only for a plane patch; in-plane by 1e-6 h for round-off).
pub fn select_support_nodes(
    grid: &StructuredGrid,
    masks: &NodeMasks,
    region: &Aabb,
    tol_mm: f64,
) -> Vec<usize> {
    let mut grown = region.grow(tol_mm);
    if let Ok(axis) = plane_axis(region) {
        let eps = 1e-6 * grid.h_mm;
        for a in (0..3).filter(|&a| a != axis) {
            grown.min[a] = region.min[a] - eps;
            grown.max[a] = region.max[a] + eps;
        }
    }
    (0..grid.nodes())
        .filter(|&n| masks.preserve[n] && grown.contains_closed(grid.node_mm(n), 0.0))
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn setup() -> (StructuredGrid, NodeMasks, Vec<Aabb>) {
        let g = StructuredGrid {
            nx: 4,
            ny: 4,
            nz: 3,
            h_mm: 1.5,
            origin_mm: [0.0; 3],
        };
        let classes = vec![CellClass::Preserve; g.cells()];
        let masks = node_masks(&g, &classes);
        let pres = vec![Aabb {
            min: [0.0; 3],
            max: [6.0, 6.0, 4.2],
        }];
        (g, masks, pres)
    }

    #[test]
    fn force_conserved_and_moment_exact_off_grid() {
        let (g, masks, pres) = setup();
        // Patch at z = 4.2, between node planes 3.0 and 4.5.
        let patch = Aabb {
            min: [0.5, 1.0, 4.2],
            max: [5.0, 5.5, 4.2],
        };
        let hole = Aabb {
            min: [2.0, 2.0, 3.0],
            max: [3.0, 3.0, 5.0],
        };
        let d = deposit_load(
            &g,
            &masks,
            &patch,
            &[hole],
            &pres,
            Some([1.0, -2.0, -7.36]),
            None,
            "c",
            "r",
        )
        .unwrap();
        assert!(d.report.force_error_n < 1e-12);
        assert!(d.report.moment_error_nm < 1e-15);
        assert!(d.report.dropped_in_obstacle > 0);
        let t = deposit_load(
            &g,
            &masks,
            &patch,
            &[hole],
            &pres,
            None,
            Some([0.0, 0.0, 0.3]),
            "c",
            "r",
        )
        .unwrap();
        assert!(norm(t.report.deposited_force_n) < 1e-12);
        assert!((t.report.deposited_moment_nm[2] - 0.3).abs() < 1e-12);
        assert!(
            deposit_load(
                &g,
                &masks,
                &patch,
                &[],
                &pres,
                None,
                Some([0.3, 0.0, 0.0]),
                "c",
                "r"
            )
            .is_err()
        );
    }

    #[test]
    fn rigid_patch_reproduces_force_and_moment() {
        // An irregular weighted patch: an annulus-like ring of points.
        let mut points = Vec::new();
        let mut weights = Vec::new();
        for i in 0..200 {
            let t = i as f64 * 0.137;
            let r = 3.0 + (i % 7) as f64 * 0.4;
            points.push([
                10.0 + r * t.cos(),
                -4.0 + r * t.sin(),
                2.0 + 0.3 * (i % 3) as f64,
            ]);
            weights.push(0.5 + (i % 5) as f64 * 0.1);
        }
        let w: f64 = weights.iter().sum();
        let mut c = [0.0; 3];
        for (p, wi) in points.iter().zip(&weights) {
            for d in 0..3 {
                c[d] += p[d] * wi / w;
            }
        }
        let (f, m) = ([3.0, -1.0, 7.5], [0.2, -0.7, 0.05]);
        let forces = rigid_patch_forces(&points, &weights, c, f, m).unwrap();
        let (mut sf, mut sm) = ([0.0; 3], [0.0; 3]);
        for (p, fi) in points.iter().zip(&forces) {
            let r = [0, 1, 2].map(|d| (p[d] - c[d]) * 1e-3);
            let mi = cross(r, *fi);
            for d in 0..3 {
                sf[d] += fi[d];
                sm[d] += mi[d];
            }
        }
        let e = |a: [f64; 3], b: [f64; 3]| norm([a[0] - b[0], a[1] - b[1], a[2] - b[2]]);
        assert!(e(sf, f) < 1e-12 * norm(f), "{sf:?}");
        assert!(e(sm, m) < 1e-12 * norm(m), "{sm:?}");
        // Points on a line cannot carry a twist about the line.
        let line: Vec<[f64; 3]> = (0..10).map(|i| [i as f64, 0.0, 0.0]).collect();
        let lw = vec![1.0; 10];
        let lc = [4.5, 0.0, 0.0];
        let err = rigid_patch_forces(&line, &lw, lc, f, [0.1, 0.0, 0.0]).unwrap_err();
        assert!(err.starts_with("LOAD_MOMENT_PATCH_DEGENERATE"), "{err}");
        // ... but they can carry bending across it.
        let ok = rigid_patch_forces(&line, &lw, lc, f, [0.0, 0.1, -0.2]).unwrap();
        let mut bm = [0.0; 3];
        for (p, fi) in line.iter().zip(&ok) {
            let r = [0, 1, 2].map(|d| (p[d] - lc[d]) * 1e-3);
            let mi = cross(r, *fi);
            for d in 0..3 {
                bm[d] += mi[d];
            }
        }
        assert!(e(bm, [0.0, 0.1, -0.2]) < 1e-12);
    }

    #[test]
    fn sym3_eigen_decomposes() {
        let a = [[4.0, 1.0, -2.0], [1.0, 3.0, 0.5], [-2.0, 0.5, 6.0]];
        let (l, v) = sym3_eigen(a);
        assert!(l[0] <= l[1] && l[1] <= l[2]);
        for k in 0..3 {
            for r in 0..3 {
                let av: f64 = (0..3).map(|c| a[r][c] * v[k][c]).sum();
                assert!((av - l[k] * v[k][r]).abs() < 1e-12, "{l:?} {v:?}");
            }
        }
    }

    #[test]
    fn support_takes_nearest_layer() {
        let (g, masks, _) = setup();
        let face = Aabb {
            min: [0.0, 0.0, 0.0],
            max: [0.0, 6.0, 4.5],
        };
        let nodes = select_support_nodes(&g, &masks, &face, 0.75);
        assert_eq!(nodes.len(), 5 * 4);
        assert!(nodes.iter().all(|&n| g.node_ijk(n)[0] == 0));
        // Off-grid face edges: no in-plane growth past the face.
        let face = Aabb {
            min: [0.2, 0.4, 0.0],
            max: [0.2, 5.0, 4.5],
        };
        let nodes = select_support_nodes(&g, &masks, &face, 0.75);
        assert_eq!(nodes.len(), 3 * 4);
        assert!(nodes.iter().all(|&n| {
            let [i, j, _] = g.node_ijk(n);
            i == 0 && (1..=3).contains(&j)
        }));
    }
}
