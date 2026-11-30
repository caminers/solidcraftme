//! A static BVH over a triangle mesh: closest point, box queries and
//! point-in-mesh by ray parity. Built and traversed deterministically.
use crate::{TriMesh, cross, dot, sub};

const LEAF: usize = 4;

#[derive(Clone, Debug)]
struct Node {
    lo: [f64; 3],
    hi: [f64; 3],
    /// Internal: children `left` and `left + 1`... encoded by `count == 0`.
    first: u32,
    count: u32,
}

/// Closest surface point to a query.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closest {
    pub distance: f64,
    pub point: [f64; 3],
    pub triangle: u32,
}

/// BVH over the triangles of a mesh; owns a copy of the triangle corners.
#[derive(Clone, Debug)]
pub struct TriBvh {
    nodes: Vec<Node>,
    order: Vec<u32>,
    corners: Vec<[[f64; 3]; 3]>,
}

fn tri_box(c: &[[f64; 3]; 3]) -> ([f64; 3], [f64; 3]) {
    let mut lo = c[0];
    let mut hi = c[0];
    for p in &c[1..] {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    (lo, hi)
}

impl TriBvh {
    pub fn new(mesh: &TriMesh) -> Self {
        let corners: Vec<[[f64; 3]; 3]> = mesh
            .triangles
            .iter()
            .map(|t| t.map(|v| mesh.positions[v as usize]))
            .collect();
        let mut order: Vec<u32> = (0..corners.len() as u32).collect();
        let boxes: Vec<_> = corners.iter().map(tri_box).collect();
        let mut nodes = Vec::with_capacity(2 * corners.len() / LEAF + 2);
        nodes.push(Node {
            lo: [0.0; 3],
            hi: [0.0; 3],
            first: 0,
            count: 0,
        });
        if !corners.is_empty() {
            build(&mut nodes, 0, &mut order, 0, &boxes);
        }
        Self {
            nodes,
            order,
            corners,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.corners.is_empty()
    }

    pub fn triangle(&self, t: u32) -> [[f64; 3]; 3] {
        self.corners[t as usize]
    }

    /// Closest surface point, or `None` for an empty mesh. Ties go to the
    /// lowest triangle index.
    pub fn closest(&self, p: [f64; 3]) -> Option<Closest> {
        self.closest_within(p, f64::INFINITY)
    }

    /// Closest surface point no farther than `limit`.
    pub fn closest_within(&self, p: [f64; 3], limit: f64) -> Option<Closest> {
        if self.is_empty() {
            return None;
        }
        let mut best: Option<Closest> = None;
        let mut best_sq = if limit.is_finite() {
            limit * limit
        } else {
            f64::INFINITY
        };
        let mut stack = vec![0usize];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n];
            if box_dist_sq(&node.lo, &node.hi, p) > best_sq {
                continue;
            }
            if node.count > 0 {
                for &t in &self.order[node.first as usize..(node.first + node.count) as usize] {
                    let q = closest_on_triangle(p, &self.corners[t as usize]);
                    let d = sub(q, p);
                    let dsq = dot(d, d);
                    let better = match best {
                        None => dsq <= best_sq,
                        Some(b) => dsq < best_sq || (dsq == best_sq && t < b.triangle),
                    };
                    if better {
                        best_sq = dsq;
                        best = Some(Closest {
                            distance: dsq.sqrt(),
                            point: q,
                            triangle: t,
                        });
                    }
                }
            } else {
                let (l, r) = (node.first as usize, node.first as usize + 1);
                let (dl, dr) = (
                    box_dist_sq(&self.nodes[l].lo, &self.nodes[l].hi, p),
                    box_dist_sq(&self.nodes[r].lo, &self.nodes[r].hi, p),
                );
                if dl <= dr {
                    stack.push(r);
                    stack.push(l);
                } else {
                    stack.push(l);
                    stack.push(r);
                }
            }
        }
        best
    }

    /// Triangles whose bounding box overlaps `[lo, hi]`, ascending.
    pub fn query_box(&self, lo: [f64; 3], hi: [f64; 3], out: &mut Vec<u32>) {
        out.clear();
        if self.is_empty() {
            return;
        }
        let mut stack = vec![0usize];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n];
            if (0..3).any(|a| node.hi[a] < lo[a] || node.lo[a] > hi[a]) {
                continue;
            }
            if node.count > 0 {
                for &t in &self.order[node.first as usize..(node.first + node.count) as usize] {
                    let (a, b) = tri_box(&self.corners[t as usize]);
                    if (0..3).all(|i| b[i] >= lo[i] && a[i] <= hi[i]) {
                        out.push(t);
                    }
                }
            } else {
                stack.push(node.first as usize);
                stack.push(node.first as usize + 1);
            }
        }
        out.sort_unstable();
    }

    /// The nearest surface along the segment from `p` in unit direction `d`, up
    /// to `max`, strictly ahead of `p`: distance and triangle. Ties go to the
    /// lowest triangle index, so the answer does not depend on tree order.
    pub fn first_hit(&self, p: [f64; 3], d: [f64; 3], max: f64) -> Option<(f64, u32)> {
        if self.is_empty() {
            return None;
        }
        let q = [0, 1, 2].map(|i| p[i] + max * d[i]);
        let lo = [0, 1, 2].map(|i| p[i].min(q[i]));
        let hi = [0, 1, 2].map(|i| p[i].max(q[i]));
        let mut found = Vec::new();
        self.query_box(lo, hi, &mut found);
        let mut best: Option<(f64, u32)> = None;
        for t in found {
            let c = &self.corners[t as usize];
            let (e1, e2) = (sub(c[1], c[0]), sub(c[2], c[0]));
            let h = cross(d, e2);
            let det = dot(e1, h);
            if det == 0.0 {
                continue;
            }
            let s = sub(p, c[0]);
            let u = dot(s, h) / det;
            let w = cross(s, e1);
            let v = dot(d, w) / det;
            let at = dot(e2, w) / det;
            if u < 0.0 || v < 0.0 || u + v > 1.0 || at <= 0.0 || at > max {
                continue;
            }
            if best.is_none_or(|b| at < b.0 || (at == b.0 && t < b.1)) {
                best = Some((at, t));
            }
        }
        best
    }

    /// Point-in-closed-mesh by ray parity along fixed oblique directions. A
    /// ray that passes within round-off of a triangle edge is retried along
    /// the next direction; on a closed mesh the parity is then reliable. The
    /// surface itself is not treated specially.
    pub fn contains(&self, p: [f64; 3]) -> bool {
        const DIRS: [[f64; 3]; 4] = [
            [0.864_215_7, 0.412_310_6, 0.288_675_1],
            [-0.301_511_3, 0.904_534_0, 0.301_511_3],
            [0.267_261_2, -0.534_522_5, 0.801_783_7],
            [-0.577_350_3, -0.211_324_9, -0.788_675_1],
        ];
        let mut last = false;
        for d in DIRS {
            match self.parity(p, d) {
                Some(inside) => return inside,
                None => last = false,
            }
        }
        last
    }

    fn parity(&self, p: [f64; 3], d: [f64; 3]) -> Option<bool> {
        if self.is_empty() {
            return Some(false);
        }
        let mut inside = false;
        let mut stack = vec![0usize];
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n];
            if !ray_hits_box(&node.lo, &node.hi, p, d) {
                continue;
            }
            if node.count > 0 {
                for &t in &self.order[node.first as usize..(node.first + node.count) as usize] {
                    match ray_triangle(p, d, &self.corners[t as usize]) {
                        RayHit::Miss => {}
                        RayHit::Hit => inside = !inside,
                        RayHit::Grazing => return None,
                    }
                }
            } else {
                stack.push(node.first as usize);
                stack.push(node.first as usize + 1);
            }
        }
        Some(inside)
    }
}

