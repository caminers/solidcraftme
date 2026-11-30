//! Exact-coordinate partition inspection for complete rectilinear Hex8 grids.
//!
//! This checks only the parsed mesh. It does not compare a CAD source, establish
//! suitable boundary conditions, assess floating-point conditioning, or admit analysis.
use crate::{fem::HexMesh, geometry::inspect_3mf};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const CUBOID_TESSELLATION_PARTITION: &str = "six_rectangles_with_two_diagonal_triangles_each";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RectilinearPartition {
    pub grid_cells: [usize; 3],
    pub bounds_min_m: [f64; 3],
    pub bounds_max_m: [f64; 3],
    pub nodes: usize,
    pub cells: usize,
    pub status: String,
    pub analysis_ready: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RectilinearSurfaceMatch {
    pub source_surface_sha256: String,
    pub object_id: u64,
    pub grid: RectilinearPartition,
    pub status: String,
    /// Classification of the parsed triangle set, not of its source CAD.
    pub tessellation_partition: String,
    pub analysis_ready: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RectilinearTaggedFaces {
    pub source_surface_sha256: String,
    pub object_id: u64,
    pub face_index: u64,
    pub axis: usize,
    pub positive_side: bool,
    pub mesh_faces: Vec<[usize; 4]>,
    pub analysis_ready: bool,
}

/// Generate a complete rectilinear research mesh of a captured cuboid.
/// The captured tessellation is checked after meshing; exact CAD fidelity and
/// physical applicability are not established by this function.
pub fn generate_cuboid(
    surface_bytes: &[u8],
    object_id: u64,
    divisions: [usize; 3],
) -> Result<HexMesh, String> {
    if divisions.contains(&0) {
        return Err("RECTILINEAR_DIVISIONS_INVALID".into());
    }
    let cells = divisions
        .into_iter()
        .try_fold(1usize, |a, b| a.checked_mul(b))
        .ok_or("RECTILINEAR_GRID_LIMIT")?;
    let counts = divisions
        .map(|n| n.checked_add(1).ok_or("RECTILINEAR_GRID_LIMIT"))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    let nodes = counts
        .iter()
        .try_fold(1usize, |a, b| a.checked_mul(*b))
        .ok_or("RECTILINEAR_GRID_LIMIT")?;
    if cells > 120_000 || nodes > 135_000 {
        return Err("RECTILINEAR_GRID_LIMIT".into());
    }
    let fractions: [Vec<f64>; 3] = std::array::from_fn(|axis| {
        (0..=divisions[axis])
            .map(|i| i as f64 / divisions[axis] as f64)
            .collect()
    });
    generate_cuboid_with_fractions(surface_bytes, object_id, &fractions)
}

/// Generate a nonuniform Cartesian mesh from explicit normalized planes.
/// This is a research geometry operation; it does not admit analysis.
pub fn generate_cuboid_with_fractions(
    surface_bytes: &[u8],
    object_id: u64,
    fractions: &[Vec<f64>; 3],
) -> Result<HexMesh, String> {
    let mut divisions = [0usize; 3];
    for axis in 0..3 {
        let f = &fractions[axis];
        if f.len() < 2
            || f.len() > 120_001
            || f.first() != Some(&0.0)
            || f.last() != Some(&1.0)
            || f.iter().any(|x| !x.is_finite() || *x < 0.0 || *x > 1.0)
            || f.windows(2).any(|w| w[0] >= w[1])
        {
            return Err("RECTILINEAR_FRACTIONS_INVALID".into());
        }
        divisions[axis] = f.len() - 1;
    }
    let cells = divisions
        .into_iter()
        .try_fold(1usize, |a, b| a.checked_mul(b))
        .ok_or("RECTILINEAR_GRID_LIMIT")?;
    let counts = divisions
        .map(|n| n.checked_add(1).ok_or("RECTILINEAR_GRID_LIMIT"))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    let nodes = counts
        .iter()
        .try_fold(1usize, |a, b| a.checked_mul(*b))
        .ok_or("RECTILINEAR_GRID_LIMIT")?;
    if cells > 120_000 || nodes > 135_000 {
        return Err("RECTILINEAR_GRID_LIMIT".into());
    }
    let surface = inspect_3mf(surface_bytes, object_id, 1e-9)?;
    let mut axes: [Vec<f64>; 3] = std::array::from_fn(|_| Vec::new());
    for axis in 0..3 {
        let lo = surface.bounds_min_m[axis];
        let hi = surface.bounds_max_m[axis];
        let span = hi - lo;
        if !span.is_finite() || span <= 0.0 {
            return Err("RECTILINEAR_BOUNDS_INVALID".into());
        }
        for (i, fraction) in fractions[axis].iter().enumerate() {
            let value = if i == 0 {
                lo
            } else if i == divisions[axis] {
                hi
            } else {
                lo + span * fraction
            };
            if !value.is_finite() || axes[axis].last().is_some_and(|last| *last >= value) {
                return Err("RECTILINEAR_GRID_PRECISION".into());
            }
            axes[axis].push(value);
        }
    }
    let mut points = Vec::with_capacity(nodes);
    for &z in &axes[2] {
        for &y in &axes[1] {
            for &x in &axes[0] {
                points.push([x, y, z]);
            }
        }
    }
    let index = |x: usize, y: usize, z: usize| (z * counts[1] + y) * counts[0] + x;
    let mut elements = Vec::with_capacity(cells);
    for z in 0..divisions[2] {
        for y in 0..divisions[1] {
            for x in 0..divisions[0] {
                elements.push([
                    index(x, y, z),
                    index(x + 1, y, z),
                    index(x + 1, y + 1, z),
                    index(x, y + 1, z),
                    index(x, y, z + 1),
                    index(x + 1, y, z + 1),
                    index(x + 1, y + 1, z + 1),
                    index(x, y + 1, z + 1),
                ]);
            }
        }
    }
    let mesh = HexMesh {
        nodes_m: points,
        cells: elements,
    };
    match_cuboid_surface(&mesh, surface_bytes, object_id)?;
    Ok(mesh)
}

/// Derive exterior quads for a single complete tagged cuboid face. This uses
/// captured tessellation identity only; it does not qualify CAD face identity.
pub fn tagged_boundary(
    mesh: &HexMesh,
    surface_bytes: &[u8],
    object_id: u64,
    face_index: u64,
) -> Result<RectilinearTaggedFaces, String> {
    let matched = match_cuboid_surface(mesh, surface_bytes, object_id)?;
    let surface = inspect_3mf(surface_bytes, object_id, 1e-9)?;
    let triangles: Vec<_> = surface
        .triangles
        .iter()
        .filter(|t| t.face_index == face_index)
        .collect();
    if triangles.len() != 2 {
        return Err("RECTILINEAR_TAG_NOT_SINGLE_COMPLETE_FACE".into());
    }
    let mut sides = Vec::new();
    for axis in 0..3 {
        for positive in [false, true] {
            let plane = if positive {
                matched.grid.bounds_max_m[axis]
            } else {
                matched.grid.bounds_min_m[axis]
            };
            if triangles.iter().all(|t| {
                t.vertices
                    .iter()
                    .all(|i| surface.points_m[*i][axis] == plane)
            }) {
                sides.push((axis, positive, plane));
            }
        }
    }
    if sides.len() != 1 {
        return Err("RECTILINEAR_TAG_NOT_SINGLE_COMPLETE_FACE".into());
    }
    let (axis, positive_side, plane) = sides[0];
    const FACES: [[usize; 4]; 6] = [
        [3, 0, 4, 7],
        [1, 2, 6, 5],
        [0, 1, 5, 4],
        [2, 3, 7, 6],
        [0, 3, 2, 1],
        [4, 5, 6, 7],
    ];
    let order = FACES[axis * 2 + usize::from(positive_side)];
    let mesh_faces: Vec<_> = mesh
        .cells
        .iter()
        .map(|cell| order.map(|i| cell[i]))
        .filter(|face| face.iter().all(|i| mesh.nodes_m[*i][axis] == plane))
        .collect();
    if mesh_faces.is_empty() {
        return Err("RECTILINEAR_BOUNDARY_EMPTY".into());
    }
    Ok(RectilinearTaggedFaces {
        source_surface_sha256: matched.source_surface_sha256,
        object_id,
        face_index,
        axis,
        positive_side,
        mesh_faces,
        analysis_ready: false,
    })
}

/// Recognize a cuboid captured tessellation with two triangles per face and
/// compare its parsed coordinates exactly to a complete rectilinear grid.
/// This does not establish correspondence to the underlying CAD or its tags.
pub fn match_cuboid_surface(
    mesh: &HexMesh,
    surface_bytes: &[u8],
    object_id: u64,
) -> Result<RectilinearSurfaceMatch, String> {
    let grid = inspect(mesh)?;
    let surface = inspect_3mf(surface_bytes, object_id, 1e-9)?;
    if surface.max_weld_displacement_m != 0.0
        || surface.points_m.len() != 8
        || surface.triangles.len() != 12
    {
        return Err("RECTILINEAR_SURFACE_UNSUPPORTED".into());
    }
    let mut masks = Vec::with_capacity(8);
    let mut unique = BTreeSet::new();
    for point in &surface.points_m {
        let mut mask = 0usize;
        for (axis, value) in point.iter().enumerate() {
            if *value == grid.bounds_max_m[axis] {
                mask |= 1 << axis;
            } else if *value != grid.bounds_min_m[axis] {
                return Err("RECTILINEAR_SURFACE_BOUNDS_MISMATCH".into());
            }
        }
        if !unique.insert(mask) {
            return Err("RECTILINEAR_SURFACE_DUPLICATE_CORNER".into());
        }
        masks.push(mask);
    }
    let mut faces: [Vec<[usize; 3]>; 6] = std::array::from_fn(|_| Vec::new());
    for triangle in &surface.triangles {
        let vertices = triangle.vertices.map(|i| masks[i]);
        let mut face = None;
        for axis in 0..3 {
            let bit = 1 << axis;
            if vertices.iter().all(|v| v & bit == 0) {
                face = Some(axis * 2);
            }
            if vertices.iter().all(|v| v & bit != 0) {
                face = Some(axis * 2 + 1);
            }
        }
        let side = face.ok_or("RECTILINEAR_SURFACE_TRIANGLE_INVALID")?;
        faces[side].push(vertices);
    }
    for (side, triangles) in faces.iter().enumerate() {
        if triangles.len() != 2 {
            return Err("RECTILINEAR_SURFACE_FACE_INVALID".into());
        }
        let a: BTreeSet<_> = triangles[0].into_iter().collect();
        let b: BTreeSet<_> = triangles[1].into_iter().collect();
        let shared: Vec<_> = a.intersection(&b).copied().collect();
        let changing_axes = 7 ^ (1 << (side / 2));
        if a.len() != 3
            || b.len() != 3
            || a.union(&b).count() != 4
            || shared.len() != 2
            || shared[0] ^ shared[1] != changing_axes
        {
            return Err("RECTILINEAR_SURFACE_FACE_INVALID".into());
        }
    }
    Ok(RectilinearSurfaceMatch {
        source_surface_sha256: gendesign_contracts::digest(surface_bytes),
        object_id,
        grid,
        status: "parsed_cuboid_tessellation_matches_rectilinear_mesh".into(),
        tessellation_partition: CUBOID_TESSELLATION_PARTITION.into(),
        analysis_ready: false,
    })
}

/// Check a complete nonuniform Cartesian product grid using exact comparisons of
/// finite parsed f64 coordinates. Each cell must use standard positive Hex8
/// ordering and consecutive grid planes. No geometric tolerance is inferred.
pub fn inspect(mesh: &HexMesh) -> Result<RectilinearPartition, String> {
    if mesh.nodes_m.len() < 8
        || mesh.nodes_m.len() > 135_000
        || mesh.cells.is_empty()
        || mesh.cells.len() > 120_000
    {
        return Err("RECTILINEAR_INPUT_LIMIT".into());
    }
    if mesh.nodes_m.iter().flatten().any(|v| !v.is_finite()) {
        return Err("RECTILINEAR_NONFINITE".into());
    }
    let mut axes: [Vec<f64>; 3] = std::array::from_fn(|axis| {
        mesh.nodes_m
            .iter()
            .map(|p| if p[axis] == 0.0 { 0.0 } else { p[axis] })
            .collect()
    });
    for axis in &mut axes {
        axis.sort_unstable_by(f64::total_cmp);
        axis.dedup();
        if axis.len() < 2 {
            return Err("RECTILINEAR_DEGENERATE".into());
        }
    }
    let dims = axes.each_ref().map(|a| a.len());
    let nodes = dims
        .into_iter()
        .try_fold(1usize, |a, b| a.checked_mul(b))
        .ok_or("RECTILINEAR_GRID_LIMIT")?;
    let counts = dims.map(|v| v - 1);
    let cells = counts
        .into_iter()
        .try_fold(1usize, |a, b| a.checked_mul(b))
        .ok_or("RECTILINEAR_GRID_LIMIT")?;
    if nodes != mesh.nodes_m.len() || cells != mesh.cells.len() {
        return Err("RECTILINEAR_GRID_INCOMPLETE".into());
    }
    let mut coordinates = Vec::with_capacity(nodes);
    let mut unique_nodes = BTreeSet::new();
    for p in &mesh.nodes_m {
        let mut idx = [0; 3];
        for axis in 0..3 {
            let value = if p[axis] == 0.0 { 0.0 } else { p[axis] };
            idx[axis] = axes[axis]
                .binary_search_by(|x| x.total_cmp(&value))
                .map_err(|_| "RECTILINEAR_COORDINATE_INVALID")?;
        }
        if !unique_nodes.insert(idx) {
            return Err("RECTILINEAR_DUPLICATE_NODE".into());
        }
        coordinates.push(idx);
    }
    const CORNERS: [[usize; 3]; 8] = [
        [0, 0, 0],
        [1, 0, 0],
        [1, 1, 0],
        [0, 1, 0],
        [0, 0, 1],
        [1, 0, 1],
        [1, 1, 1],
        [0, 1, 1],
    ];
    let mut unique_cells = BTreeSet::new();
    for cell in &mesh.cells {
        let origin = *coordinates
            .get(cell[0])
            .ok_or("RECTILINEAR_CONNECTIVITY_INVALID")?;
        for (node, corner) in cell.iter().zip(CORNERS) {
            let point = coordinates
                .get(*node)
                .ok_or("RECTILINEAR_CONNECTIVITY_INVALID")?;
            if (0..3).any(|axis| origin[axis].checked_add(corner[axis]) != Some(point[axis])) {
                return Err("RECTILINEAR_CELL_INVALID".into());
            }
        }
        if !unique_cells.insert(origin) {
            return Err("RECTILINEAR_DUPLICATE_CELL".into());
        }
    }
    Ok(RectilinearPartition {
        grid_cells: counts,
        bounds_min_m: axes.each_ref().map(|a| a[0]),
        bounds_max_m: axes.each_ref().map(|a| a[a.len() - 1]),
        nodes,
        cells,
        status: "complete_rectilinear_partition_mesh_only".into(),
        analysis_ready: false,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn grid() -> HexMesh {
        let mut nodes = Vec::new();
        for z in [0., 2.] {
            for y in [0., 3.] {
                for x in [0., 1., 4.] {
                    nodes.push([x, y, z]);
                }
            }
        }
        HexMesh {
            nodes_m: nodes,
            cells: vec![[0, 1, 4, 3, 6, 7, 10, 9], [1, 2, 5, 4, 7, 8, 11, 10]],
        }
    }
    #[test]
    fn complete_nonuniform_grid_and_refusals() {
        let m = grid();
        let report = inspect(&m).unwrap();
        assert_eq!(report.grid_cells, [2, 1, 1]);
        assert!(!report.analysis_ready);
        let mut bad = m.clone();
        bad.cells.pop();
        assert!(inspect(&bad).is_err());
        let mut bad = m.clone();
        bad.cells[1] = bad.cells[0];
        assert!(inspect(&bad).is_err());
        let mut bad = m.clone();
        bad.cells[0].swap(1, 3);
        assert!(inspect(&bad).is_err());
        let mut bad = m.clone();
        bad.nodes_m[0] = bad.nodes_m[1];
        assert!(inspect(&bad).is_err());
        let mut bad = m.clone();
        bad.nodes_m[0][0] = f64::NAN;
        assert!(inspect(&bad).is_err());
        let mut bad = m.clone();
        bad.cells[0][0] = usize::MAX;
        assert!(inspect(&bad).is_err());
        let mut bad = m;
        bad.nodes_m[0][2] = 0.001;
        assert!(inspect(&bad).is_err());
    }
}
