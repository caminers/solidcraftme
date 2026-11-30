//! Experimental centre-classified structured meshing for geometry studies.
//! This is not a qualified geometry-to-analysis adapter: cells approximate the
//! surface and the inspector does not yet establish self-intersection freedom.
use crate::{fem::HexMesh, geometry::SurfaceInspection};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Upper bound on ray/triangle tests for a single research voxelization.
/// Each grid centre is tested against every triangle in four directions.
const MAX_VOXEL_RAY_TRIANGLE_TESTS: usize = 20_000_000;
const CLASSIFICATION_DIRECTIONS: usize = 4;
// Indexed meshes remain research-only; the smaller exhaustive route retains
// the original map-solver limits. Both paths have independent work caps.
const INDEXED_MAX_CELLS: usize = 12_000;
const INDEXED_MAX_NODES: usize = 20_000;

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExperimentalVoxelMesh {
    pub mesh: HexMesh,
    pub spacing_m: [f64; 3],
    pub grid_dimensions: [usize; 3],
    pub occupied_volume_m3: f64,
    pub surface_volume_m3: f64,
    pub relative_volume_difference: f64,
    pub self_intersections_checked: bool,
    /// No surface-distance, feature-preservation or boundary-transfer gate was performed.
    pub analysis_ready: bool,
}
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
/// Cast from a point in a generic direction. An intersection near a triangle
/// edge/vertex is ambiguous and causes a retry with another direction.
fn parity_candidates(
    s: &SurfaceInspection,
    p: [f64; 3],
    direction: [f64; 3],
    candidates: impl IntoIterator<Item = usize>,
) -> Option<bool> {
    let mut count = 0usize;
    for index in candidates {
        let tri = &s.triangles[index];
        let a = s.points_m[tri.vertices[0]];
        let b = s.points_m[tri.vertices[1]];
        let c = s.points_m[tri.vertices[2]];
        let e1 = sub(b, a);
        let e2 = sub(c, a);
        let h = cross(direction, e2);
        let det = dot(e1, h);
        let scale = dot(e1, e1).sqrt() * dot(e2, e2).sqrt();
        if scale == 0.0 || det.abs() <= 1e-13 * scale {
            continue;
        }
        let inv = 1.0 / det;
        let offset = sub(p, a);
        let u = inv * dot(offset, h);
        if !(-1e-10..=1.0 + 1e-10).contains(&u) {
            continue;
        }
        let q = cross(offset, e1);
        let v = inv * dot(direction, q);
        if v < -1e-10 || u + v > 1.0 + 1e-10 {
            continue;
        }
        let distance = inv * dot(e2, q);
        // A cell centre on or indistinguishably close to the surface has no
        // well-defined inside/outside classification. Never silently assign it.
        if distance.abs() <= s.weld_tolerance_m * 4.0 {
            return None;
        }
        if distance < 0.0 {
            continue;
        }
        if u <= 1e-10 || v <= 1e-10 || 1.0 - u - v <= 1e-10 {
            return None;
        }
        count += 1;
    }
    Some(count % 2 == 1)
}
fn inside(
    s: &SurfaceInspection,
    p: [f64; 3],
    mut index: Option<&mut crate::voxel_index::Index>,
) -> Result<bool, String> {
    let dirs = crate::voxel_index::DIRECTIONS;
    let mut answer = None;
    for (i, d) in dirs.into_iter().enumerate() {
        let value = if let Some(ref mut spatial) = index {
            parity_candidates(s, p, d, spatial.candidates(i, p)?)
        } else {
            parity_candidates(s, p, d, 0..s.triangles.len())
        };
        if let Some(value) = value {
            if answer.is_some_and(|a| a != value) {
                return Err("VOXEL_CLASSIFICATION_INCONSISTENT".into());
            }
            answer = Some(value);
        }
    }
    answer.ok_or("VOXEL_CLASSIFICATION_AMBIGUOUS".into())
}
/// Bounded exhaustive cross-check on explicit points inside the surface bounds.
/// This compares the existing floating predicate, not exact geometry or a proof.
pub fn audit_indexed_ray_points(
    s: &SurfaceInspection,
    points: &[[f64; 3]],
) -> Result<serde_json::Value, String> {
    if points.is_empty()
        || points.len() > 512
        || points
            .len()
            .checked_mul(s.triangles.len())
            .and_then(|n| n.checked_mul(CLASSIFICATION_DIRECTIONS))
            .is_none_or(|v| v > MAX_VOXEL_RAY_TRIANGLE_TESTS)
    {
        return Err("VOXEL_AUDIT_WORK_LIMIT".into());
    }
    if points.iter().any(|p| {
        (0..3).any(|i| !p[i].is_finite() || p[i] < s.bounds_min_m[i] || p[i] > s.bounds_max_m[i])
    }) {
        return Err("VOXEL_AUDIT_POINT_INVALID".into());
    }
    let mut index = crate::voxel_index::Index::new(s)?;
    let mut missed = 0usize;
    let mut mismatches = 0usize;
    let mut relevant = 0usize;
    let mut ambiguous = 0usize;
    let mut classifications = Vec::with_capacity(points.len());
    for point in points {
        let mut answer = None;
        let mut inconsistent = false;
        for (direction_id, direction) in crate::voxel_index::DIRECTIONS.into_iter().enumerate() {
            let selected = index.candidates(direction_id, *point)?;
            let mut marked = vec![false; s.triangles.len()];
            for &i in &selected {
                marked[i] = true;
            }
            let mut parity = false;
            let mut is_ambiguous = false;
            for (i, selected) in marked.iter().enumerate() {
                match parity_candidates(s, *point, direction, std::iter::once(i)) {
                    None => {
                        is_ambiguous = true;
                        relevant += 1;
                        if !selected {
                            missed += 1;
                        }
                    }
                    Some(true) => {
                        parity = !parity;
                        relevant += 1;
                        if !selected {
                            missed += 1;
                        }
                    }
                    Some(false) => {}
                }
            }
            let expected = if is_ambiguous {
                ambiguous += 1;
                None
            } else {
                Some(parity)
            };
            if expected != parity_candidates(s, *point, direction, selected) {
                mismatches += 1;
            }
            if let Some(value) = expected {
                if answer.is_some_and(|prior| prior != value) {
                    inconsistent = true;
                }
                answer = Some(value);
            }
        }
        classifications.push(if inconsistent {
            "inconsistent"
        } else if answer == Some(true) {
            "inside"
        } else if answer == Some(false) {
            "outside"
        } else {
            "ambiguous"
        });
    }
    Ok(
        serde_json::json!({"classifications":classifications,"points":points.len(),"directions":CLASSIFICATION_DIRECTIONS,"relevant_triangles":relevant,"missed_relevant_triangles":missed,"ray_classification_mismatches":mismatches,"ambiguous_rays":ambiguous,"indexed_work":index.work,"candidate_triangle_tests":index.candidate_tests,"conservative_bound_proven":false,"analysis_ready":false,"qualification":"research_only_unqualified"}),
    )
}

