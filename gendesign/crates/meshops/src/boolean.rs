//! `MeshBoolean` seam and its boolmesh backend. This is our own file; it calls
//! only boolmesh's public API (docs/decisions/stage-3-mvp-dependencies.md).
//!
//! Three behaviours of boolmesh 0.2.2 shape this adapter (measured; see the
//! tests and `crates/meshops/tests/boolean_interfaces.rs`):
//!
//! - An empty result comes back as `Err("empty pos matrix")`. It is mapped to an
//!   empty mesh.
//! - Faces that are *exactly* coplanar on an axis plane are resolved cleanly by
//!   its symbolic perturbation. Faces coplanar only to within round-off (any
//!   rotated frame) can leave zero-volume sheets, and a union can lose hundreds
//!   of mm3. [`yield_near_coplanar`] therefore moves the second operand's
//!   near-coplanar faces clear of the first operand, which stays exact.
//! - It iterates a `HashMap` with a per-process random seed while assembling
//!   faces, so the triangulation of flat regions differs between runs, and so
//!   does which redundant vertex it leaves on a straight crease (seen on the
//!   NEMA 17 part: x = 137.5 or 138 on one edge). The surface does not differ.
//!   [`drop_crease_vertices`] and [`canonical_flat_triangulation`], repeated
//!   until neither changes anything ([`canonicalize`]), make the output
//!   independent of that.
use crate::spatial::TriBvh;
use crate::{TriMesh, check, cross, dot, norm, sub};
use boolmesh::prelude::{Manifold, OpType, compute_boolean};
use std::collections::BTreeMap;

/// Booleans on closed oriented meshes. In every operation `a` is the exact
/// operand: `a`'s faces survive to within round-off, and `b` yields by a
/// sub-chord offset where the two are coplanar. Pass interface bodies as `a`.
pub trait MeshBoolean {
    fn union(&self, a: &TriMesh, b: &TriMesh) -> Result<TriMesh, String>;
    fn intersect(&self, a: &TriMesh, b: &TriMesh) -> Result<TriMesh, String>;
    fn subtract(&self, a: &TriMesh, b: &TriMesh) -> Result<TriMesh, String>;
}

/// The boolmesh backend. Results are in canonical order and bit-identical
/// between runs.
#[derive(Clone, Copy, Debug)]
pub struct Boolmesh {
    /// Multiple of the input coordinate f32 ulp (see [`coplanar_band`]) within
    /// which faces count as coplanar. Zero disables the mitigation.
    pub band_scale: f64,
}