fn build(
    nodes: &mut Vec<Node>,
    index: usize,
    order: &mut [u32],
    offset: u32,
    boxes: &[([f64; 3], [f64; 3])],
) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut clo = [f64::INFINITY; 3];
    let mut chi = [f64::NEG_INFINITY; 3];
    for &t in order.iter() {
        let (a, b) = &boxes[t as usize];
        for i in 0..3 {
            lo[i] = lo[i].min(a[i]);
            hi[i] = hi[i].max(b[i]);
            let c = a[i] + b[i];
            clo[i] = clo[i].min(c);
            chi[i] = chi[i].max(c);
        }
    }
    nodes[index].lo = lo;
    nodes[index].hi = hi;
    if order.len() <= LEAF {
        nodes[index].first = offset;
        nodes[index].count = order.len() as u32;
        return;
    }
    let axis = (0..3).fold(0, |b, a| {
        if chi[a] - clo[a] > chi[b] - clo[b] {
            a
        } else {
            b
        }
    });
    let mid = order.len() / 2;
    let key = |t: u32| {
        let (a, b) = &boxes[t as usize];
        a[axis] + b[axis]
    };
    order.select_nth_unstable_by(mid, |&x, &y| key(x).total_cmp(&key(y)).then(x.cmp(&y)));
    let left = nodes.len();
    let blank = Node {
        lo: [0.0; 3],
        hi: [0.0; 3],
        first: 0,
        count: 0,
    };
    nodes.push(blank.clone());
    nodes.push(blank);
    nodes[index].first = left as u32;
    nodes[index].count = 0;
    let (l, r) = order.split_at_mut(mid);
    build(nodes, left, l, offset, boxes);
    build(nodes, left + 1, r, offset + mid as u32, boxes);
}

fn box_dist_sq(lo: &[f64; 3], hi: &[f64; 3], p: [f64; 3]) -> f64 {
    let mut s = 0.0;
    for a in 0..3 {
        let d = (lo[a] - p[a]).max(p[a] - hi[a]).max(0.0);
        s += d * d;
    }
    s
}