/// Experimental approximation of the closed triangulated object. The caller
/// must not present this as an accepted mesh or publish analysis based on it.
pub fn voxelize_experimental(
    s: &SurfaceInspection,
    requested_max_spacing_m: f64,
) -> Result<ExperimentalVoxelMesh, String> {
    voxelize_internal(s, requested_max_spacing_m, false, None).map(|v| v.0)
}

/// Separate research route using heuristic projected boxes, without an exact
/// guarantee that every floating-point ray predicate candidate is retained.
pub fn voxelize_experimental_indexed(
    s: &SurfaceInspection,
    requested_max_spacing_m: f64,
) -> Result<(ExperimentalVoxelMesh, IndexedVoxelDiagnostics), String> {
    let (mesh, diagnostics) = voxelize_internal(s, requested_max_spacing_m, true, None)?;
    Ok((mesh, diagnostics.ok_or("VOXEL_INDEX_INVALID")?))
}
/// Indexed research grid with explicit counts; spacing is never coarser than requested.
pub fn voxelize_experimental_indexed_with_dimensions(
    s: &SurfaceInspection,
    requested_max_spacing_m: f64,
    dimensions: [usize; 3],
) -> Result<(ExperimentalVoxelMesh, IndexedVoxelDiagnostics), String> {
    let (mesh, diagnostics) =
        voxelize_internal(s, requested_max_spacing_m, true, Some(dimensions))?;
    Ok((mesh, diagnostics.ok_or("VOXEL_INDEX_INVALID")?))
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct IndexedVoxelDiagnostics {
    pub method: String,
    pub work: usize,
    pub work_limit: usize,
    pub candidate_triangle_tests: usize,
    pub conservative_bound_proven: bool,
    pub analysis_ready: bool,
}
fn voxelize_internal(
    s: &SurfaceInspection,
    requested_max_spacing_m: f64,
    indexed: bool,
    requested_dimensions: Option<[usize; 3]>,
) -> Result<(ExperimentalVoxelMesh, Option<IndexedVoxelDiagnostics>), String> {
    if !requested_max_spacing_m.is_finite() || !(1e-6..=1.0).contains(&requested_max_spacing_m) {
        return Err("VOXEL_SPACING_INVALID".into());
    }
    if s.points_m.is_empty()
        || s.triangles.is_empty()
        || !s.signed_volume_m3.is_finite()
        || s.signed_volume_m3 <= 0.0
    {
        return Err("VOXEL_SURFACE_INVALID".into());
    }
    if s.triangles
        .iter()
        .any(|t| t.vertices.iter().any(|n| *n >= s.points_m.len()))
    {
        return Err("VOXEL_SURFACE_INVALID".into());
    }
    let mut dimensions = [0usize; 3];
    let mut spacing = [0.0; 3];
    for i in 0..3 {
        let length = s.bounds_max_m[i] - s.bounds_min_m[i];
        if !length.is_finite() || length <= 0.0 {
            return Err("VOXEL_BOUNDS_INVALID".into());
        }
        let minimum = (length / requested_max_spacing_m).ceil() as usize;
        dimensions[i] = requested_dimensions.map_or(minimum, |v| v[i]);
        if dimensions[i] < minimum {
            return Err("VOXEL_GRID_TOO_COARSE".into());
        }
        if dimensions[i] == 0 || dimensions[i] > 200 {
            return Err("VOXEL_GRID_LIMIT".into());
        }
        spacing[i] = length / dimensions[i] as f64;
    }
    let [nx, ny, nz] = dimensions;
    let grid_cells = nx
        .checked_mul(ny)
        .and_then(|v| v.checked_mul(nz))
        .ok_or("VOXEL_GRID_LIMIT")?;
    if grid_cells > 200_000 {
        return Err("VOXEL_GRID_LIMIT".into());
    }
    if !indexed
        && grid_cells
            .checked_mul(s.triangles.len())
            .and_then(|n| n.checked_mul(CLASSIFICATION_DIRECTIONS))
            .is_none_or(|n| n > MAX_VOXEL_RAY_TRIANGLE_TESTS)
    {
        return Err("VOXEL_CLASSIFICATION_WORK_LIMIT".into());
    }
    let mut spatial = if indexed {
        Some(crate::voxel_index::Index::new(s)?)
    } else {
        None
    };
    let (cell_limit, node_limit) = if indexed {
        (INDEXED_MAX_CELLS, INDEXED_MAX_NODES)
    } else {
        (4000, 5000)
    };
    let mut nodes = Vec::<[f64; 3]>::new();
    let mut node_ids = BTreeMap::<(usize, usize, usize), usize>::new();
    let mut cells = Vec::<[usize; 8]>::new();
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let p = [
                    s.bounds_min_m[0] + (i as f64 + 0.5) * spacing[0],
                    s.bounds_min_m[1] + (j as f64 + 0.5) * spacing[1],
                    s.bounds_min_m[2] + (k as f64 + 0.5) * spacing[2],
                ];
                if !inside(s, p, spatial.as_mut())? {
                    continue;
                }
                if cells.len() >= cell_limit {
                    return Err("VOXEL_CELL_LIMIT".into());
                }
                let corners = [
                    (i, j, k),
                    (i + 1, j, k),
                    (i + 1, j + 1, k),
                    (i, j + 1, k),
                    (i, j, k + 1),
                    (i + 1, j, k + 1),
                    (i + 1, j + 1, k + 1),
                    (i, j + 1, k + 1),
                ];
                let mut cell = [0usize; 8];
                for (v, key) in corners.into_iter().enumerate() {
                    let id = if let Some(&id) = node_ids.get(&key) {
                        id
                    } else {
                        if nodes.len() >= node_limit {
                            return Err("VOXEL_EMPTY_OR_NODE_LIMIT".into());
                        }
                        let id = nodes.len();
                        nodes.push([
                            s.bounds_min_m[0] + key.0 as f64 * spacing[0],
                            s.bounds_min_m[1] + key.1 as f64 * spacing[1],
                            s.bounds_min_m[2] + key.2 as f64 * spacing[2],
                        ]);
                        node_ids.insert(key, id);
                        id
                    };
                    cell[v] = id;
                }
                cells.push(cell);
            }
        }
    }
    if cells.is_empty() {
        return Err("VOXEL_EMPTY_OR_NODE_LIMIT".into());
    }
    let volume = cells.len() as f64 * spacing[0] * spacing[1] * spacing[2];
    let diagnostics = spatial.map(|v| IndexedVoxelDiagnostics {
        method: "projected_boxes_heuristic_v1".into(),
        work: v.work,
        work_limit: crate::voxel_index::MAX_WORK,
        candidate_triangle_tests: v.candidate_tests,
        conservative_bound_proven: false,
        analysis_ready: false,
    });
    Ok((
        ExperimentalVoxelMesh {
            mesh: HexMesh {
                nodes_m: nodes,
                cells,
            },
            spacing_m: spacing,
            grid_dimensions: dimensions,
            occupied_volume_m3: volume,
            surface_volume_m3: s.signed_volume_m3,
            relative_volume_difference: (volume / s.signed_volume_m3 - 1.0).abs(),
            self_intersections_checked: s.self_intersections_checked,
            analysis_ready: false,
        },
        diagnostics,
    ))
}

