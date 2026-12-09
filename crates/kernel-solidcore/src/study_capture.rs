//! Study capture orchestration: tessellate here, compute geometry in solidcore.
use crate::{Body, KernelError, MeshTolerance, Result};
pub use solidcore_ops::mesh_region::{FaceRegion, FaceShape};
use solidcraft_geom::Mesh;

fn failure(error: solidcore_ops::Error) -> KernelError {
    match error {
        solidcore_ops::Error::Refused { reason, .. } => KernelError::Invalid(reason.into()),
        error => KernelError::Failed(error.to_string()),
    }
}

/// Explicit-chord tagged surface, welded and validated by the kernel.
pub fn tagged_surface(body: &Body, chord_mm: f64) -> Result<TaggedSurface> {
    let Mesh { positions, triangles: facets, tri_face: tags, .. } = body.mesh(&MeshTolerance::chord(chord_mm))?;
    solidcore_ops::mesh_region::tagged_surface(&positions, &facets, &tags, body.face_count(), body.size()).map_err(failure)
}

/// Recognize a picked face on the same explicit-chord mesh used for export.
pub fn face_selector(body: &Body, face: Option<usize>, point: Option<[f64; 3]>, chord_mm: f64) -> Result<FaceRegion> {
    let Mesh { positions, triangles: facets, tri_face: tags, .. } = body.mesh(&MeshTolerance::chord(chord_mm))?;
    solidcore_ops::mesh_region::face_selector(&positions, &facets, &tags, body.is_mesh(), body.size(), face, point, chord_mm).map_err(failure)
}

/// Welded positions, facets, source face tags and total face count.
pub type TaggedSurface = (Vec<solidcore_record::Vec3>, Vec<[u32; 3]>, Vec<u32>, u32);