fn ray_hits_box(lo: &[f64; 3], hi: &[f64; 3], p: [f64; 3], d: [f64; 3]) -> bool {
    let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
    for a in 0..3 {
        let inv = 1.0 / d[a];
        let (mut n, mut f) = ((lo[a] - p[a]) * inv, (hi[a] - p[a]) * inv);
        if n > f {
            std::mem::swap(&mut n, &mut f);
        }
        t0 = t0.max(n);
        t1 = t1.min(f);
        if t0 > t1 {
            return false;
        }
    }
    true
}

enum RayHit {
    Miss,
    Hit,
    Grazing,
}

fn ray_triangle(p: [f64; 3], d: [f64; 3], c: &[[f64; 3]; 3]) -> RayHit {
    const EPS: f64 = 1e-10;
    let e1 = sub(c[1], c[0]);
    let e2 = sub(c[2], c[0]);
    let h = cross(d, e2);
    let det = dot(e1, h);
    let scale = dot(e1, e1).sqrt() * dot(e2, e2).sqrt();
    if det.abs() <= 1e-14 * scale {
        // Ray parallel to the triangle: grazing only if it lies in its plane.
        let n = cross(e1, e2);
        let nlen = dot(n, n).sqrt();
        if nlen == 0.0 || (dot(n, sub(p, c[0])) / nlen).abs() < 1e-9 {
            return RayHit::Grazing;
        }
        return RayHit::Miss;
    }
    let inv = 1.0 / det;
    let s = sub(p, c[0]);
    let u = inv * dot(s, h);
    let q = cross(s, e1);
    let v = inv * dot(d, q);
    let w = 1.0 - u - v;
    if u < -EPS || v < -EPS || w < -EPS {
        return RayHit::Miss;
    }
    let t = inv * dot(e2, q);
    if t < -EPS {
        return RayHit::Miss;
    }
    if t <= EPS {
        // The query is on the surface: treat as a plain hit decision on t > 0.
        return if t > 0.0 { RayHit::Hit } else { RayHit::Miss };
    }
    if u <= EPS || v <= EPS || w <= EPS {
        return RayHit::Grazing;
    }
    RayHit::Hit
}

/// Closest point on a triangle (Ericson's region test).
pub fn closest_on_triangle(p: [f64; 3], c: &[[f64; 3]; 3]) -> [f64; 3] {
    let [a, b, cc] = *c;
    let ab = sub(b, a);
    let ac = sub(cc, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let along =
        |o: [f64; 3], e: [f64; 3], t: f64| [o[0] + t * e[0], o[1] + t * e[1], o[2] + t * e[2]];
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return along(a, ab, d1 / (d1 - d3));
    }
    let cp = sub(p, cc);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return cc;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return along(a, ac, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return along(b, sub(cc, b), (d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    let (v, w) = (vb * denom, vc * denom);
    [0, 1, 2].map(|i| a[i] + v * ab[i] + w * ac[i])
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::primitives::{box_mesh, uv_sphere};

    #[test]
    fn closest_and_contains_match_analytic_and_brute_force() {
        let m = uv_sphere([1.0, 2.0, 3.0], 5.0, 64, 32).unwrap();
        let bvh = TriBvh::new(&m);
        for i in 0..200 {
            let f = i as f64;
            let p = [
                1.0 + 7.0 * (0.37 * f).sin(),
                2.0 + 7.0 * (0.61 * f).cos(),
                3.0 + 7.0 * (0.17 * f).sin(),
            ];
            let c = bvh.closest(p).unwrap();
            let brute = (0..m.triangles.len())
                .map(|t| {
                    let q = closest_on_triangle(p, &bvh.triangle(t as u32));
                    let d = sub(q, p);
                    dot(d, d).sqrt()
                })
                .fold(f64::INFINITY, f64::min);
            assert!((c.distance - brute).abs() < 1e-12);
            let r = dot(sub(p, [1.0, 2.0, 3.0]), sub(p, [1.0, 2.0, 3.0])).sqrt();
            if (r - 5.0).abs() > 0.1 {
                assert_eq!(bvh.contains(p), r < 5.0, "p={p:?} r={r}");
            }
        }
    }

    #[test]
    fn contains_on_grid_aligned_box_and_limits() {
        let m = box_mesh([0.0; 3], [2.0; 3]).unwrap();
        let bvh = TriBvh::new(&m);
        assert!(bvh.contains([1.0, 1.0, 1.0]));
        assert!(bvh.contains([0.5, 0.5, 1.5]));
        assert!(!bvh.contains([3.0, 1.0, 1.0]));
        assert!(!bvh.contains([1.0, -1.0, 1.0]));
        assert!(bvh.closest_within([5.0, 1.0, 1.0], 1.0).is_none());
        let mut out = vec![];
        bvh.query_box([1.9, 0.9, 0.9], [2.1, 1.1, 1.1], &mut out);
        assert!(!out.is_empty());
        assert!(TriBvh::new(&TriMesh::new()).closest([0.0; 3]).is_none());
    }
}
