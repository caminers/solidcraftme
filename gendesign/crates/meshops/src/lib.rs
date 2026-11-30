//! Triangle-mesh utilities for Stage 3 generation outputs.
//!
//! An indexed triangle mesh with per-triangle tags; STL and 3MF I/O; topology
//! checks; primitives; tolerance weld; a BVH; the `MeshBoolean` seam with its
//! boolmesh backend (docs/decisions/stage-3-mvp-dependencies.md); Taubin
//! smoothing; QEM decimation and sliver cleanup; surface checks.
#![forbid(unsafe_code)]

pub mod boolean;
pub mod check;
pub mod decimate;
pub mod primitives;
pub mod smooth;
pub mod spatial;
pub mod stl;
pub mod surface;
pub mod threemf;
pub mod weld;

pub use boolean::{Boolmesh, MeshBoolean};
pub use check::{MeshCheck, check};

/// An indexed triangle mesh. Coordinates are millimetres unless stated
/// otherwise; triangles are counter-clockwise seen from outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TriMesh {
    pub positions: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
    /// One tag per triangle; meaning is defined by the producer.
    pub tags: Vec<u32>,
}

impl TriMesh {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_vertex(&mut self, p: [f64; 3]) -> Result<u32, String> {
        let index = u32::try_from(self.positions.len()).map_err(|_| "MESH_TOO_MANY_VERTICES")?;
        self.positions.push(p);
        Ok(index)
    }

    pub fn push_triangle(&mut self, t: [u32; 3], tag: u32) {
        self.triangles.push(t);
        self.tags.push(tag);
    }

    /// Axis-aligned bounding box, or `None` for an empty mesh.
    pub fn bbox(&self) -> Option<([f64; 3], [f64; 3])> {
        let mut used = self.triangles.iter().flatten().map(|&v| v as usize);
        let first = self.positions.get(used.next()?)?;
        let (mut lo, mut hi) = (*first, *first);
        for v in self.triangles.iter().flatten() {
            let p = self.positions[*v as usize];
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
        Some((lo, hi))
    }

    /// Signed enclosed volume by the divergence theorem (positive for an
    /// outward-oriented closed mesh). Summed in triangle order.
    pub fn signed_volume(&self) -> f64 {
        let mut sum = 0.0;
        for t in &self.triangles {
            let [a, b, c] = t.map(|v| self.positions[v as usize]);
            sum += a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]);
        }
        sum / 6.0
    }

    pub fn triangle_area(&self, t: usize) -> f64 {
        let [a, b, c] = self.triangles[t].map(|v| self.positions[v as usize]);
        let n = cross(sub(b, a), sub(c, a));
        0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
    }

    /// Total area per tag, sorted by tag.
    pub fn area_by_tag(&self) -> Vec<(u32, f64)> {
        let mut out: std::collections::BTreeMap<u32, f64> = Default::default();
        for t in 0..self.triangles.len() {
            *out.entry(self.tags[t]).or_insert(0.0) += self.triangle_area(t);
        }
        out.into_iter().collect()
    }

    /// Merge vertices with bit-identical coordinates (signed zero normalized)
    /// and drop unreferenced vertices. Deterministic: first occurrence wins.
    pub fn weld_exact(&mut self) {
        let mut map = std::collections::HashMap::new();
        let mut remap = vec![u32::MAX; self.positions.len()];
        let mut positions = Vec::new();
        for t in &mut self.triangles {
            for v in t.iter_mut() {
                let old = *v as usize;
                if remap[old] == u32::MAX {
                    let p = self.positions[old];
                    let key = p.map(|x| if x == 0.0 { 0 } else { x.to_bits() });
                    let next = positions.len() as u32;
                    let id = *map.entry(key).or_insert_with(|| {
                        positions.push(p);
                        next
                    });
                    remap[old] = id;
                }
                *v = remap[old];
            }
        }
        self.positions = positions;
    }

    /// Drop unreferenced vertices, keeping the others' relative order.
    pub fn compact(&mut self) {
        let mut used = vec![false; self.positions.len()];
        for &v in self.triangles.iter().flatten() {
            used[v as usize] = true;
        }
        let mut remap = vec![0u32; self.positions.len()];
        let mut next = 0;
        for (v, u) in used.iter().enumerate() {
            remap[v] = next;
            next += u32::from(*u);
        }
        let mut keep = used.iter();
        self.positions
            .retain(|_| keep.next().copied().unwrap_or(false));
        for t in &mut self.triangles {
            *t = t.map(|v| remap[v as usize]);
        }
    }

    /// Reverse every triangle's winding.
    pub fn flip(&mut self) {
        for t in &mut self.triangles {
            t.swap(1, 2);
        }
    }

    /// Add another mesh's vertices and triangles (no welding), keeping its tags.
    pub fn append(&mut self, other: &TriMesh) -> Result<(), String> {
        let base = u32::try_from(self.positions.len()).map_err(|_| "MESH_TOO_MANY_VERTICES")?;
        u32::try_from(self.positions.len() + other.positions.len())
            .map_err(|_| "MESH_TOO_MANY_VERTICES")?;
        self.positions.extend_from_slice(&other.positions);
        for (t, tag) in other.triangles.iter().zip(&other.tags) {
            self.push_triangle(t.map(|v| v + base), *tag);
        }
        Ok(())
    }

    /// Translate every vertex.
    pub fn translate(&mut self, d: [f64; 3]) {
        for p in &mut self.positions {
            for a in 0..3 {
                p[a] += d[a];
            }
        }
    }
}

