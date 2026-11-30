//! Geometric checks on output surfaces: source-face matching (tags survive any
//! boolean because they are recovered from geometry), sampled Hausdorff
//! distance, sub-mesh extraction and connected components.
use crate::spatial::TriBvh;
use crate::{TriMesh, cross, dot, norm, sub};

/// Sampled distance between two surfaces, both directions. A sample set can
/// only under-estimate the true Hausdorff distance, so pick `spacing` well
/// under the feature size being checked.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hausdorff {
    pub a_to_b: f64,
    pub b_to_a: f64,
    pub samples: usize,
}

impl Hausdorff {
    pub fn max(&self) -> f64 {
        self.a_to_b.max(self.b_to_a)
    }
}

/// Points on the surface, about `spacing` apart: each triangle's barycentric
/// lattice including its corners. In triangle order; deterministic. Per
/// triangle the lattice is capped at 256 divisions.
pub fn sample_surface(mesh: &TriMesh, spacing: f64) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|v| mesh.positions[v as usize]);
        let longest = norm(sub(a, b)).max(norm(sub(b, c))).max(norm(sub(c, a)));
        let n = ((longest / spacing).ceil() as usize).clamp(1, 256);
        for i in 0..=n {
            for j in 0..=(n - i) {
                let (u, v) = (i as f64 / n as f64, j as f64 / n as f64);
                let w = 1.0 - u - v;
                out.push([0, 1, 2].map(|k| w * a[k] + u * b[k] + v * c[k]));
            }
        }
    }
    out
}

/// Sampled Hausdorff distance between two surfaces.
pub fn hausdorff_sampled(a: &TriMesh, b: &TriMesh, spacing: f64) -> Result<Hausdorff, String> {
    if a.triangles.is_empty() || b.triangles.is_empty() {
        return Err("HAUSDORFF_EMPTY_SURFACE".into());
    }
    if !(spacing > 0.0 && spacing.is_finite()) {
        return Err(format!("HAUSDORFF_SPACING_INVALID: {spacing}"));
    }
    let one_way = |from: &TriMesh, to: &TriMesh| -> (f64, usize) {
        let bvh = TriBvh::new(to);
        let points = sample_surface(from, spacing);
        let d = points
            .iter()
            .filter_map(|p| bvh.closest(*p).map(|c| c.distance))
            .fold(0.0, f64::max);
        (d, points.len())
    };
    let (ab, na) = one_way(a, b);
    let (ba, nb) = one_way(b, a);
    Ok(Hausdorff {
        a_to_b: ab,
        b_to_a: ba,
        samples: na + nb,
    })
}

/// For each triangle of `output`, the source triangle it lies on, or `None`.
/// A triangle matches when its corners, edge midpoints and centroid are all
/// within `tolerance` of the source surface and its normal agrees with the
/// source triangle closest to its centroid (needle triangles, whose normals are
/// noise, match on position alone). The returned index is that closest source
/// triangle.
pub fn match_source_faces(output: &TriMesh, source: &TriMesh, tolerance: f64) -> Vec<Option<u32>> {
    let bvh = TriBvh::new(source);
    output
        .triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|v| output.positions[v as usize]);
            let mid = |x: [f64; 3], y: [f64; 3]| [0, 1, 2].map(|i| 0.5 * (x[i] + y[i]));
            let centroid = [0, 1, 2].map(|i| (a[i] + b[i] + c[i]) / 3.0);
            let hit = bvh.closest_within(centroid, tolerance)?;
            for p in [a, b, c, mid(a, b), mid(b, c), mid(c, a)] {
                bvh.closest_within(p, tolerance)?;
            }
            let n = cross(sub(b, a), sub(c, a));
            let len = norm(n);
            let longest = norm(sub(a, b)).max(norm(sub(b, c))).max(norm(sub(c, a)));
            if len / longest.max(f64::MIN_POSITIVE) > tolerance {
                let s = bvh.triangle(hit.triangle);
                let ns = cross(sub(s[1], s[0]), sub(s[2], s[0]));
                let ls = norm(ns);
                if ls > 0.0 && dot(n, ns) / (len * ls) < 0.9 {
                    return None;
                }
            }
            Some(hit.triangle)
        })
        .collect()
}