impl Default for Boolmesh {
    fn default() -> Self {
        Self { band_scale: 1.0 }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Op {
    Union,
    Intersect,
    Subtract,
}

impl MeshBoolean for Boolmesh {
    fn union(&self, a: &TriMesh, b: &TriMesh) -> Result<TriMesh, String> {
        self.run(a, b, Op::Union)
    }
    fn intersect(&self, a: &TriMesh, b: &TriMesh) -> Result<TriMesh, String> {
        self.run(a, b, Op::Intersect)
    }
    fn subtract(&self, a: &TriMesh, b: &TriMesh) -> Result<TriMesh, String> {
        self.run(a, b, Op::Subtract)
    }
}

impl Boolmesh {
    fn run(&self, a: &TriMesh, b: &TriMesh, op: Op) -> Result<TriMesh, String> {
        match (a.triangles.is_empty(), b.triangles.is_empty(), op) {
            (true, true, _)
            | (true, _, Op::Intersect | Op::Subtract)
            | (_, true, Op::Intersect) => return Ok(TriMesh::new()),
            (true, false, Op::Union) => return Ok(b.clone()),
            (false, true, _) => return Ok(a.clone()),
            _ => {}
        }
        let band = coplanar_band(a, b) * self.band_scale;
        let yielded;
        let b = if band > 0.0 {
            // Union pushes `b` into `a`; the others push it out of `a`.
            let sign = if op == Op::Union { -1.0 } else { 1.0 };
            yielded = yield_near_coplanar(a, b, band, sign);
            &yielded
        } else {
            b
        };
        let ma = manifold(a)?;
        let mb = manifold(b)?;
        let kind = match op {
            Op::Union => OpType::Add,
            Op::Intersect => OpType::Intersect,
            Op::Subtract => OpType::Subtract,
        };
        let result = match guarded(|| compute_boolean(&ma, &mb, kind)) {
            Ok(r) => r,
            // boolmesh reports an empty result this way.
            Err(e) if e.ends_with("empty pos matrix") || e.ends_with("empty idx matrix") => {
                if op == Op::Union {
                    return Err(format!("BOOLEAN_FAILED: union came back empty ({e})"));
                }
                return Ok(TriMesh::new());
            }
            Err(e) => return Err(e),
        };
        let mesh = from_manifold(&result);
        let c = check(&mesh);
        if c.boundary_edges + c.nonmanifold_edges + c.misoriented_edges > 0 {
            return Err(format!(
                "BOOLEAN_OUTPUT_NOT_MANIFOLD: boundary={} nonmanifold={} misoriented={}",
                c.boundary_edges, c.nonmanifold_edges, c.misoriented_edges
            ));
        }
        Ok(mesh)
    }
}

/// `a` minus every body in `bodies`, or the union of all, in slice order.
pub fn subtract_all(
    backend: &dyn MeshBoolean,
    a: &TriMesh,
    bodies: &[&TriMesh],
) -> Result<TriMesh, String> {
    let mut out = a.clone();
    for b in bodies {
        out = backend.subtract(&out, b)?;
    }
    Ok(out)
}

pub fn union_all(backend: &dyn MeshBoolean, bodies: &[&TriMesh]) -> Result<TriMesh, String> {
    let mut out = TriMesh::new();
    for b in bodies {
        out = backend.union(&out, b)?;
    }
    Ok(out)
}

/// Volume of `a` intersect `b`; zero when they only touch.
pub fn overlap_volume(backend: &dyn MeshBoolean, a: &TriMesh, b: &TriMesh) -> Result<f64, String> {
    Ok(backend.intersect(a, b)?.signed_volume().abs())
}

fn guarded<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(format!("BOOLEAN_FAILED: {e}")),
        Err(p) => {
            let msg = p
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| p.downcast_ref::<&str>().copied())
                .unwrap_or("unknown panic");
            Err(format!("BOOLEAN_PANIC: {msg}"))
        }
    }
}

fn manifold(m: &TriMesh) -> Result<Manifold, String> {
    let c = check(m);
    if c.boundary_edges + c.nonmanifold_edges + c.misoriented_edges > 0 {
        return Err(format!(
            "BOOLEAN_INPUT_NOT_MANIFOLD: boundary={} nonmanifold={} misoriented={}",
            c.boundary_edges, c.nonmanifold_edges, c.misoriented_edges
        ));
    }
    // boolmesh welds by bit pattern, so normalize signed zero, and separate
    // distinct vertices that share a position (its own output can hold these
    // where two sheets touch), or the weld would break the topology.
    let scale = m
        .positions
        .iter()
        .flatten()
        .fold(1.0f64, |a, x| a.max(x.abs()));
    let mut seen: BTreeMap<[u64; 3], u32> = BTreeMap::new();
    let mut pos = Vec::with_capacity(3 * m.positions.len());
    for p in &m.positions {
        let mut q = p.map(|x| if x == 0.0 { 0.0 } else { x });
        let count = seen.entry(q.map(f64::to_bits)).or_insert(0);
        *count += 1;
        if *count > 1 {
            let offset = f64::from(*count - 1) * 1e-9 * scale;
            q = q.map(|x| x + offset);
        }
        pos.extend(q);
    }
    let idx: Vec<usize> = m.triangles.iter().flatten().map(|&v| v as usize).collect();
    guarded(|| Manifold::new(&pos, &idx))
}

