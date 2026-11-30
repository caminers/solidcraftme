//! Marching tetrahedra on a node lattice with the Kuhn split: every cube is cut
//! into six tetrahedra around its (0,0,0)-(1,1,1) diagonal, so neighbouring
//! cubes agree on every shared face. A vertex belongs to one lattice edge and is
//! shared by all triangles on it, so the surface is closed wherever the
//! outermost lattice nodes are outside. Callers still verify that.
use gendesign_meshops::TriMesh;
use std::collections::HashMap;

/// Crossings stay this fraction of an edge away from both nodes. No output
/// vertex then sits on a grid plane (CAD faces often do) and no triangle
/// collapses, whatever the field values. It moves a crossing by at most 0.05 h.
pub const EDGE_MARGIN: f64 = 0.05;

/// A scalar field on `dims[0] * dims[1] * dims[2]` nodes, x-fastest, `h` apart.
#[derive(Clone, Debug)]
pub struct NodeField {
    pub dims: [usize; 3],
    pub origin_mm: [f64; 3],
    pub h_mm: f64,
    pub values: Vec<f64>,
}

impl NodeField {
    pub fn index(&self, i: usize, j: usize, k: usize) -> usize {
        i + self.dims[0] * (j + self.dims[1] * k)
    }
    fn position(&self, n: usize) -> [f64; 3] {
        let (sx, sy) = (self.dims[0], self.dims[1]);
        let ijk = [n % sx, (n / sx) % sy, n / (sx * sy)];
        [0, 1, 2].map(|a| self.origin_mm[a] + ijk[a] as f64 * self.h_mm)
    }
}

/// The six Kuhn tetrahedra as cube corners (bit 0 = x, 1 = y, 2 = z), each with
/// positive determinant.
const KUHN: [[usize; 4]; 6] = [
    [0, 1, 3, 7],
    [0, 1, 7, 5],
    [0, 2, 7, 3],
    [0, 2, 6, 7],
    [0, 4, 5, 7],
    [0, 4, 7, 6],
];

struct Builder<'a> {
    field: &'a NodeField,
    threshold: f64,
    vertices: HashMap<(usize, usize), u32>,
    mesh: TriMesh,
}

impl Builder<'_> {
    /// The crossing on the edge from an inside node to an outside node. The map
    /// is only looked up, never iterated, so vertex order is traversal order.
    fn vertex(&mut self, inside: usize, outside: usize) -> Result<u32, String> {
        if let Some(&v) = self.vertices.get(&(inside, outside)) {
            return Ok(v);
        }
        let (a, b) = (self.field.values[inside], self.field.values[outside]);
        let t = ((a - self.threshold) / (a - b)).clamp(EDGE_MARGIN, 1.0 - EDGE_MARGIN);
        let (p, q) = (self.field.position(inside), self.field.position(outside));
        let v = self
            .mesh
            .push_vertex([0, 1, 2].map(|i| p[i] + t * (q[i] - p[i])))?;
        self.vertices.insert((inside, outside), v);
        Ok(v)
    }

    /// `t` is a positively oriented tetrahedron with `count` inside nodes first.
    /// Triangles face the outside nodes.
    fn tetrahedron(&mut self, t: [usize; 4], count: usize) -> Result<(), String> {
        let [a, b, c, d] = t;
        match count {
            1 => {
                let tri = [self.vertex(a, b)?, self.vertex(a, c)?, self.vertex(a, d)?];
                self.mesh.push_triangle(tri, 0);
            }
            2 => {
                let [ac, ad, bd, bc] = [
                    self.vertex(a, c)?,
                    self.vertex(a, d)?,
                    self.vertex(b, d)?,
                    self.vertex(b, c)?,
                ];
                self.mesh.push_triangle([ac, ad, bd], 0);
                self.mesh.push_triangle([ac, bd, bc], 0);
            }
            3 => {
                let tri = [self.vertex(a, d)?, self.vertex(b, d)?, self.vertex(c, d)?];
                self.mesh.push_triangle(tri, 0);
            }
            _ => {}
        }
        Ok(())
    }
}