/// The sub-mesh of the listed triangles (compact, original tags).
pub fn submesh(mesh: &TriMesh, triangles: &[u32]) -> TriMesh {
    let mut out = TriMesh::new();
    out.positions = mesh.positions.clone();
    for &t in triangles {
        out.push_triangle(
            mesh.triangles[t as usize],
            mesh.tags.get(t as usize).copied().unwrap_or(0),
        );
    }
    out.compact();
    out
}

/// Total area of the listed triangles.
pub fn area_of(mesh: &TriMesh, triangles: &[u32]) -> f64 {
    triangles
        .iter()
        .map(|&t| mesh.triangle_area(t as usize))
        .sum()
}

/// Edge-connected components, each a compact mesh, ordered by lowest triangle
/// index.
pub fn split_components(mesh: &TriMesh) -> Vec<TriMesh> {
    let nt = mesh.triangles.len();
    let mut parent: Vec<u32> = (0..nt as u32).collect();
    fn root(p: &mut [u32], mut i: u32) -> u32 {
        while p[i as usize] != i {
            p[i as usize] = p[p[i as usize] as usize];
            i = p[i as usize];
        }
        i
    }
    let mut edges: Vec<(u32, u32, u32)> = Vec::with_capacity(3 * nt);
    for (t, tri) in mesh.triangles.iter().enumerate() {
        for e in 0..3 {
            let (a, b) = (tri[e], tri[(e + 1) % 3]);
            edges.push((a.min(b), a.max(b), t as u32));
        }
    }
    edges.sort_unstable();
    for w in edges.windows(2) {
        if w[0].0 == w[1].0 && w[0].1 == w[1].1 {
            let (a, b) = (root(&mut parent, w[0].2), root(&mut parent, w[1].2));
            if a != b {
                parent[a.max(b) as usize] = a.min(b);
            }
        }
    }
    let mut groups: std::collections::BTreeMap<u32, Vec<u32>> = Default::default();
    for t in 0..nt as u32 {
        let r = root(&mut parent, t);
        groups.entry(r).or_default().push(t);
    }
    groups.values().map(|g| submesh(mesh, g)).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::primitives::{box_mesh, cylinder};

    #[test]
    fn hausdorff_sees_an_offset_both_ways() {
        let a = box_mesh([0.0; 3], [1.0; 3]).unwrap();
        let mut b = a.clone();
        b.translate([0.0, 0.0, 0.25]);
        let h = hausdorff_sampled(&a, &b, 0.1).unwrap();
        assert!((h.a_to_b - 0.25).abs() < 1e-9 && (h.b_to_a - 0.25).abs() < 1e-9);
        assert!(hausdorff_sampled(&a, &a, 0.1).unwrap().max() < 1e-12);
        assert!(hausdorff_sampled(&a, &TriMesh::new(), 0.1).is_err());
    }

    #[test]
    fn match_faces_and_components() {
        let c = cylinder([0.0; 3], [0.0, 0.0, 5.0], 2.0, 0.01).unwrap();
        let hits = match_source_faces(&c, &c, 1e-9);
        assert!(hits.iter().all(Option::is_some));
        // A different body: nothing on the cylinder except what is coincident.
        let other = box_mesh([-3.0; 3], [3.0; 3]).unwrap();
        assert!(
            match_source_faces(&other, &c, 1e-3)
                .iter()
                .all(Option::is_none)
        );
        // Reverse winding: same position, opposite normal.
        let mut flipped = c.clone();
        flipped.flip();
        assert!(
            match_source_faces(&flipped, &c, 1e-9)
                .iter()
                .all(Option::is_none)
        );

        let mut two = box_mesh([0.0; 3], [1.0; 3]).unwrap();
        two.append(&box_mesh([3.0; 3], [4.0; 3]).unwrap()).unwrap();
        let parts = split_components(&two);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].triangles.len(), 12);
        assert!((parts[1].signed_volume() - 1.0).abs() < 1e-12);
    }
}