pub(crate) fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

pub(crate) fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// True when the box `[lo, hi]` fits inside `limit` (axis extents, mm).
pub fn fits_extent(lo: [f64; 3], hi: [f64; 3], limit: [f64; 3]) -> bool {
    (0..3).all(|a| hi[a] - lo[a] <= limit[a] + 1e-9)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;

    /// A unit cube with outward-facing triangles.
    pub fn cube(s: f64) -> TriMesh {
        let mut m = TriMesh::new();
        for k in 0..2 {
            for j in 0..2 {
                for i in 0..2 {
                    m.push_vertex([i as f64 * s, j as f64 * s, k as f64 * s])
                        .unwrap();
                }
            }
        }
        let quads = [
            [0, 2, 3, 1], // z = 0, normal -z
            [4, 5, 7, 6], // z = 1
            [0, 1, 5, 4], // y = 0
            [2, 6, 7, 3], // y = 1
            [0, 4, 6, 2], // x = 0
            [1, 3, 7, 5], // x = 1
        ];
        for q in quads {
            m.push_triangle([q[0], q[1], q[2]], 0);
            m.push_triangle([q[0], q[2], q[3]], 1);
        }
        m
    }

    #[test]
    fn cube_volume_area_bbox() {
        let m = cube(2.0);
        assert!((m.signed_volume() - 8.0).abs() < 1e-12);
        let total: f64 = m.area_by_tag().iter().map(|x| x.1).sum();
        assert!((total - 24.0).abs() < 1e-12);
        assert_eq!(m.bbox().unwrap(), ([0.0; 3], [2.0; 3]));
        assert!(fits_extent([0.0; 3], [2.0; 3], [2.0, 2.0, 2.0]));
        assert!(!fits_extent([0.0; 3], [2.0; 3], [1.0, 2.0, 2.0]));
    }

    #[test]
    fn weld_merges_duplicates() {
        let mut m = cube(1.0);
        // Duplicate the vertices of the first triangle.
        let t = m.triangles[0];
        let dup: Vec<u32> = t
            .iter()
            .map(|&v| m.push_vertex(m.positions[v as usize]).unwrap())
            .collect();
        m.triangles[0] = [dup[0], dup[1], dup[2]];
        m.weld_exact();
        assert_eq!(m.positions.len(), 8);
        assert!(check(&m).watertight);
    }
}
