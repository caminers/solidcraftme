//! Deterministic tolerance weld and orientation repair for intake meshes.
use crate::{TriMesh, dot, sub};
use std::collections::BTreeMap;

/// What [`weld_tolerance`] changed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WeldReport {
    pub merged_vertices: usize,
    pub collapsed_triangles: usize,
    pub max_displacement: f64,
}

/// A weld tolerance for a mesh that may have passed through float32: 1e-6 mm,
/// or two f32 machine-epsilons of the largest coordinate if that is larger
/// (about 2e-5 mm at 100 mm).
pub fn default_tolerance(mesh: &TriMesh) -> f64 {
    let scale = mesh
        .positions
        .iter()
        .flatten()
        .fold(0.0f64, |m, x| m.max(x.abs()));
    (2.0 * f32::EPSILON as f64 * scale).max(1e-6)
}

/// Merge each vertex into the first earlier-indexed kept vertex within `tol`,
/// drop triangles that collapse and vertices left unreferenced. Vertices stay in
/// their original relative order, so the result depends only on the input order.
pub fn weld_tolerance(mesh: &mut TriMesh, tol: f64) -> Result<WeldReport, String> {
    if !(tol.is_finite() && tol > 0.0) {
        return Err(format!("WELD_TOLERANCE_INVALID: {tol}"));
    }
    let mut report = WeldReport::default();
    let tol2 = tol * tol;
    let mut grid: BTreeMap<[i64; 3], Vec<u32>> = BTreeMap::new();
    let mut remap = vec![0u32; mesh.positions.len()];
    let mut kept: Vec<[f64; 3]> = Vec::with_capacity(mesh.positions.len());
    for (i, p) in mesh.positions.iter().enumerate() {
        if p.iter().any(|x| !x.is_finite()) {
            return Err(format!("WELD_NONFINITE_VERTEX: {i}"));
        }
        let cell = p.map(|x| (x / tol).floor() as i64);
        let mut found: Option<u32> = None;
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let key = [cell[0] + dx, cell[1] + dy, cell[2] + dz];
                    for &k in grid.get(&key).map(Vec::as_slice).unwrap_or_default() {
                        let d = sub(kept[k as usize], *p);
                        if dot(d, d) <= tol2 && found.is_none_or(|f| k < f) {
                            found = Some(k);
                        }
                    }
                }
            }
        }
        remap[i] = match found {
            Some(k) => {
                let d = sub(kept[k as usize], *p);
                report.merged_vertices += 1;
                report.max_displacement = report.max_displacement.max(dot(d, d).sqrt());
                k
            }
            None => {
                let k = kept.len() as u32;
                kept.push(*p);
                grid.entry(cell).or_default().push(k);
                k
            }
        };
    }
    let mut triangles = Vec::with_capacity(mesh.triangles.len());
    let mut tags = Vec::with_capacity(mesh.tags.len());
    for (t, tri) in mesh.triangles.iter().enumerate() {
        let n = tri.map(|v| remap[v as usize]);
        if n[0] == n[1] || n[1] == n[2] || n[0] == n[2] {
            report.collapsed_triangles += 1;
        } else {
            triangles.push(n);
            tags.push(mesh.tags.get(t).copied().unwrap_or(0));
        }
    }
    mesh.positions = kept;
    mesh.triangles = triangles;
    mesh.tags = tags;
    mesh.compact();
    Ok(report)
}

/// Flip a closed body whose whole-mesh signed volume is negative. Returns true
/// when it flipped.
pub fn orient_outward(mesh: &mut TriMesh) -> bool {
    if mesh.signed_volume() < 0.0 {
        mesh.flip();
        return true;
    }
    false
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::primitives::{box_mesh, cylinder};
    use crate::{check, stl};

    #[test]
    fn welds_float32_soup_and_is_deterministic() {
        let m = cylinder([1.5, 2.5, 3.5], [40.0, 50.0, 60.0], 3.3, 0.005).unwrap();
        let mut bytes = vec![];
        stl::write_binary(&m, "x", &mut bytes).unwrap();
        let mut a = stl::read_binary(&mut bytes.as_slice()).unwrap();
        let mut b = a.clone();
        let tol = default_tolerance(&a);
        let r = weld_tolerance(&mut a, tol).unwrap();
        weld_tolerance(&mut b, tol).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.positions.len(), m.positions.len());
        assert!(r.merged_vertices > 0);
        assert!(check(&a).watertight);
    }

    #[test]
    fn merges_within_tolerance_only() {
        let mut m = TriMesh::new();
        for p in [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1e-7, 0.0, 0.0], // merges with 0
            [1.0, 1e-3, 0.0], // too far to merge with 1
        ] {
            m.push_vertex(p).unwrap();
        }
        m.push_triangle([0, 1, 2], 0);
        m.push_triangle([3, 0, 4], 0); // collapses
        m.push_triangle([3, 4, 2], 7);
        let r = weld_tolerance(&mut m, 1e-6).unwrap();
        assert_eq!(r.merged_vertices, 1);
        assert_eq!(r.collapsed_triangles, 1);
        assert_eq!(m.tags, vec![0, 7]);
        assert_eq!(m.positions.len(), 4);
        assert!(weld_tolerance(&mut m, 0.0).is_err());
    }

    #[test]
    fn auto_flip() {
        let mut m = box_mesh([0.0; 3], [1.0; 3]).unwrap();
        assert!(!orient_outward(&mut m));
        m.flip();
        assert!(m.signed_volume() < 0.0);
        assert!(orient_outward(&mut m));
        assert!(check(&m).watertight);
    }
}