fn from_manifold(r: &Manifold) -> TriMesh {
    let mut out = TriMesh::new();
    out.positions = r.ps.iter().map(|p| [p.x, p.y, p.z]).collect();
    for t in r.hs.as_chunks::<3>().0 {
        out.triangles
            .push([t[0].tail as u32, t[1].tail as u32, t[2].tail as u32]);
        out.tags.push(0);
    }
    canonicalize(&mut out);
    out
}

/// Bring a boolmesh result to a form that depends only on its surface. Whether
/// a crease vertex can be collapsed depends on the triangulation around it, and
/// boolmesh's triangulation varies between runs, so a vertex blocked in one run
/// may be free in another (seen on the NEMA 17 part: two triangles more or less
/// on the bed plane). Collapsing again after each canonical triangulation, until
/// nothing changes, removes such a vertex in every run. This is measured, not
/// proven: a crease vertex that stays blocked in the canonical triangulation
/// itself, but was freed by a lucky raw one, would still differ.
pub(crate) fn canonicalize(m: &mut TriMesh) {
    sort_vertices(m);
    // A collapse removes a vertex, so this ends; the bound is a backstop.
    for _ in 0..64 {
        let dropped = drop_crease_vertices(m);
        sort_vertices(m);
        canonical_flat_triangulation(m);
        if !dropped {
            break;
        }
    }
    sort_triangles(m);
}

/// Half-width within which `b` faces are treated as coplanar with `a` faces:
/// four f32 machine-epsilons of the largest coordinate, so a float32 STL's
/// rounding is covered (about 4e-5 mm at 100 mm).
pub fn coplanar_band(a: &TriMesh, b: &TriMesh) -> f64 {
    let scale = a
        .positions
        .iter()
        .chain(&b.positions)
        .flatten()
        .fold(0.0f64, |m, x| m.max(x.abs()));
    4.0 * f32::EPSILON as f64 * scale.max(1.0)
}

/// A face on an axis plane has one coordinate bit-identical at all corners.
fn exact_axis_plane(t: &[[f64; 3]; 3]) -> Option<(usize, f64)> {
    (0..3).find_map(|a| (t[0][a] == t[1][a] && t[1][a] == t[2][a]).then_some((a, t[0][a])))
}

