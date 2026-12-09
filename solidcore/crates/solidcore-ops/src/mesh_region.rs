//! Portable-record adapters for kernel capture-surface and face-region operations.
use crate::{Error, Result};
pub use solidcore::mesh_region::{FaceRegion, FaceShape};
use solidcore_convert::{record_vec3, vec3};
use solidcore_record::Vec3;

/// Recognize the selected patch of an already tessellated body.
pub fn face_selector(
    positions: &[Vec3],
    facets: &[[u32; 3]],
    tags: &[u32],
    mesh_body: bool,
    size: f64,
    face: Option<usize>,
    point: Option<[f64; 3]>,
    chord_mm: f64,
) -> Result<FaceRegion> {
    if positions.len() > 1_000_000 || facets.len() > 2_000_000 || facets.len() != tags.len() {
        return Err(Error::Refused {
            operation: "mesh_region",
            reason: "face mesh too large or untagged",
        });
    }
    let points: Vec<_> = positions.iter().copied().map(vec3).collect();
    solidcore::mesh_region::face_selector(
        &points, facets, tags, mesh_body, size, face, point, chord_mm,
    )
    .map_err(crate::error::status)
}

/// Weld a complete face-tagged surface without losing its tags.
pub fn tagged_surface(
    positions: &[Vec3],
    facets: &[[u32; 3]],
    tags: &[u32],
    faces: usize,
    size: f64,
) -> Result<TaggedSurface> {
    if positions.len() > 1_000_000
        || facets.is_empty()
        || facets.len() > 2_000_000
        || facets.len() != tags.len()
    {
        return Err(Error::Refused {
            operation: "mesh_region",
            reason: "study tessellation tags or size invalid",
        });
    }
    let points: Vec<_> = positions.iter().copied().map(vec3).collect();
    let (points, facets, tags, faces) =
        solidcore::mesh_region::tagged_surface(&points, facets, tags, faces, size)
            .map_err(crate::error::status)?;
    Ok((
        points.into_iter().map(record_vec3).collect(),
        facets,
        tags,
        faces,
    ))
}

/// Welded positions, facets, source face tags and total face count.
pub type TaggedSurface = (Vec<Vec3>, Vec<[u32; 3]>, Vec<u32>, u32);
