//! Experimental uniform traction transfer between coplanar triangle and Hex8 patches.
//! This does not certify CAD mapping, geometric overlap, or material applicability.
use crate::{
    fem::{HexMesh, NodalForce},
    surface::{SurfaceLoad, integrate},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanarOverlapInput {
    pub faces: Vec<[usize; 4]>,
    /// Source triangle vertices in the part frame, metres.
    pub source_triangles_m: Vec<[[f64; 3]; 3]>,
    pub plane_origin_m: [f64; 3],
    /// Explicit orthonormal in-plane axes, in the part frame.
    pub plane_u: [f64; 3],
    pub plane_v: [f64; 3],
    pub plane_tolerance_m: f64,
    pub resultant_n: [f64; 3],
    pub moment_origin_m: [f64; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanarFaceCoverage {
    /// Index in the caller's selected face list.
    pub face_index: usize,
    pub mesh_area_m2: f64,
    pub overlap_area_m2: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanarSourceTriangleCoverage {
    /// Index in the captured triangle list used for this transfer.
    pub triangle_index: usize,
    pub source_area_m2: f64,
    pub overlap_area_m2: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlanarOverlapResult {
    pub forces: Vec<NodalForce>,
    pub source_area_m2: f64,
    pub mesh_area_m2: f64,
    pub overlap_area_m2: f64,
    pub excess_mesh_area_m2: f64,
    pub excess_mesh_fraction: f64,
    pub face_coverage: Vec<PlanarFaceCoverage>,
    /// Empty for historical results created before triangle-level evidence.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_triangle_coverage: Vec<PlanarSourceTriangleCoverage>,
    pub uncovered_fraction: f64,
    pub source_force_n: [f64; 3],
    pub source_moment_nm: [f64; 3],
    pub transferred_force_n: [f64; 3],
    pub transferred_moment_nm: [f64; 3],
    pub max_inverse_error_m: f64,
    /// Floating-point overlap screen, not an exact or interval certificate.
    pub source_candidate_pairs_checked: usize,
    pub mesh_candidate_pairs_checked: usize,
    pub qualification: String,
}

/// Explicit identities and parameters for experimental transfer from a tagged
/// captured surface. A face index alone does not prove persistent CAD identity.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CapturedPlanarRequest {
    pub expected_surface_sha256: String,
    pub source_object_id: u64,
    pub source_face_index: u64,
    pub surface_weld_tolerance_m: f64,
    pub mesh_faces: Vec<[usize; 4]>,
    pub plane_origin_m: [f64; 3],
    pub plane_u: [f64; 3],
    pub plane_v: [f64; 3],
    pub plane_tolerance_m: f64,
    pub resultant_n: [f64; 3],
    pub moment_origin_m: [f64; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CapturedPlanarResult {
    pub source_surface_sha256: String,
    pub source_object_id: u64,
    pub source_face_index: u64,
    pub source_triangle_count: usize,
    pub max_weld_displacement_m: f64,
    pub self_intersections_checked: bool,
    pub transfer: PlanarOverlapResult,
}

/// Require an edge-connected tagged patch; vertex-only contact is ambiguous.
fn connected_tagged_triangles(
    surface: &crate::geometry::SurfaceInspection,
    face_index: u64,
) -> Result<Vec<&crate::geometry::TaggedTriangle>, String> {
    let selected: Vec<_> = surface
        .triangles
        .iter()
        .filter(|t| t.face_index == face_index)
        .collect();
    if selected.is_empty() {
        return Err("CAPTURED_FACE_EMPTY".into());
    }
    let mut owners = BTreeMap::<(usize, usize), Vec<usize>>::new();
    for (i, triangle) in selected.iter().enumerate() {
        let [a, b, c] = triangle.vertices;
        for (x, y) in [(a, b), (b, c), (c, a)] {
            owners.entry((x.min(y), x.max(y))).or_default().push(i);
        }
    }
    let mut adjacency = vec![Vec::new(); selected.len()];
    for edges in owners.values() {
        if edges.len() > 2 {
            return Err("CAPTURED_FACE_NONMANIFOLD".into());
        }
        if edges.len() == 2 {
            adjacency[edges[0]].push(edges[1]);
            adjacency[edges[1]].push(edges[0]);
        }
    }
    let mut seen = vec![false; selected.len()];
    let mut stack = vec![0];
    while let Some(i) = stack.pop() {
        if !seen[i] {
            seen[i] = true;
            stack.extend(adjacency[i].iter().copied());
        }
    }
    if seen.iter().any(|v| !v) {
        return Err("CAPTURED_FACE_DISCONNECTED".into());
    }
    // On an already manifold closed surface, each tagged boundary vertex must
    // have two incident boundary edges. Four or more indicate a pinched patch.
    let mut boundary_degree = BTreeMap::<usize, usize>::new();
    for (&(a, b), edges) in &owners {
        if edges.len() == 1 {
            *boundary_degree.entry(a).or_default() += 1;
            *boundary_degree.entry(b).or_default() += 1;
        }
    }
    if boundary_degree.values().any(|degree| *degree != 2) {
        return Err("CAPTURED_FACE_PINCHED_VERTEX".into());
    }
    Ok(selected)
}

/// Read the exact digest-identified 3MF, select triangles by object and tag,
/// and invoke the experimental planar transfer. Inspection does not prove
/// self-intersection freedom, face-name identity or CAD-to-mesh correspondence.
pub fn integrate_captured_planar_overlap(
    mesh: &HexMesh,
    source_3mf: &[u8],
    request: &CapturedPlanarRequest,
) -> Result<CapturedPlanarResult, String> {
    let hash = format!("{:x}", Sha256::digest(source_3mf));
    if request.expected_surface_sha256 != hash {
        return Err("CAPTURED_SURFACE_DIGEST_MISMATCH".into());
    }
    let surface = crate::geometry::inspect_3mf(
        source_3mf,
        request.source_object_id,
        request.surface_weld_tolerance_m,
    )?;
    let triangles: Vec<_> = connected_tagged_triangles(&surface, request.source_face_index)?
        .into_iter()
        .map(|t| t.vertices.map(|i| surface.points_m[i]))
        .collect();
    let count = triangles.len();
    let input = PlanarOverlapInput {
        faces: request.mesh_faces.clone(),
        source_triangles_m: triangles,
        plane_origin_m: request.plane_origin_m,
        plane_u: request.plane_u,
        plane_v: request.plane_v,
        plane_tolerance_m: request.plane_tolerance_m,
        resultant_n: request.resultant_n,
        moment_origin_m: request.moment_origin_m,
    };
    let transfer = integrate_planar_overlap(mesh, &input)?;
    Ok(CapturedPlanarResult {
        source_surface_sha256: hash,
        source_object_id: request.source_object_id,
        source_face_index: request.source_face_index,
        source_triangle_count: count,
        max_weld_displacement_m: surface.max_weld_displacement_m,
        self_intersections_checked: surface.self_intersections_checked,
        transfer,
    })
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}
fn orient(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}
fn project(p: [f64; 3], q: &PlanarOverlapInput, normal: [f64; 3]) -> Result<[f64; 2], String> {
    if p.iter().any(|x| !x.is_finite()) {
        return Err("OVERLAP_POINT_INVALID".into());
    }
    let d = sub(p, q.plane_origin_m);
    if dot(d, normal).abs() > q.plane_tolerance_m {
        return Err("OVERLAP_NONPLANAR".into());
    }
    Ok([dot(d, q.plane_u), dot(d, q.plane_v)])
}

/// Intersect a convex polygon with one directed line; interior is its left side.
fn clip(poly: &[[f64; 2]], a: [f64; 2], b: [f64; 2]) -> Result<Vec<[f64; 2]>, String> {
    let mut out = Vec::new();
    if poly.is_empty() {
        return Ok(out);
    }
    let mut previous = *poly.last().ok_or("OVERLAP_INTERNAL")?;
    let mut old = orient(a, b, previous);
    for &current in poly {
        let now = orient(a, b, current);
        if !old.is_finite() || !now.is_finite() {
            return Err("OVERLAP_OVERFLOW".into());
        }
        if (old >= 0.) != (now >= 0.) {
            let f = old / (old - now);
            out.push([
                previous[0] + f * (current[0] - previous[0]),
                previous[1] + f * (current[1] - previous[1]),
            ]);
        }
        if now >= 0. {
            out.push(current);
        }
        previous = current;
        old = now;
    }
    Ok(out)
}

fn polygon_area(poly: &[[f64; 2]]) -> f64 {
    if poly.len() < 3 {
        return 0.;
    }
    (1..poly.len() - 1)
        .map(|i| orient(poly[0], poly[i], poly[i + 1]))
        .sum::<f64>()
        .abs()
        / 2.
}

/// Screen positive-area overlap; shared boundaries are allowed. Floating point
/// and the explicit small-area tolerance prevent this from being a certificate.
fn screen_overlaps(polygons: &[Vec<[f64; 2]>], error: &str) -> Result<usize, String> {
    let bounds: Vec<[f64; 4]> = polygons
        .iter()
        .map(|p| {
            [
                p.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min),
                p.iter().map(|v| v[0]).fold(f64::NEG_INFINITY, f64::max),
                p.iter().map(|v| v[1]).fold(f64::INFINITY, f64::min),
                p.iter().map(|v| v[1]).fold(f64::NEG_INFINITY, f64::max),
            ]
        })
        .collect();
    let areas: Vec<f64> = polygons.iter().map(|p| polygon_area(p)).collect();
    if areas.iter().any(|a| !a.is_finite() || *a <= 0.) {
        return Err("OVERLAP_POLYGON_INVALID".into());
    }
    let mut order: Vec<usize> = (0..polygons.len()).collect();
    order.sort_unstable_by(|&a, &b| bounds[a][0].total_cmp(&bounds[b][0]));
    let mut checked = 0usize;
    for (position, &i) in order.iter().enumerate() {
        for &j in &order[position + 1..] {
            if bounds[j][0] > bounds[i][1] {
                break;
            }
            checked += 1;
            if checked > 25_000_000 {
                return Err("OVERLAP_SCREEN_LIMIT".into());
            }
            if bounds[j][2] > bounds[i][3] || bounds[j][3] < bounds[i][2] {
                continue;
            }
            let clipper = &polygons[j];
            let orientation = orient(clipper[0], clipper[1], clipper[2]);
            if !orientation.is_finite() || orientation == 0. {
                return Err("OVERLAP_POLYGON_INVALID".into());
            }
            let mut intersection = polygons[i].clone();
            for k in 0..clipper.len() {
                let (a, b) = if orientation > 0. {
                    (clipper[k], clipper[(k + 1) % clipper.len()])
                } else {
                    (clipper[(k + 1) % clipper.len()], clipper[k])
                };
                intersection = clip(&intersection, a, b)?;
                if intersection.len() < 3 {
                    break;
                }
            }
            let area = polygon_area(&intersection);
            if !area.is_finite() {
                return Err("OVERLAP_OVERFLOW".into());
            }
            if area > 1e-30 + 1e-12 * areas[i].min(areas[j]) {
                return Err(error.into());
            }
        }
    }
    Ok(checked)
}

const S: [[f64; 2]; 4] = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]];
fn weights(quad: [[f64; 2]; 4], p: [f64; 2]) -> Result<([f64; 4], f64), String> {
    let (mut u, mut v) = (0., 0.);
    for _ in 0..30 {
        let shape = S.map(|s| (1. + s[0] * u) * (1. + s[1] * v) / 4.);
        let du = S.map(|s| s[0] * (1. + s[1] * v) / 4.);
        let dv = S.map(|s| s[1] * (1. + s[0] * u) / 4.);
        let x: [f64; 2] =
            std::array::from_fn(|j| (0..4).map(|i| shape[i] * quad[i][j]).sum::<f64>() - p[j]);
        let a: [f64; 2] = std::array::from_fn(|j| (0..4).map(|i| du[i] * quad[i][j]).sum());
        let b: [f64; 2] = std::array::from_fn(|j| (0..4).map(|i| dv[i] * quad[i][j]).sum());
        let det = a[0] * b[1] - a[1] * b[0];
        if !det.is_finite() || det.abs() <= 1e-24 {
            return Err("OVERLAP_QUAD_DEGENERATE".into());
        }
        let step_u = (x[0] * b[1] - x[1] * b[0]) / det;
        let step_v = (a[0] * x[1] - a[1] * x[0]) / det;
        u -= step_u;
        v -= step_v;
        if step_u.abs().max(step_v.abs()) < 1e-12 {
            let w = S.map(|s| (1. + s[0] * u) * (1. + s[1] * v) / 4.);
            let dx = (0..4).map(|i| w[i] * quad[i][0]).sum::<f64>() - p[0];
            let dy = (0..4).map(|i| w[i] * quad[i][1]).sum::<f64>() - p[1];
            let error = dx.hypot(dy);
            if !error.is_finite()
                || error > 1e-11
                || u.abs() > 1. + 1e-6
                || v.abs() > 1. + 1e-6
                || w.iter().any(|x| *x < -1e-6)
            {
                return Err("OVERLAP_INVERSE_INVALID".into());
            }
            return Ok((w, error));
        }
    }
    Err("OVERLAP_INVERSE_NONCONVERGED".into())
}

/// Uniform source traction is integrated only where source triangles overlap
/// explicitly named mesh faces. No renormalization compensates for uncovered
/// source area. Floating-point pair screens refuse substantial overlaps but do
/// not certify nonoverlap. Source identity, geometry accuracy and support mapping
/// must be established independently before admission.
pub fn integrate_planar_overlap(
    mesh: &HexMesh,
    q: &PlanarOverlapInput,
) -> Result<PlanarOverlapResult, String> {
    if q.faces.is_empty()
        || q.source_triangles_m.is_empty()
        || q.source_triangles_m.len() > 100_000
        || q.faces
            .len()
            .checked_mul(q.source_triangles_m.len())
            .is_none_or(|n| n > 25_000_000)
        || !q.plane_tolerance_m.is_finite()
        || !(1e-12..=1e-3).contains(&q.plane_tolerance_m)
        || q.plane_origin_m
            .iter()
            .chain(&q.plane_u)
            .chain(&q.plane_v)
            .chain(&q.resultant_n)
            .chain(&q.moment_origin_m)
            .any(|x| !x.is_finite())
        || (dot(q.plane_u, q.plane_u) - 1.).abs() > 1e-10
        || (dot(q.plane_v, q.plane_v) - 1.).abs() > 1e-10
        || dot(q.plane_u, q.plane_v).abs() > 1e-10
    {
        return Err("OVERLAP_INPUT_INVALID".into());
    }
    let normal = cross(q.plane_u, q.plane_v);
    // Reuse strict face existence, exterior-incidence, cyclic-order and duplicate checks.
    integrate(
        mesh,
        &SurfaceLoad {
            faces: q.faces.clone(),
            resultant_n: [0.; 3],
            moment_origin_m: q.moment_origin_m,
        },
    )?;
    let mut sources = Vec::with_capacity(q.source_triangles_m.len());
    let mut source_area = 0.;
    let mut source_first = [0.; 3];
    let mut source_triangle_coverage = Vec::with_capacity(q.source_triangles_m.len());
    for tri in &q.source_triangles_m {
        let p = [
            project(tri[0], q, normal)?,
            project(tri[1], q, normal)?,
            project(tri[2], q, normal)?,
        ];
        let a = orient(p[0], p[1], p[2]).abs() / 2.;
        if !a.is_finite() || a <= 1e-28 {
            return Err("OVERLAP_SOURCE_DEGENERATE".into());
        }
        source_area += a;
        source_triangle_coverage.push(PlanarSourceTriangleCoverage {
            triangle_index: source_triangle_coverage.len(),
            source_area_m2: a,
            overlap_area_m2: 0.0,
        });
        for (j, v) in source_first.iter_mut().enumerate() {
            *v += a
                * ((tri[0][j] - q.moment_origin_m[j])
                    + (tri[1][j] - q.moment_origin_m[j])
                    + (tri[2][j] - q.moment_origin_m[j]))
                / 3.;
        }
        let bounds = [
            p.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min),
            p.iter().map(|v| v[0]).fold(f64::NEG_INFINITY, f64::max),
            p.iter().map(|v| v[1]).fold(f64::INFINITY, f64::min),
            p.iter().map(|v| v[1]).fold(f64::NEG_INFINITY, f64::max),
        ];
        sources.push((p, bounds));
    }
    if !source_area.is_finite() || source_area <= 0. {
        return Err("OVERLAP_SOURCE_INVALID".into());
    }
    let source_arm = source_first.map(|v| v / source_area);
    let source_moment = cross(source_arm, q.resultant_n);
    if source_arm
        .iter()
        .chain(&source_moment)
        .any(|x| !x.is_finite())
    {
        return Err("OVERLAP_OVERFLOW".into());
    }
    let source_polygons: Vec<Vec<[f64; 2]>> = sources.iter().map(|(p, _)| p.to_vec()).collect();
    let source_pairs = screen_overlaps(&source_polygons, "OVERLAP_SOURCE_TRIANGLES")?;
    let mut quad_polygons = Vec::with_capacity(q.faces.len());
    let mut mesh_area = 0.;
    for face in &q.faces {
        let quad = [
            project(mesh.nodes_m[face[0]], q, normal)?,
            project(mesh.nodes_m[face[1]], q, normal)?,
            project(mesh.nodes_m[face[2]], q, normal)?,
            project(mesh.nodes_m[face[3]], q, normal)?,
        ];
        let turn = orient(quad[0], quad[1], quad[2]);
        if turn.abs() <= 1e-24
            || (0..4).any(|i| orient(quad[i], quad[(i + 1) % 4], quad[(i + 2) % 4]) * turn <= 0.)
        {
            return Err("OVERLAP_QUAD_NONCONVEX".into());
        }
        mesh_area += (orient(quad[0], quad[1], quad[2]).abs()
            + orient(quad[0], quad[2], quad[3]).abs())
            / 2.;
        quad_polygons.push(quad.to_vec());
    }
    if !mesh_area.is_finite() || mesh_area <= 0. {
        return Err("OVERLAP_MESH_AREA_INVALID".into());
    }
    let mesh_pairs = screen_overlaps(&quad_polygons, "OVERLAP_MESH_FACES")?;
    let mut node_weights = BTreeMap::<usize, f64>::new();
    let (mut overlap, mut max_error) = (0., 0_f64);
    let mut face_coverage = Vec::with_capacity(q.faces.len());
    for (face_index, face) in q.faces.iter().enumerate() {
        let mut face_overlap = 0.;
        let quad = [
            project(mesh.nodes_m[face[0]], q, normal)?,
            project(mesh.nodes_m[face[1]], q, normal)?,
            project(mesh.nodes_m[face[2]], q, normal)?,
            project(mesh.nodes_m[face[3]], q, normal)?,
        ];
        let turn = orient(quad[0], quad[1], quad[2]);
        if turn.abs() <= 1e-24
            || (0..4).any(|i| orient(quad[i], quad[(i + 1) % 4], quad[(i + 2) % 4]) * turn <= 0.)
        {
            return Err("OVERLAP_QUAD_NONCONVEX".into());
        }
        let bounds = [
            quad.iter().map(|v| v[0]).fold(f64::INFINITY, f64::min),
            quad.iter().map(|v| v[0]).fold(f64::NEG_INFINITY, f64::max),
            quad.iter().map(|v| v[1]).fold(f64::INFINITY, f64::min),
            quad.iter().map(|v| v[1]).fold(f64::NEG_INFINITY, f64::max),
        ];
        for (triangle_index, (tri, triangle_bounds)) in sources.iter().enumerate() {
            if triangle_bounds[0] > bounds[1]
                || triangle_bounds[1] < bounds[0]
                || triangle_bounds[2] > bounds[3]
                || triangle_bounds[3] < bounds[2]
            {
                continue;
            }
            let mut polygon = tri.to_vec();
            for i in 0..4 {
                let (a, b) = if turn > 0. {
                    (quad[i], quad[(i + 1) % 4])
                } else {
                    (quad[(i + 1) % 4], quad[i])
                };
                polygon = clip(&polygon, a, b)?;
                if polygon.len() < 3 {
                    break;
                }
            }
            for j in 1..polygon.len().saturating_sub(1) {
                let p = [polygon[0], polygon[j], polygon[j + 1]];
                let a = orient(p[0], p[1], p[2]).abs() / 2.;
                if a <= 1e-30 {
                    continue;
                }
                if !a.is_finite() {
                    return Err("OVERLAP_OVERFLOW".into());
                }
                overlap += a;
                face_overlap += a;
                source_triangle_coverage[triangle_index].overlap_area_m2 += a;
                // A physical bilinear inverse is generally non-polynomial on
                // a distorted quad. Refine the triangle quadrature; the initial
                // unrefined rule failed a full nodal-vector comparison.
                let mut pieces = vec![p];
                for _ in 0..3 {
                    let mut next = Vec::with_capacity(pieces.len() * 4);
                    for t in pieces {
                        let mid =
                            |x: [f64; 2], y: [f64; 2]| [(x[0] + y[0]) / 2., (x[1] + y[1]) / 2.];
                        let (ab, bc, ca) = (mid(t[0], t[1]), mid(t[1], t[2]), mid(t[2], t[0]));
                        next.extend([[t[0], ab, ca], [ab, t[1], bc], [ca, bc, t[2]], [ab, bc, ca]]);
                    }
                    pieces = next;
                }
                for piece in pieces {
                    for major in 0..3 {
                        let pos = std::array::from_fn(|k| {
                            (0..3)
                                .map(|i| piece[i][k] * if i == major { 2. / 3. } else { 1. / 6. })
                                .sum()
                        });
                        let (w, error) = weights(quad, pos)?;
                        max_error = max_error.max(error);
                        for i in 0..4 {
                            *node_weights.entry(face[i]).or_default() += a * w[i] / (64. * 3.);
                        }
                    }
                }
            }
        }
        let face_area = (orient(quad[0], quad[1], quad[2]).abs()
            + orient(quad[0], quad[2], quad[3]).abs())
            / 2.;
        if !face_overlap.is_finite() || face_overlap < 0. || face_overlap > face_area * (1. + 1e-8)
        {
            return Err("OVERLAP_FACE_AREA_INVALID".into());
        }
        face_coverage.push(PlanarFaceCoverage {
            face_index,
            mesh_area_m2: face_area,
            overlap_area_m2: face_overlap,
        });
    }
    if !overlap.is_finite()
        || overlap > source_area * (1. + 1e-8)
        || overlap > mesh_area * (1. + 1e-8)
    {
        return Err("OVERLAP_AREA_INVALID_OR_DUPLICATED".into());
    }
    if source_triangle_coverage.iter().any(|triangle| {
        !triangle.overlap_area_m2.is_finite()
            || triangle.overlap_area_m2 < 0.0
            || triangle.overlap_area_m2 > triangle.source_area_m2 * (1.0 + 1e-8)
    }) {
        return Err("OVERLAP_SOURCE_TRIANGLE_AREA_INVALID".into());
    }
    let mut forces = Vec::new();
    let mut total = [0.; 3];
    let mut moment = [0.; 3];
    for (node, w) in node_weights {
        let f = q.resultant_n.map(|x| x * w / source_area);
        let m = cross(sub(mesh.nodes_m[node], q.moment_origin_m), f);
        for i in 0..3 {
            total[i] += f[i];
            moment[i] += m[i];
        }
        forces.push(NodalForce { node, force_n: f });
    }
    if total.iter().chain(&moment).any(|x| !x.is_finite()) {
        return Err("OVERLAP_OVERFLOW".into());
    }
    Ok(PlanarOverlapResult {
        forces,
        source_area_m2: source_area,
        mesh_area_m2: mesh_area,
        overlap_area_m2: overlap,
        excess_mesh_area_m2: (mesh_area - overlap).max(0.),
        excess_mesh_fraction: ((mesh_area - overlap) / mesh_area).max(0.),
        face_coverage,
        source_triangle_coverage,
        uncovered_fraction: 1. - overlap / source_area,
        source_force_n: q.resultant_n,
        source_moment_nm: source_moment,
        transferred_force_n: total,
        transferred_moment_nm: moment,
        max_inverse_error_m: max_error,
        source_candidate_pairs_checked: source_pairs,
        mesh_candidate_pairs_checked: mesh_pairs,
        qualification: "experimental_unqualified".into(),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn fixture(width: f64) -> (HexMesh, PlanarOverlapInput) {
        let mesh = HexMesh {
            nodes_m: vec![
                [0., 0., 0.],
                [1., 0., 0.],
                [1., 1., 0.],
                [0., 1., 0.],
                [0., 0., 1.],
                [1., 0., 1.],
                [1., 1., 1.],
                [0., 1., 1.],
            ],
            cells: vec![[0, 1, 2, 3, 4, 5, 6, 7]],
        };
        let a = [0., 0., 1.];
        let b = [width, 0., 1.];
        let c = [width, 1., 1.];
        let d = [0., 1., 1.];
        let input = PlanarOverlapInput {
            faces: vec![[4, 5, 6, 7]],
            source_triangles_m: vec![[a, b, c], [a, c, d]],
            plane_origin_m: [0., 0., 1.],
            plane_u: [1., 0., 0.],
            plane_v: [0., 1., 0.],
            plane_tolerance_m: 1e-9,
            resultant_n: [0., -10., 0.],
            moment_origin_m: [0.; 3],
        };
        (mesh, input)
    }
    #[test]
    fn exact_square_force_and_moment() {
        let (mesh, input) = fixture(1.);
        let result = integrate_planar_overlap(&mesh, &input).unwrap();
        assert!((result.source_area_m2 - 1.).abs() < 1e-12);
        assert!((result.overlap_area_m2 - 1.).abs() < 1e-12);
        assert!((result.mesh_area_m2 - 1.).abs() < 1e-12);
        assert!(result.excess_mesh_area_m2 < 1e-12);
        assert!((result.transferred_force_n[1] + 10.).abs() < 1e-12);
        assert!((result.transferred_moment_nm[0] - 10.).abs() < 1e-12);
        assert!((result.transferred_moment_nm[2] + 5.).abs() < 1e-12);
        assert_eq!(result.qualification, "experimental_unqualified");
    }
    #[test]
    fn source_moment_is_stable_for_translated_patch() {
        let (mut mesh, mut input) = fixture(1.);
        input.source_triangles_m.pop();
        let offset = [
            1_125_899_906_842_624. + 0.25,
            -1_125_899_906_842_624.,
            1_125_899_906_842_624.,
        ];
        for point in &mut mesh.nodes_m {
            for axis in 0..3 {
                point[axis] += offset[axis];
            }
        }
        for tri in &mut input.source_triangles_m {
            for point in tri {
                for axis in 0..3 {
                    point[axis] += offset[axis];
                }
            }
        }
        for (axis, shift) in offset.iter().enumerate() {
            input.plane_origin_m[axis] += shift;
            input.moment_origin_m[axis] += shift;
        }
        let result = integrate_planar_overlap(&mesh, &input).unwrap();
        assert!((result.source_moment_nm[0] - 10.).abs() < 1e-10);
        assert!((result.source_moment_nm[2] + 20. / 3.).abs() < 1e-10);
        assert!((result.transferred_moment_nm[0] - 10.).abs() < 1e-10);
        assert!((result.transferred_moment_nm[2] + 20. / 3.).abs() < 1e-10);
    }
    #[test]
    fn missing_coverage_is_not_renormalized() {
        let (mesh, input) = fixture(2.);
        let result = integrate_planar_overlap(&mesh, &input).unwrap();
        assert!((result.uncovered_fraction - 0.5).abs() < 1e-12);
        assert_eq!(result.source_triangle_coverage.len(), 2);
        assert!((result.source_triangle_coverage[0].source_area_m2 - 1.0).abs() < 1e-12);
        assert!((result.source_triangle_coverage[0].overlap_area_m2 - 0.25).abs() < 1e-12);
        assert!((result.source_triangle_coverage[1].overlap_area_m2 - 0.75).abs() < 1e-12);
        assert!((result.transferred_force_n[1] + 5.).abs() < 1e-12);
        assert!((result.transferred_moment_nm[2] + 2.5).abs() < 1e-12);
    }
    #[test]
    fn excess_target_area_is_reported() {
        let (mesh, input) = fixture(0.5);
        let result = integrate_planar_overlap(&mesh, &input).unwrap();
        assert!((result.mesh_area_m2 - 1.).abs() < 1e-12);
        assert!((result.overlap_area_m2 - 0.5).abs() < 1e-12);
        assert!((result.excess_mesh_area_m2 - 0.5).abs() < 1e-12);
        assert!((result.excess_mesh_fraction - 0.5).abs() < 1e-12);
        assert!((result.face_coverage[0].overlap_area_m2 - 0.5).abs() < 1e-12);
    }
    #[test]
    fn disjoint_patch_reports_all_uncovered() {
        let (mesh, mut input) = fixture(1.);
        for triangle in &mut input.source_triangles_m {
            for p in triangle {
                p[0] += 5.;
            }
        }
        let result = integrate_planar_overlap(&mesh, &input).unwrap();
        assert_eq!(result.uncovered_fraction, 1.);
        assert!((result.excess_mesh_fraction - 1.).abs() < 1e-12);
        assert_eq!(result.face_coverage[0].overlap_area_m2, 0.);
        assert!(result.forces.is_empty());
    }
    #[test]
    fn rotated_plane_preserves_force_and_moment() {
        let (mut mesh, mut input) = fixture(1.);
        let rotate = |p: [f64; 3]| [p[0], p[2], -p[1]];
        for p in &mut mesh.nodes_m {
            *p = rotate(*p);
        }
        for triangle in &mut input.source_triangles_m {
            for p in triangle {
                *p = rotate(*p);
            }
        }
        input.plane_origin_m = rotate(input.plane_origin_m);
        input.plane_u = rotate(input.plane_u);
        input.plane_v = rotate(input.plane_v);
        input.resultant_n = rotate(input.resultant_n);
        let result = integrate_planar_overlap(&mesh, &input).unwrap();
        assert!((result.transferred_force_n[2] - 10.).abs() < 1e-11);
        assert!((result.transferred_moment_nm[0] - 10.).abs() < 1e-11);
        assert!((result.transferred_moment_nm[1] + 5.).abs() < 1e-11);
    }
    #[test]
    fn refuses_bad_plane_and_duplicate_faces() {
        let (mesh, mut input) = fixture(1.);
        input.faces.push(input.faces[0]);
        assert!(integrate_planar_overlap(&mesh, &input).is_err());
        input.faces.pop();
        input.source_triangles_m[0][0][2] += 0.01;
        assert!(integrate_planar_overlap(&mesh, &input).is_err());
        input.source_triangles_m[0][0][2] -= 0.01;
        input.plane_v = input.plane_u;
        assert!(integrate_planar_overlap(&mesh, &input).is_err());
    }
    #[test]
    fn rejects_duplicate_and_overlapping_patches_but_allows_shared_edges() {
        let a = vec![[0., 0.], [1., 0.], [0., 1.]];
        let edge = vec![[1., 0.], [1., 1.], [0., 1.]];
        let partial = vec![[0.1, 0.1], [0.7, 0.1], [0.1, 0.7]];
        assert!(screen_overlaps(&[a.clone(), edge], "OVERLAP").is_ok());
        assert_eq!(
            screen_overlaps(&[a.clone(), a.clone()], "OVERLAP").unwrap_err(),
            "OVERLAP"
        );
        assert_eq!(
            screen_overlaps(&[a, partial], "OVERLAP").unwrap_err(),
            "OVERLAP"
        );
        let (mesh, mut input) = fixture(1.);
        input.source_triangles_m.push(input.source_triangles_m[0]);
        assert_eq!(
            integrate_planar_overlap(&mesh, &input).unwrap_err(),
            "OVERLAP_SOURCE_TRIANGLES"
        );
    }
    #[test]
    fn rejects_overlapping_distinct_mesh_faces() {
        let (mut mesh, mut input) = fixture(1.);
        let second: Vec<_> = mesh
            .nodes_m
            .iter()
            .map(|p| [p[0] + 0.5, p[1], p[2]])
            .collect();
        mesh.nodes_m.extend(second);
        mesh.cells.push([8, 9, 10, 11, 12, 13, 14, 15]);
        input.faces.push([12, 13, 14, 15]);
        assert_eq!(
            integrate_planar_overlap(&mesh, &input).unwrap_err(),
            "OVERLAP_MESH_FACES"
        );
    }
}

/// Floating-point distances from selected mesh nodes to the union of captured
/// planar triangles. This is a diagnostic in the plane, not a CAD certificate.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlanarNodeFootprint {
    pub nodes_checked: usize,
    pub max_distance_m: f64,
    pub worst_node: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlanarNodeDistance {
    pub node: usize,
    pub distance_m: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DetailedPlanarNodeFootprint {
    pub summary: PlanarNodeFootprint,
    pub nodes: Vec<PlanarNodeDistance>,
}

fn point_triangle_distance(p: [f64; 2], tri: [[f64; 2]; 3]) -> Result<f64, String> {
    let signs = [
        orient(tri[0], tri[1], p),
        orient(tri[1], tri[2], p),
        orient(tri[2], tri[0], p),
    ];
    if signs.iter().any(|x| !x.is_finite()) {
        return Err("FOOTPRINT_NUMERIC_INVALID".into());
    }
    if signs.iter().all(|x| *x >= 0.0) || signs.iter().all(|x| *x <= 0.0) {
        return Ok(0.0);
    }
    let mut best = f64::INFINITY;
    for i in 0..3 {
        let a = tri[i];
        let b = tri[(i + 1) % 3];
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let denom = dx * dx + dy * dy;
        if !denom.is_finite() || denom <= 0.0 {
            return Err("FOOTPRINT_TRIANGLE_INVALID".into());
        }
        let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / denom).clamp(0.0, 1.0);
        let distance = (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy);
        if !distance.is_finite() {
            return Err("FOOTPRINT_NUMERIC_INVALID".into());
        }
        best = best.min(distance);
    }
    Ok(best)
}

/// Call only after `integrate_captured_planar_overlap` validates the same inputs.
/// Bounds computation and rejects malformed source, mesh, and non-planar points;
/// it does not authenticate the face map or prove node-to-CAD correspondence.
pub fn captured_planar_node_footprint(
    mesh: &HexMesh,
    source_3mf: &[u8],
    request: &CapturedPlanarRequest,
) -> Result<PlanarNodeFootprint, String> {
    Ok(captured_planar_node_distances(mesh, source_3mf, request)?.summary)
}

/// Per-node planar distances, computed under the same bounded research checks.
pub fn captured_planar_node_distances(
    mesh: &HexMesh,
    source_3mf: &[u8],
    request: &CapturedPlanarRequest,
) -> Result<DetailedPlanarNodeFootprint, String> {
    if format!("{:x}", Sha256::digest(source_3mf)) != request.expected_surface_sha256 {
        return Err("CAPTURED_SURFACE_DIGEST_MISMATCH".into());
    }
    if !request.plane_tolerance_m.is_finite()
        || !(1e-12..=1e-3).contains(&request.plane_tolerance_m)
        || request
            .plane_origin_m
            .iter()
            .chain(&request.plane_u)
            .chain(&request.plane_v)
            .any(|v| !v.is_finite())
        || (dot(request.plane_u, request.plane_u) - 1.0).abs() > 1e-10
        || (dot(request.plane_v, request.plane_v) - 1.0).abs() > 1e-10
        || dot(request.plane_u, request.plane_v).abs() > 1e-10
    {
        return Err("FOOTPRINT_INPUT_INVALID".into());
    }
    let surface = crate::geometry::inspect_3mf(
        source_3mf,
        request.source_object_id,
        request.surface_weld_tolerance_m,
    )?;
    let selected = connected_tagged_triangles(&surface, request.source_face_index)?;
    let nodes: std::collections::BTreeSet<_> =
        request.mesh_faces.iter().flatten().copied().collect();
    if nodes.is_empty()
        || selected.is_empty()
        || nodes
            .len()
            .checked_mul(selected.len())
            .is_none_or(|n| n > 25_000_000)
    {
        return Err("FOOTPRINT_LIMIT".into());
    }
    let input = PlanarOverlapInput {
        faces: Vec::new(),
        source_triangles_m: Vec::new(),
        plane_origin_m: request.plane_origin_m,
        plane_u: request.plane_u,
        plane_v: request.plane_v,
        plane_tolerance_m: request.plane_tolerance_m,
        resultant_n: [0.; 3],
        moment_origin_m: [0.; 3],
    };
    let normal = cross(input.plane_u, input.plane_v);
    let mut triangles = Vec::with_capacity(selected.len());
    for tri in selected {
        let p = [
            project(surface.points_m[tri.vertices[0]], &input, normal)?,
            project(surface.points_m[tri.vertices[1]], &input, normal)?,
            project(surface.points_m[tri.vertices[2]], &input, normal)?,
        ];
        let twice_area = orient(p[0], p[1], p[2]);
        if !twice_area.is_finite() || twice_area.abs() <= 2e-28 {
            return Err("FOOTPRINT_TRIANGLE_INVALID".into());
        }
        triangles.push(p);
    }
    let mut max_distance = 0.0_f64;
    let mut worst = *nodes.first().ok_or("FOOTPRINT_LIMIT")?;
    let mut distances = Vec::with_capacity(nodes.len());
    for &node in &nodes {
        let p = project(
            *mesh.nodes_m.get(node).ok_or("FOOTPRINT_NODE_INVALID")?,
            &input,
            normal,
        )?;
        let mut best = f64::INFINITY;
        for &tri in &triangles {
            best = best.min(point_triangle_distance(p, tri)?);
            if best == 0.0 {
                break;
            }
        }
        distances.push(PlanarNodeDistance {
            node,
            distance_m: best,
        });
        if best > max_distance {
            max_distance = best;
            worst = node;
        }
    }
    Ok(DetailedPlanarNodeFootprint {
        summary: PlanarNodeFootprint {
            nodes_checked: nodes.len(),
            max_distance_m: max_distance,
            worst_node: worst,
        },
        nodes: distances,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod footprint_tests {
    use super::point_triangle_distance;
    #[test]
    fn triangle_distances_inside_edge_and_outside() {
        let tri = [[0., 0.], [1., 0.], [0., 1.]];
        assert_eq!(point_triangle_distance([0.2, 0.2], tri).unwrap(), 0.0);
        assert_eq!(point_triangle_distance([0.5, 0.5], tri).unwrap(), 0.0);
        assert!((point_triangle_distance([1., 1.], tri).unwrap() - 0.5_f64.sqrt()).abs() < 1e-14);
        assert!((point_triangle_distance([-0.1, 0.2], tri).unwrap() - 0.1).abs() < 1e-14);
    }
}