/// Move `b`'s faces that lie within `band` of a coplanar `a` face by
/// `sign * 2 * band` along `a`'s outward normal, so they clear `a` by more than
/// the band. Faces exactly on the same axis plane are left for boolmesh, which
/// handles that case exactly.
///
/// `sign` is +1 for subtract and intersect (`b` retreats out of `a`, or, flush
/// from inside, overshoots past `a`'s face) and -1 for union (`b` sinks into
/// `a`). Either way `a`'s surface stays exact.
pub(crate) fn yield_near_coplanar(a: &TriMesh, b: &TriMesh, band: f64, sign: f64) -> TriMesh {
    let bvh = TriBvh::new(a);
    // Per vertex, the distinct plane normals it must clear. Normals of one
    // rounded plane differ slightly, so they cluster by angle: a vertex moves
    // once per plane, not once per triangle.
    let mut moves: BTreeMap<u32, Vec<[f64; 3]>> = BTreeMap::new();
    let mut hits = Vec::new();
    for tri in &b.triangles {
        let c = tri.map(|v| b.positions[v as usize]);
        let mut lo = c[0];
        let mut hi = c[0];
        for p in &c[1..] {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        for k in 0..3 {
            lo[k] -= band;
            hi[k] += band;
        }
        bvh.query_box(lo, hi, &mut hits);
        let n_b = cross(sub(c[1], c[0]), sub(c[2], c[0]));
        let len_b = norm(n_b);
        if len_b == 0.0 {
            continue;
        }
        for &h in &hits {
            let s = bvh.triangle(h);
            let n = cross(sub(s[1], s[0]), sub(s[2], s[0]));
            let len = norm(n);
            if len == 0.0 {
                continue;
            }
            let n = n.map(|x| x / len);
            if c.iter().any(|p| dot(n, sub(*p, s[0])).abs() > band) {
                continue;
            }
            if let (Some(x), Some(y)) = (exact_axis_plane(&s), exact_axis_plane(&c))
                && x == y
            {
                continue;
            }
            for &v in tri {
                let list = moves.entry(v).or_default();
                if !list.iter().any(|m| dot(*m, n) > 0.999) {
                    list.push(n);
                }
            }
        }
    }
    let mut out = b.clone();
    for (v, normals) in &moves {
        for n in normals {
            for (x, nk) in out.positions[*v as usize].iter_mut().zip(n) {
                *x += sign * 2.0 * band * nk;
            }
        }
    }
    out
}

/// Sort vertices lexicographically by position (exact duplicates keep their
/// relative order).
fn sort_vertices(m: &mut TriMesh) {
    let mut order: Vec<u32> = (0..m.positions.len() as u32).collect();
    order.sort_by(|&a, &b| {
        let (p, q) = (m.positions[a as usize], m.positions[b as usize]);
        (0..3)
            .map(|i| p[i].total_cmp(&q[i]))
            .find(|o| o.is_ne())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    let mut rank = vec![0u32; m.positions.len()];
    for (new, &old) in order.iter().enumerate() {
        rank[old as usize] = new as u32;
    }
    m.positions = order.iter().map(|&o| m.positions[o as usize]).collect();
    for t in &mut m.triangles {
        *t = t.map(|v| rank[v as usize]);
    }
}

fn sort_triangles(m: &mut TriMesh) {
    for t in &mut m.triangles {
        let low = (0..3).min_by_key(|&i| t[i]).unwrap_or(0);
        t.rotate_left(low);
    }
    m.triangles.sort_unstable();
}

/// True when the four points are coplanar: smallest tetrahedron altitude under
/// 1e-9 mm. Symmetric in its arguments' roles apart from round-off.
fn four_flat(p: [[f64; 3]; 4]) -> bool {
    let mut q = p;
    q.sort_by(|x, y| {
        (0..3)
            .map(|i| x[i].total_cmp(&y[i]))
            .find(|o| o.is_ne())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let vol = dot(sub(q[1], q[0]), cross(sub(q[2], q[0]), sub(q[3], q[0]))).abs();
    let area = [(0, 1, 2), (0, 1, 3), (0, 2, 3), (1, 2, 3)]
        .iter()
        .map(|&(i, j, k)| norm(cross(sub(q[j], q[i]), sub(q[k], q[i]))))
        .fold(0.0, f64::max);
    area == 0.0 || vol <= 1e-9 * area
}

fn angle_at(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let (u, v) = (sub(a, p), sub(b, p));
    norm(cross(u, v)).atan2(dot(u, v))
}

/// Remove every vertex that sits on a straight crease between two flat faces: it
/// shapes nothing, and which of them boolmesh keeps varies between runs. Collapses
/// such a vertex onto a neighbour along the crease when that folds nothing and
/// keeps the mesh manifold. The outer shape is unchanged. Expects `sort_vertices`
/// to have run. Works in passes, touching each neighbourhood once per pass, so
/// a collapse blocked by another candidate is retried after it.
/// Returns whether any vertex was removed.
fn drop_crease_vertices(m: &mut TriMesh) -> bool {
    /// Sine of the angle under which two directions count as the same.
    const SAME: f64 = 1e-10;
    let same_plane = |a: [f64; 3], b: [f64; 3]| dot(a, b) > 0.0 && norm(cross(a, b)) <= SAME;
    let mut any = false;
    loop {
        let unit_normal = |t: [u32; 3]| {
            let p = t.map(|v| m.positions[v as usize]);
            let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            let l = norm(n);
            (l > 0.0).then(|| n.map(|x| x / l))
        };
        let mut around: Vec<Vec<u32>> = vec![Vec::new(); m.positions.len()];
        for (i, t) in m.triangles.iter().enumerate() {
            for &v in t {
                around[v as usize].push(i as u32);
            }
        }
        let mut touched = vec![false; m.positions.len()];
        let mut dead = vec![false; m.triangles.len()];
        let mut changed: Vec<(u32, [u32; 3])> = Vec::new();
        'vertices: for v in 0..m.positions.len() as u32 {
            let tris = &around[v as usize];
            if touched[v as usize] || tris.len() < 4 {
                continue;
            }
            // Exactly two planes around the vertex.
            let mut planes: Vec<[f64; 3]> = Vec::new();
            let mut normals = Vec::with_capacity(tris.len());
            for &t in tris {
                let Some(n) = unit_normal(m.triangles[t as usize]) else {
                    continue 'vertices;
                };
                if !planes.iter().any(|&q| same_plane(q, n)) {
                    if planes.len() == 2 {
                        continue 'vertices;
                    }
                    planes.push(n);
                }
                normals.push(n);
            }
            if planes.len() != 2 {
                continue;
            }
            // Neighbours, and the edges where the two planes meet.
            let mut spokes: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
            for (k, &t) in tris.iter().enumerate() {
                for w in m.triangles[t as usize] {
                    if w != v {
                        spokes.entry(w).or_default().push(k);
                    }
                }
            }
            let mut crease = Vec::new();
            for (&w, on) in &spokes {
                let &[k0, k1] = on.as_slice() else {
                    continue 'vertices;
                };
                if !same_plane(normals[k0], normals[k1]) {
                    crease.push(w);
                }
            }
            let &[a, b] = crease.as_slice() else {
                continue;
            };
            let p = |i: u32| m.positions[i as usize];
            let (to_a, to_b) = (sub(p(a), p(v)), sub(p(b), p(v)));
            let scale = norm(to_a) * norm(to_b);
            if dot(to_a, to_b) >= 0.0 || norm(cross(to_a, to_b)) > SAME * scale {
                continue;
            }
            if spokes.keys().any(|&w| touched[w as usize]) {
                continue;
            }
            for target in [a, b] {
                // Link condition: only the two triangles on the edge share both ends.
                let shared = spokes
                    .keys()
                    .filter(|&&w| {
                        w != target
                            && around[target as usize]
                                .iter()
                                .any(|&t| m.triangles[t as usize].contains(&w))
                    })
                    .count();
                if shared != 2 {
                    continue;
                }
                let mut moved = Vec::new();
                let keeps_shape = tris.iter().zip(&normals).all(|(&t, &n)| {
                    let tri = m.triangles[t as usize];
                    if tri.contains(&target) {
                        return true;
                    }
                    let new = tri.map(|x| if x == v { target } else { x });
                    moved.push((t, new));
                    unit_normal(new).is_some_and(|q| same_plane(q, n))
                });
                if !keeps_shape {
                    continue;
                }
                for &t in tris {
                    if m.triangles[t as usize].contains(&target) {
                        dead[t as usize] = true;
                    }
                }
                changed.extend(moved);
                touched[v as usize] = true;
                for &w in spokes.keys() {
                    touched[w as usize] = true;
                }
                break;
            }
        }
        if changed.is_empty() && !dead.iter().any(|&d| d) {
            return any;
        }
        any = true;
        for (t, new) in changed {
            m.triangles[t as usize] = new;
        }
        let mut keep = dead.iter().map(|&d| !d);
        m.triangles.retain(|_| keep.next().unwrap_or(true));
        m.tags.truncate(m.triangles.len());
        m.compact();
    }
}

/// The vertices are canonical by now; only the diagonals inside flat
/// regions are not. Flip those to the constrained Delaunay triangulation, with
/// cocircular ties broken symbolically toward the lowest-ranked vertex. That
/// triangulation depends on the flat region's vertices and boundary only, so
/// the result does not depend on the starting diagonals. Expects `sort_vertices`
/// to have run, so a vertex index is a rank in position order.
fn canonical_flat_triangulation(m: &mut TriMesh) {
    // Edge -> incident triangles.
    let mut edges: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
    for (i, t) in m.triangles.iter().enumerate() {
        for e in 0..3 {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            edges
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push(i as u32);
        }
    }
    let mut work: Vec<(u32, u32)> = edges.keys().copied().collect();
    work.reverse();
    let mut budget = 200usize.saturating_mul(m.triangles.len()).max(1000);
    while let Some(edge) = work.pop() {
        if budget == 0 {
            break;
        }
        budget -= 1;
        let Some(incident) = edges.get(&edge) else {
            continue;
        };
        let &[t0, t1] = incident.as_slice() else {
            continue;
        };
        let (u, v) = edge;
        let opposite = |t: [u32; 3]| t.into_iter().find(|&x| x != u && x != v);
        let (ta, tb) = (m.triangles[t0 as usize], m.triangles[t1 as usize]);
        let (Some(c), Some(d)) = (opposite(ta), opposite(tb)) else {
            continue;
        };
        if c == d || edges.contains_key(&(c.min(d), c.max(d))) {
            continue;
        }
        let p = |i: u32| m.positions[i as usize];
        if !four_flat([p(u), p(v), p(c), p(d)]) {
            continue;
        }
        if !should_flip(u, v, c, d, &m.positions) {
            continue;
        }
        // Orient: t0 has u->v or v->u; rebuild with the same winding.
        let forward = (0..3).any(|e| ta[e] == u && ta[(e + 1) % 3] == v);
        let (x, y) = if forward { (u, v) } else { (v, u) };
        // t0 = (x, y, c), t1 = (y, x, d) => (c, x, d) and (d, y, c).
        let n0 = [c, x, d];
        let n1 = [d, y, c];
        m.triangles[t0 as usize] = n0;
        m.triangles[t1 as usize] = n1;
        edges.remove(&edge);
        edges.insert((c.min(d), c.max(d)), vec![t0, t1]);
        // Two side edges changed owner: (y, c) moved t0 -> t1; (x, d) t1 -> t0.
        let mut swap = |a: u32, b: u32, from: u32, to: u32| {
            if let Some(list) = edges.get_mut(&(a.min(b), a.max(b))) {
                for t in list.iter_mut() {
                    if *t == from {
                        *t = to;
                    }
                }
            }
        };
        swap(y, c, t0, t1);
        swap(x, d, t1, t0);
        for (a, b) in [(x, c), (y, c), (x, d), (y, d)] {
            work.push((a.min(b), a.max(b)));
        }
    }
}

/// Decide on the quad with diagonal (u, v) and opposite corners (c, d). The
/// decision depends only on the set of four points and which pairs are the
/// diagonals, never on which diagonal is present.
fn should_flip(u: u32, v: u32, c: u32, d: u32, ps: &[[f64; 3]]) -> bool {
    let p = |i: u32| ps[i as usize];
    // Strict convexity at u and v in the plane: required for the flip to be
    // valid, and also a function of the point set.
    let n = {
        let (n1, n2) = (
            cross(sub(p(v), p(u)), sub(p(c), p(u))),
            cross(sub(p(u), p(v)), sub(p(d), p(v))),
        );
        if norm(n1) >= norm(n2) { n1 } else { n2 }
    };
    let side = |a: u32, b: u32, x: u32| dot(n, cross(sub(p(b), p(a)), sub(p(x), p(a))));
    let (s1, s2) = (side(c, d, u), side(c, d, v));
    let scale = dot(n, n).sqrt() * dot(sub(p(c), p(d)), sub(p(c), p(d))).sqrt();
    let margin = 1e-9 * scale;
    let convex = (s1 > margin && s2 < -margin) || (s1 < -margin && s2 > margin);
    if !convex {
        return false;
    }
    // Keep the diagonal through the lowest-ranked vertex unless it is strictly
    // not locally Delaunay. Tie band covers round-off on cocircular quads.
    const TIE: f64 = 1e-9;
    let lowest = u.min(v).min(c).min(d);
    let (e0, e1, o0, o1) = if lowest == u || lowest == v {
        (u, v, c, d)
    } else {
        (c, d, u, v)
    };
    let excess =
        angle_at(p(o0), p(e0), p(e1)) + angle_at(p(o1), p(e0), p(e1)) - std::f64::consts::PI;
    let keep_lowest_diagonal = excess <= TIE;
    let present_is_lowest = e0 == u || e0 == v;
    keep_lowest_diagonal != present_is_lowest
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::primitives::box_mesh;

    /// A prism with one extra vertex on a long crease, as boolmesh can leave it.
    #[test]
    fn a_crease_vertex_is_removed_wherever_it_was_left() {
        let run = |x: f64| {
            let mut m = crate::primitives::box_mesh([0.0; 3], [10.0, 2.0, 3.0]).unwrap();
            let v = m.push_vertex([x, 2.0, 3.0]).unwrap();
            // Split the two triangles on the edge (0,2,3)..(10,2,3).
            let (a, b) = (6u32, 7u32);
            let on_edge: Vec<usize> = (0..m.triangles.len())
                .filter(|&i| m.triangles[i].contains(&a) && m.triangles[i].contains(&b))
                .collect();
            assert_eq!(on_edge.len(), 2);
            for i in on_edge {
                let t = m.triangles[i];
                let e = (0..3).find(|&e| {
                    let (p, q) = (t[e], t[(e + 1) % 3]);
                    (p == a && q == b) || (p == b && q == a)
                });
                let e = e.unwrap();
                let (p, q, c) = (t[e], t[(e + 1) % 3], t[(e + 2) % 3]);
                m.triangles[i] = [p, v, c];
                m.push_triangle([v, q, c], 0);
            }
            assert_eq!(check(&m).boundary_edges, 0);
            canonicalize(&mut m);
            m
        };
        let (m, n) = (run(3.0), run(7.5));
        assert_eq!(m.positions.len(), 8);
        assert_eq!(m.triangles.len(), 12);
        assert_eq!(m.positions, n.positions);
        assert_eq!(m.triangles, n.triangles);
        assert!((check(&m).volume - 60.0).abs() < 1e-12);
    }

    #[test]
    fn empty_and_invalid_inputs_are_handled() {
        let b = Boolmesh::default();
        let cube = box_mesh([0.0; 3], [1.0; 3]).unwrap();
        let empty = TriMesh::new();
        assert_eq!(b.union(&empty, &cube).unwrap(), cube);
        assert_eq!(b.subtract(&cube, &empty).unwrap(), cube);
        assert!(b.intersect(&cube, &empty).unwrap().triangles.is_empty());
        assert!(b.subtract(&empty, &cube).unwrap().triangles.is_empty());

        let far = box_mesh([5.0; 3], [6.0; 3]).unwrap();
        assert!(b.intersect(&cube, &far).unwrap().triangles.is_empty());
        assert!(b.subtract(&cube, &cube).unwrap().triangles.is_empty());
        let sum = b.union(&cube, &far).unwrap();
        assert!((sum.signed_volume() - 2.0).abs() < 1e-12);

        let mut open = cube.clone();
        open.triangles.pop();
        open.tags.pop();
        assert!(b.union(&open, &far).unwrap_err().contains("NOT_MANIFOLD"));
        let mut nan = cube.clone();
        nan.positions[0][0] = f64::NAN;
        assert!(b.union(&nan, &far).is_err());
    }
}
