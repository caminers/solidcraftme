//! Integration of resultant force over explicitly identified exterior Hex8 faces.
use crate::fem::{HexMesh, NodalForce};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SurfaceLoad {
    /// Four nodes ordered around each exterior quadrilateral; duplicate faces are rejected.
    pub faces: Vec<[usize; 4]>,
    /// Total prescribed force in the part frame, N. Distributed with constant traction.
    pub resultant_n: [f64; 3],
    /// Point about which the total moment is recorded, in part-frame metres.
    pub moment_origin_m: [f64; 3],
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IntegratedLoad {
    pub forces: Vec<NodalForce>,
    pub area_m2: f64,
    pub centroid_m: [f64; 3],
    pub total_force_n: [f64; 3],
    pub total_moment_nm: [f64; 3],
}
const GAUSS: f64 = 0.5773502691896258;
const QUAD_SIGN: [[f64; 2]; 4] = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]];
const FACE: [[usize; 4]; 6] = [
    [0, 1, 2, 3],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];
fn sorted(mut face: [usize; 4]) -> [usize; 4] {
    face.sort_unstable();
    face
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(v: [f64; 3]) -> f64 {
    v.iter().map(|v| v * v).sum::<f64>().sqrt()
}

/// Reject interior/nonexistent/malformed faces and integrate one force over the patch.
/// This requires an already-qualified conforming mesh and a separately validated
/// mapping from CAD persistent faces. It does not perform that mapping itself.
pub fn integrate(mesh: &HexMesh, load: &SurfaceLoad) -> Result<IntegratedLoad, String> {
    integrate_with_centroid_offset(mesh, load).map(|(result, _)| result)
}

#[allow(clippy::needless_range_loop)]
fn integrate_with_centroid_offset(
    mesh: &HexMesh,
    load: &SurfaceLoad,
) -> Result<(IntegratedLoad, [f64; 3]), String> {
    if load.faces.is_empty()
        || load.faces.len() > 100_000
        || load
            .resultant_n
            .iter()
            .chain(&load.moment_origin_m)
            .any(|x| !x.is_finite())
    {
        return Err("LOAD_PATCH_INVALID".into());
    }
    let mut exterior: BTreeMap<[usize; 4], (usize, Vec<[usize; 4]>)> = BTreeMap::new();
    for cell in &mesh.cells {
        if cell.iter().any(|n| *n >= mesh.nodes_m.len()) {
            return Err("MESH_CONNECTIVITY_INVALID".into());
        }
        for f in FACE {
            let seq = f.map(|i| cell[i]);
            let entry = exterior.entry(sorted(seq)).or_default();
            entry.0 += 1;
            entry.1.push(seq);
        }
    }
    let mut seen = BTreeSet::new();
    let mut weights = BTreeMap::<usize, f64>::new();
    let mut area = 0.0;
    let mut area_moment = [0.0; 3];
    for face in &load.faces {
        let key = sorted(*face);
        if !seen.insert(key) {
            return Err("LOAD_FACE_DUPLICATE".into());
        }
        let (count, seqs) = exterior.get(&key).ok_or("LOAD_FACE_NOT_IN_MESH")?;
        if *count != 1 {
            return Err("LOAD_FACE_NOT_EXTERIOR".into());
        }
        // An arbitrary permutation can create a bow tie; accept only rotations or reversals.
        let seq = seqs[0];
        let cyclic = (0..4).any(|shift| {
            (0..4).all(|i| face[i] == seq[(i + shift) % 4])
                || (0..4).all(|i| face[i] == seq[(shift + 4 - i) % 4])
        });
        if !cyclic {
            return Err("LOAD_FACE_ORDER_INVALID".into());
        }
        if face
            .iter()
            .any(|n| mesh.nodes_m[*n].iter().any(|v| !v.is_finite()))
        {
            return Err("MESH_COORDINATE_INVALID".into());
        }
        for a in [-GAUSS, GAUSS] {
            for b in [-GAUSS, GAUSS] {
                let anchor = mesh.nodes_m[face[0]];
                let mut pos =
                    std::array::from_fn::<_, 3, _>(|j| anchor[j] - load.moment_origin_m[j]);
                let mut tangent_a = [0.0; 3];
                let mut tangent_b = [0.0; 3];
                let mut shape = [0.0; 4];
                for i in 0..4 {
                    let s = QUAD_SIGN[i];
                    shape[i] = (1.0 + s[0] * a) * (1.0 + s[1] * b) / 4.0;
                    let da = s[0] * (1.0 + s[1] * b) / 4.0;
                    let db = s[1] * (1.0 + s[0] * a) / 4.0;
                    for j in 0..3 {
                        let x = mesh.nodes_m[face[i]][j] - anchor[j];
                        pos[j] += shape[i] * x;
                        tangent_a[j] += da * x;
                        tangent_b[j] += db * x;
                    }
                }
                let da = norm(cross(tangent_a, tangent_b));
                let length = norm(tangent_a).max(norm(tangent_b));
                if !da.is_finite() || length == 0.0 || da <= 1e-12 * length * length {
                    return Err("LOAD_FACE_DEGENERATE".into());
                }
                area += da;
                for i in 0..3 {
                    area_moment[i] += pos[i] * da;
                }
                for i in 0..4 {
                    *weights.entry(face[i]).or_default() += shape[i] * da;
                }
            }
        }
    }
    if !area.is_finite() || area <= 0.0 {
        return Err("LOAD_AREA_INVALID".into());
    }
    let centroid_offset = area_moment.map(|v| v / area);
    let centroid = std::array::from_fn(|i| load.moment_origin_m[i] + centroid_offset[i]);
    let mut forces = Vec::new();
    let mut resultant = [0.0; 3];
    let mut moment = [0.0; 3];
    for (node, weight) in weights {
        let force = load.resultant_n.map(|v| v * weight / area);
        let pos = mesh.nodes_m[node];
        let arm = std::array::from_fn(|i| pos[i] - load.moment_origin_m[i]);
        let torque = cross(arm, force);
        for i in 0..3 {
            resultant[i] += force[i];
            moment[i] += torque[i];
        }
        forces.push(NodalForce {
            node,
            force_n: force,
        });
    }
    if resultant.iter().chain(&moment).any(|v| !v.is_finite()) {
        return Err("LOAD_INTEGRATION_OVERFLOW".into());
    }
    Ok((
        IntegratedLoad {
            forces,
            area_m2: area,
            centroid_m: centroid,
            total_force_n: resultant,
            total_moment_nm: moment,
        },
        centroid_offset,
    ))
}

/// An explicitly nonuniform traction model for a qualified planar or curved patch.
/// Density varies linearly along `direction_part` relative to the patch centroid.
/// A caller supplies a maximum allowable relative deviation from uniform traction.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConservativeTraction {
    pub direction_part: [f64; 3],
    pub target_moment_nm: [f64; 3],
    pub max_relative_distortion: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConservativeResult {
    pub integrated: IntegratedLoad,
    /// Density = 1 + gradient_per_m * dot(position - centroid, unit_direction).
    pub gradient_per_m: f64,
    pub unit_direction_part: [f64; 3],
    pub traction_ratio_min: f64,
    pub traction_ratio_max: f64,
    pub target_moment_nm: [f64; 3],
    pub moment_relative_error: f64,
}

/// Integrate an explicitly nonuniform traction whose resultant force equals the
/// prescribed total and whose moment matches the requested target. This does
/// not qualify CAD-to-mesh mappings, the patch or material properties. The
/// target must be attainable by the selected single linear direction; it is not
/// silently replaced by a different moment. The distortion bound is checked at
/// every node and quadrature point, and the final moment is checked at 1e-6.
#[allow(clippy::needless_range_loop)]
pub fn integrate_conservative(
    mesh: &HexMesh,
    load: &SurfaceLoad,
    model: &ConservativeTraction,
) -> Result<ConservativeResult, String> {
    let (uniform, centroid_offset) = integrate_with_centroid_offset(mesh, load)?;
    if model
        .direction_part
        .iter()
        .chain(&model.target_moment_nm)
        .any(|x| !x.is_finite())
        || !model.max_relative_distortion.is_finite()
        || !(0.0..1.0).contains(&model.max_relative_distortion)
    {
        return Err("TRACTION_MODEL_INVALID".into());
    }
    let direction_norm = norm(model.direction_part);
    let force_norm = norm(load.resultant_n);
    if !direction_norm.is_finite()
        || direction_norm <= 1e-15
        || !force_norm.is_finite()
        || force_norm <= 1e-15
    {
        return Err("TRACTION_DIRECTION_OR_FORCE_INVALID".into());
    }
    let direction = model.direction_part.map(|x| x / direction_norm);
    let mut covariance = [0.; 3];
    let mut corrections = BTreeMap::<usize, f64>::new();
    let mut sample_positions = Vec::new();
    for face in &load.faces {
        for a in [-GAUSS, GAUSS] {
            for b in [-GAUSS, GAUSS] {
                let anchor = mesh.nodes_m[face[0]];
                let mut offset = std::array::from_fn::<_, 3, _>(|j| {
                    (anchor[j] - load.moment_origin_m[j]) - centroid_offset[j]
                });
                let mut ta = [0.; 3];
                let mut tb = [0.; 3];
                let mut shape = [0.; 4];
                for i in 0..4 {
                    let s = QUAD_SIGN[i];
                    shape[i] = (1. + s[0] * a) * (1. + s[1] * b) / 4.;
                    let da = s[0] * (1. + s[1] * b) / 4.;
                    let db = s[1] * (1. + s[0] * a) / 4.;
                    for j in 0..3 {
                        let x = mesh.nodes_m[face[i]][j] - anchor[j];
                        offset[j] += shape[i] * x;
                        ta[j] += da * x;
                        tb[j] += db * x;
                    }
                }
                let weight = norm(cross(ta, tb));
                let projection: f64 = (0..3).map(|i| offset[i] * direction[i]).sum();
                for i in 0..3 {
                    covariance[i] += offset[i] * projection * weight / uniform.area_m2;
                }
                for i in 0..4 {
                    *corrections.entry(face[i]).or_default() +=
                        shape[i] * projection * weight / uniform.area_m2;
                }
                sample_positions.push(projection);
            }
        }
    }
    let derivative = cross(covariance, load.resultant_n);
    let desired: [f64; 3] =
        std::array::from_fn(|i| model.target_moment_nm[i] - uniform.total_moment_nm[i]);
    let denom: f64 = derivative.iter().map(|x| x * x).sum();
    if !denom.is_finite() || denom <= f64::MIN_POSITIVE {
        return Err("TRACTION_MOMENT_DIRECTION_DEGENERATE".into());
    }
    let gradient = (0..3).map(|i| desired[i] * derivative[i]).sum::<f64>() / denom;
    if !gradient.is_finite() {
        return Err("TRACTION_MODEL_INVALID".into());
    }
    let mut lo = 1_f64;
    let mut hi = 1_f64;
    for projection in sample_positions
        .into_iter()
        .chain(corrections.keys().map(|n| {
            (0..3)
                .map(|i| {
                    ((mesh.nodes_m[*n][i] - load.moment_origin_m[i]) - centroid_offset[i])
                        * direction[i]
                })
                .sum()
        }))
    {
        let ratio = 1. + gradient * projection;
        if !ratio.is_finite() {
            return Err("TRACTION_MODEL_INVALID".into());
        }
        lo = lo.min(ratio);
        hi = hi.max(ratio);
    }
    if lo <= 0. || (1. - lo).max(hi - 1.) > model.max_relative_distortion {
        return Err("TRACTION_DISTORTION_EXCEEDED".into());
    }
    let mut forces = Vec::with_capacity(uniform.forces.len());
    let mut total_force = [0.; 3];
    let mut total_moment = [0.; 3];
    for force in &uniform.forces {
        let correction = corrections
            .get(&force.node)
            .ok_or("TRACTION_INTERNAL_INVALID")?;
        let f =
            std::array::from_fn(|i| force.force_n[i] + load.resultant_n[i] * gradient * correction);
        let arm = std::array::from_fn(|i| mesh.nodes_m[force.node][i] - load.moment_origin_m[i]);
        let torque = cross(arm, f);
        for i in 0..3 {
            total_force[i] += f[i];
            total_moment[i] += torque[i];
        }
        forces.push(NodalForce {
            node: force.node,
            force_n: f,
        });
    }
    let scale = norm(model.target_moment_nm)
        .max(norm(uniform.total_moment_nm))
        .max(force_norm * uniform.area_m2.sqrt() * 1e-12);
    let error = norm(std::array::from_fn(|i| {
        total_moment[i] - model.target_moment_nm[i]
    })) / scale;
    let force_error = norm(std::array::from_fn(|i| {
        total_force[i] - load.resultant_n[i]
    })) / force_norm;
    if !error.is_finite() || !force_error.is_finite() || error > 1e-6 || force_error > 1e-6 {
        return Err("TRACTION_MOMENT_UNATTAINABLE".into());
    }
    Ok(ConservativeResult {
        integrated: IntegratedLoad {
            forces,
            area_m2: uniform.area_m2,
            centroid_m: uniform.centroid_m,
            total_force_n: total_force,
            total_moment_nm: total_moment,
        },
        gradient_per_m: gradient,
        unit_direction_part: direction,
        traction_ratio_min: lo,
        traction_ratio_max: hi,
        target_moment_nm: model.target_moment_nm,
        moment_relative_error: error,
    })
}
