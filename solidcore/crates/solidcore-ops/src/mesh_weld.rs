//! Tagged source/display mesh welding at the record boundary.
//!
//! Geometry is computed only by `solidcore::mesh_weld`; this layer copies vector fields
//! through `solidcore-convert` and forwards triangles, tags and polyline indices unchanged.

use solidcore_convert::{record_vec3, vec3};
use solidcore_record::Vec3;

/// Welded positions and triangles with one retained source tag per triangle.
pub type TaggedMesh = (Vec<Vec3>, Vec<[u32; 3]>, Vec<u32>);
/// A tagged mesh and each supplied polyline's welded vertex indices.
pub type TaggedMeshLines = (Vec<Vec3>, Vec<[u32; 3]>, Vec<u32>, Vec<Vec<u32>>);

/// Weld vertices and stitch open-side T-junctions, without source tags.
pub fn weld(positions: &[Vec3], triangles: &[[u32; 3]], eps: f64) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let (positions, triangles, _) = weld_tagged(positions, triangles, &[], eps);
    (positions, triangles)
}

/// Weld and stitch a mesh while retaining the source tag of each surviving or split triangle.
pub fn weld_tagged(
    positions: &[Vec3],
    triangles: &[[u32; 3]],
    tags: &[u32],
    eps: f64,
) -> TaggedMesh {
    let (positions, triangles, tags, _) = weld_tagged_lines(positions, triangles, tags, eps, &[]);
    (positions, triangles, tags)
}

/// Weld and stitch a tagged mesh, carrying each supplied polyline through the same splits.
pub fn weld_tagged_lines(
    positions: &[Vec3],
    triangles: &[[u32; 3]],
    tags: &[u32],
    eps: f64,
    lines: &[Vec<Vec3>],
) -> TaggedMeshLines {
    let native = positions.iter().copied().map(vec3).collect::<Vec<_>>();
    let native_lines = lines
        .iter()
        .map(|line| line.iter().copied().map(vec3).collect())
        .collect::<Vec<_>>();
    let (positions, triangles, tags, paths) =
        solidcore::mesh_weld::weld_tagged_lines(&native, triangles, tags, eps, &native_lines);
    (
        positions.into_iter().map(record_vec3).collect(),
        triangles,
        tags,
        paths,
    )
}
