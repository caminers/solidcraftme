//! Topology and geometry checks for closed output meshes.
use crate::TriMesh;
use serde::Serialize;

/// Result of [`check`]. `watertight` means closed, consistently oriented,
/// edge-manifold and vertex-manifold, with no degenerate triangle and a
/// positive enclosed volume.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct MeshCheck {
    pub vertices: usize,
    pub triangles: usize,
    /// Undirected edges used by exactly one triangle.
    pub boundary_edges: usize,
    /// Undirected edges used by more than two triangles.
    pub nonmanifold_edges: usize,
    /// Two-triangle edges whose triangles traverse them in the same direction.
    pub misoriented_edges: usize,
    /// Vertices whose incident triangles form more than one edge-connected fan.
    pub nonmanifold_vertices: usize,
    pub degenerate_triangles: usize,
    /// Edge-connected triangle components.
    pub components: usize,
    pub volume: f64,
    pub area: f64,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub watertight: bool,
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

fn union(parent: &mut [usize], a: usize, b: usize) {
    let (ra, rb) = (find(parent, a), find(parent, b));
    if ra != rb {
        let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
        parent[hi] = lo;
    }
}

/// Check a mesh. Vertices are compared by index, so weld first if needed.
pub fn check(mesh: &TriMesh) -> MeshCheck {
    let nt = mesh.triangles.len();
    let nv = mesh.positions.len();
    // (min, max, triangle, forward) sorted: deterministic and allocation-light.
    let mut edges: Vec<(u32, u32, u32, bool)> = Vec::with_capacity(3 * nt);
    let mut degenerate = 0;
    for (t, tri) in mesh.triangles.iter().enumerate() {
        if tri[0] == tri[1] || tri[1] == tri[2] || tri[0] == tri[2] || mesh.triangle_area(t) <= 0.0
        {
            degenerate += 1;
        }
        for e in 0..3 {
            let (a, b) = (tri[e], tri[(e + 1) % 3]);
            edges.push((a.min(b), a.max(b), t as u32, a < b));
        }
    }
    edges.sort_unstable();
    let mut parent: Vec<usize> = (0..nt).collect();
    let (mut boundary, mut nonmanifold, mut misoriented) = (0, 0, 0);
    let mut i = 0;
    while i < edges.len() {
        let mut j = i + 1;
        while j < edges.len() && edges[j].0 == edges[i].0 && edges[j].1 == edges[i].1 {
            j += 1;
        }
        match j - i {
            1 => boundary += 1,
            2 => {
                if edges[i].3 == edges[i + 1].3 {
                    misoriented += 1;
                }
                union(&mut parent, edges[i].2 as usize, edges[i + 1].2 as usize);
            }
            _ => nonmanifold += 1,
        }
        i = j;
    }
    let components = (0..nt).filter(|&t| find(&mut parent, t) == t).count();

    // Vertex fans: incident triangles of v joined when they share an edge at v.
    let mut incident: Vec<Vec<u32>> = vec![Vec::new(); nv];
    for (t, tri) in mesh.triangles.iter().enumerate() {
        for &v in tri {
            if (v as usize) < nv {
                incident[v as usize].push(t as u32);
            }
        }
    }
    let mut nonmanifold_vertices = 0;
    for (v, tris) in incident.iter().enumerate() {
        if tris.len() < 2 {
            continue;
        }
        // Other endpoints of the two edges of each triangle at v.
        let mut spokes: Vec<(u32, usize)> = Vec::with_capacity(2 * tris.len());
        for (local, &t) in tris.iter().enumerate() {
            for &w in &mesh.triangles[t as usize] {
                if w as usize != v {
                    spokes.push((w, local));
                }
            }
        }
        spokes.sort_unstable();
        let mut fan: Vec<usize> = (0..tris.len()).collect();
        for pair in spokes.windows(2) {
            if pair[0].0 == pair[1].0 {
                union(&mut fan, pair[0].1, pair[1].1);
            }
        }
        if (0..tris.len()).filter(|&l| find(&mut fan, l) == l).count() > 1 {
            nonmanifold_vertices += 1;
        }
    }

    let (bbox_min, bbox_max) = mesh.bbox().unwrap_or(([0.0; 3], [0.0; 3]));
    let volume = mesh.signed_volume();
    let area = (0..nt).map(|t| mesh.triangle_area(t)).sum();
    MeshCheck {
        vertices: nv,
        triangles: nt,
        boundary_edges: boundary,
        nonmanifold_edges: nonmanifold,
        misoriented_edges: misoriented,
        nonmanifold_vertices,
        degenerate_triangles: degenerate,
        components,
        volume,
        area,
        bbox_min,
        bbox_max,
        watertight: nt > 0
            && boundary == 0
            && nonmanifold == 0
            && misoriented == 0
            && nonmanifold_vertices == 0
            && degenerate == 0
            && volume > 0.0,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::tests::cube;

    #[test]
    fn cube_is_watertight() {
        let c = check(&cube(1.0));
        assert!(c.watertight, "{c:?}");
        assert_eq!(c.components, 1);
    }

    #[test]
    fn detects_hole_flip_and_bowtie() {
        let mut m = cube(1.0);
        m.triangles.pop();
        m.tags.pop();
        let c = check(&m);
        assert!(!c.watertight);
        assert_eq!(c.boundary_edges, 3);

        let mut m = cube(1.0);
        m.triangles[0].swap(1, 2);
        assert!(check(&m).misoriented_edges > 0);

        // Two cubes sharing one corner vertex: closed, but not vertex-manifold.
        let mut m = cube(1.0);
        let other = cube(1.0);
        let base = m.positions.len() as u32;
        for p in &other.positions {
            m.push_vertex([p[0] + 1.0, p[1] + 1.0, p[2] + 1.0]).unwrap();
        }
        for t in &other.triangles {
            m.push_triangle(t.map(|v| v + base), 0);
        }
        m.weld_exact();
        let c = check(&m);
        assert_eq!(c.boundary_edges, 0);
        assert_eq!(c.nonmanifold_vertices, 1);
        assert_eq!(c.components, 2);
        assert!(!c.watertight);
    }
}