/// Explicit report for mapping one planar tagged patch to exposed voxel faces.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExperimentalRegionTransfer {
    pub face_index: u64,
    pub voxel_faces: Vec<[usize; 4]>,
    pub source_area_m2: f64,
    pub transferred_area_m2: f64,
    pub relative_area_difference: f64,
    pub analysis_ready: bool,
}
const HEX_FACES: [[usize; 4]; 6] = [
    [0, 1, 2, 3],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];
fn project(p: [f64; 3], axis: usize) -> [f64; 2] {
    [p[(axis + 1) % 3], p[(axis + 2) % 3]]
}
fn cross2(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn in_triangle(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2], eps: f64) -> bool {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ac = [c[0] - a[0], c[1] - a[1]];
    let ap = [p[0] - a[0], p[1] - a[1]];
    let determinant = cross2(ab, ac);
    if determinant.abs() <= eps * eps {
        return false;
    }
    let u = cross2(ap, ac) / determinant;
    let v = cross2(ab, ap) / determinant;
    u >= -eps && v >= -eps && u + v <= 1.0 + eps
}
/// Whether a segment intersects the *interior* of an axis-aligned rectangle.
/// Boundary-only contact is allowed; an edge running through a cell rejects it.
fn enters_rectangle(a: [f64; 2], b: [f64; 2], min: [f64; 2], max: [f64; 2], eps: f64) -> bool {
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for i in 0..2 {
        let lower = min[i] + eps;
        let upper = max[i] - eps;
        if lower >= upper {
            return true;
        }
        let delta = b[i] - a[i];
        if delta.abs() < 1e-30 {
            if a[i] <= lower || a[i] >= upper {
                return false;
            }
        } else {
            let t1 = (lower - a[i]) / delta;
            let t2 = (upper - a[i]) / delta;
            lo = lo.max(t1.min(t2));
            hi = hi.min(t1.max(t2));
            if lo >= hi {
                return false;
            }
        }
    }
    true
}
/// Map fully covered axis-aligned voxel faces to a source patch; reject area
/// loss above the caller's tolerance. This is still experimental because global
/// geometry, self-intersection, and mesh-refinement qualifications are pending.
#[allow(clippy::needless_range_loop)]
pub fn map_planar_region_experimental(
    surface: &SurfaceInspection,
    region: &crate::geometry::PlanarRegion,
    voxels: &ExperimentalVoxelMesh,
    max_relative_area_difference: f64,
) -> Result<ExperimentalRegionTransfer, String> {
    if region.object_id != surface.object_id
        || !max_relative_area_difference.is_finite()
        || !(0.0..=1.0).contains(&max_relative_area_difference)
        || !region.area_m2.is_finite()
        || region.area_m2 <= 0.0
        || !region.max_plane_deviation_m.is_finite()
        || region.max_plane_deviation_m < 0.0
        || region
            .centroid_m
            .iter()
            .chain(&region.normal)
            .any(|x| !x.is_finite())
        || !surface.weld_tolerance_m.is_finite()
        || surface.weld_tolerance_m <= 0.0
    {
        return Err("TRANSFER_INPUT_INVALID".into());
    }
    let axis = (0..3)
        .max_by(|a, b| region.normal[*a].abs().total_cmp(&region.normal[*b].abs()))
        .ok_or("TRANSFER_NORMAL_INVALID")?;
    if (region.normal[axis].abs() - 1.0).abs() > 1e-8
        || (0..3).any(|i| i != axis && region.normal[i].abs() > 1e-8)
    {
        return Err("TRANSFER_NON_AXIS_ALIGNED_UNSUPPORTED".into());
    }
    let mut edge_counts = BTreeMap::<(usize, usize), usize>::new();
    let mut region_indices = BTreeSet::new();
    for &ti in &region.triangle_indices {
        let tri = surface.triangles.get(ti).ok_or("TRANSFER_REGION_INVALID")?;
        if tri.face_index != region.face_index
            || !region_indices.insert(ti)
            || tri.vertices.iter().any(|&v| {
                surface
                    .points_m
                    .get(v)
                    .is_none_or(|p| p.iter().any(|x| !x.is_finite()))
            })
        {
            return Err("TRANSFER_REGION_INVALID".into());
        }
        let [a, b, c] = tri.vertices;
        for (x, y) in [(a, b), (b, c), (c, a)] {
            *edge_counts.entry((x.min(y), x.max(y))).or_default() += 1;
        }
    }
    if surface.triangles.iter().enumerate().any(|(i, triangle)| {
        triangle.face_index == region.face_index && !region_indices.contains(&i)
    }) {
        return Err("TRANSFER_REGION_INCOMPLETE".into());
    }
    // Region metadata is supplied separately from the triangles. Recompute its
    // geometric properties so a changed area, centroid or normal cannot steer
    // the screening calculation. This does not authenticate the CAD face area.
    let measured = crate::geometry::inspect_planar_region(
        surface,
        region.face_index,
        region.area_m2,
        1.0,
        region.max_plane_deviation_m.max(surface.weld_tolerance_m),
    )
    .map_err(|_| "TRANSFER_REGION_INVALID")?;
    if measured.triangle_indices != region.triangle_indices
        || measured.area_m2 != region.area_m2
        || measured.centroid_m != region.centroid_m
        || measured.normal != region.normal
        || measured.max_plane_deviation_m != region.max_plane_deviation_m
    {
        return Err("TRANSFER_REGION_METADATA_MISMATCH".into());
    }
    let boundary: Vec<_> = edge_counts
        .iter()
        .filter(|(_, count)| **count == 1)
        .map(|(&(a, b), _)| {
            (
                project(surface.points_m[a], axis),
                project(surface.points_m[b], axis),
            )
        })
        .collect();
    if boundary.is_empty() {
        return Err("TRANSFER_REGION_BOUNDARY_MISSING".into());
    }
    let mut faces = BTreeMap::<[usize; 4], (usize, [usize; 4])>::new();
    for cell in &voxels.mesh.cells {
        if cell.iter().any(|&i| {
            voxels
                .mesh
                .nodes_m
                .get(i)
                .is_none_or(|p| p.iter().any(|x| !x.is_finite()))
        }) {
            return Err("TRANSFER_MESH_INVALID".into());
        }
        for f in HEX_FACES {
            let face = f.map(|i| cell[i]);
            let mut key = face;
            key.sort_unstable();
            let entry = faces.entry(key).or_insert((0, face));
            entry.0 += 1;
        }
    }
    let mut selected = Vec::new();
    let mut area = 0.0;
    let plane = region.centroid_m[axis];
    let eps = surface.weld_tolerance_m.max(1e-12);
    for (count, face) in faces.values() {
        if *count != 1 {
            continue;
        }
        let xyz = face.map(|i| voxels.mesh.nodes_m[i]);
        if xyz.iter().any(|p| (p[axis] - plane).abs() > eps) {
            continue;
        }
        let pts = xyz.map(|p| project(p, axis));
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for p in pts {
            for i in 0..2 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
        if boundary
            .iter()
            .any(|(a, b)| enters_rectangle(*a, *b, min, max, eps))
        {
            continue;
        }
        let center = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
        let checks = [pts[0], pts[1], pts[2], pts[3], center];
        let covered = checks.iter().all(|p| {
            region.triangle_indices.iter().any(|i| {
                let t = &surface.triangles[*i];
                in_triangle(
                    *p,
                    project(surface.points_m[t.vertices[0]], axis),
                    project(surface.points_m[t.vertices[1]], axis),
                    project(surface.points_m[t.vertices[2]], axis),
                    1e-9,
                )
            })
        });
        if !covered {
            continue;
        }
        let face_area = (max[0] - min[0]) * (max[1] - min[1]);
        if !face_area.is_finite() || face_area <= 0.0 {
            return Err("TRANSFER_FACE_DEGENERATE".into());
        }
        area += face_area;
        selected.push(*face);
    }
    if selected.is_empty() {
        return Err("TRANSFER_EMPTY".into());
    }
    let relative = (area / region.area_m2 - 1.0).abs();
    if !relative.is_finite() || relative > max_relative_area_difference {
        return Err(format!("TRANSFER_AREA_MISMATCH: {relative}"));
    }
    Ok(ExperimentalRegionTransfer {
        face_index: region.face_index,
        voxel_faces: selected,
        source_area_m2: region.area_m2,
        transferred_area_m2: area,
        relative_area_difference: relative,
        analysis_ready: false,
    })
}