/// The isosurface of `field` at `threshold`: a node is inside when its value is
/// strictly above it, so a value exactly at the threshold reads as outside.
/// Triangles face away from the inside. Deterministic.
pub fn marching_tetrahedra(field: &NodeField, threshold: f64) -> Result<TriMesh, String> {
    let [nx, ny, nz] = field.dims;
    if field.values.len() != nx * ny * nz {
        return Err(format!(
            "MTET_FIELD_LENGTH: {} != {}",
            field.values.len(),
            nx * ny * nz
        ));
    }
    let mut b = Builder {
        field,
        threshold,
        vertices: HashMap::new(),
        mesh: TriMesh::new(),
    };
    for k in 0..nz.saturating_sub(1) {
        for j in 0..ny.saturating_sub(1) {
            for i in 0..nx.saturating_sub(1) {
                let corner =
                    |c: usize| field.index(i + (c & 1), j + ((c >> 1) & 1), k + ((c >> 2) & 1));
                let nodes: [usize; 8] = std::array::from_fn(corner);
                let inside = nodes.map(|n| field.values[n] > threshold);
                if inside.iter().all(|x| *x) || inside.iter().all(|x| !*x) {
                    continue;
                }
                for tet in KUHN {
                    let flags = tet.map(|c| inside[c]);
                    let count = flags.iter().filter(|x| **x).count();
                    if count == 0 || count == 4 {
                        continue;
                    }
                    // Stable partition, inside first, tracking its parity.
                    let mut order = [0usize, 1, 2, 3];
                    let mut odd = false;
                    for x in 1..4 {
                        let mut y = x;
                        while y > 0 && !flags[order[y - 1]] && flags[order[y]] {
                            order.swap(y - 1, y);
                            odd = !odd;
                            y -= 1;
                        }
                    }
                    if odd {
                        // Swap two nodes on the same side to restore the sign.
                        if count == 3 {
                            order.swap(0, 1);
                        } else {
                            order.swap(2, 3);
                        }
                    }
                    b.tetrahedron(order.map(|o| nodes[tet[o]]), count)?;
                }
            }
        }
    }
    Ok(b.mesh)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use gendesign_meshops::check;

    #[test]
    fn kuhn_tetrahedra_are_positive_and_fill_the_cube() {
        let p = |c: usize| [(c & 1) as i64, ((c >> 1) & 1) as i64, ((c >> 2) & 1) as i64];
        let sum: i64 = KUHN
            .iter()
            .map(|t| {
                let [a, b, c, d] = t.map(p);
                let e = |x: [i64; 3]| [x[0] - a[0], x[1] - a[1], x[2] - a[2]];
                let (u, v, w) = (e(b), e(c), e(d));
                let det = u[0] * (v[1] * w[2] - v[2] * w[1]) - u[1] * (v[0] * w[2] - v[2] * w[0])
                    + u[2] * (v[0] * w[1] - v[1] * w[0]);
                assert_eq!(det, 1, "{t:?}");
                det
            })
            .sum();
        assert_eq!(sum, 6);
    }

    fn sphere_field(n: usize, r: f64, h: f64) -> NodeField {
        let mut values = Vec::with_capacity(n * n * n);
        let c = 0.5 * (n - 1) as f64 * h;
        for k in 0..n {
            for j in 0..n {
                for i in 0..n {
                    let d = [i, j, k].map(|x| x as f64 * h - c);
                    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                    // A signed distance, offset so no node is on the surface.
                    values.push(r - l);
                }
            }
        }
        NodeField {
            dims: [n; 3],
            origin_mm: [0.0; 3],
            h_mm: h,
            values,
        }
    }

    #[test]
    fn sphere_is_closed_and_near_analytic() {
        let f = sphere_field(32, 10.3, 1.0);
        let m = marching_tetrahedra(&f, 0.0).unwrap();
        let c = check(&m);
        assert!(c.watertight, "{c:?}");
        assert_eq!(c.components, 1);
        let exact = 4.0 / 3.0 * std::f64::consts::PI * 10.3f64.powi(3);
        assert!(
            (c.volume / exact - 1.0).abs() < 0.02,
            "{}",
            c.volume / exact
        );
    }

    /// Every sign pattern on one cube, the hard part of watertightness: isolated
    /// corners, opposite corners, and a ring of values exactly at the threshold.
    #[test]
    fn all_cube_patterns_close() {
        for pattern in 0u32..256 {
            let mut values = vec![0.0; 4 * 4 * 4];
            for c in 0..8 {
                let v = if pattern >> c & 1 == 1 { 1.0 } else { 0.5 };
                values[(1 + (c & 1)) + 4 * ((1 + ((c >> 1) & 1)) + 4 * (1 + ((c >> 2) & 1)))] = v;
            }
            let f = NodeField {
                dims: [4; 3],
                origin_mm: [0.0; 3],
                h_mm: 1.0,
                values,
            };
            let m = marching_tetrahedra(&f, 0.5).unwrap();
            if pattern == 0 {
                assert!(m.triangles.is_empty());
                continue;
            }
            let c = check(&m);
            assert_eq!(
                c.boundary_edges + c.nonmanifold_edges + c.misoriented_edges,
                0,
                "pattern {pattern}: {c:?}"
            );
            assert!(c.volume > 0.0, "pattern {pattern}: {c:?}");
        }
    }
}
