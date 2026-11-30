//! Edge collapse on closed manifold meshes: QEM decimation with a geometric
//! error bound, and sliver cleanup by collapsing short edges. Both refuse any
//! collapse that fails the link condition, so a closed manifold stays one.
use crate::{TriMesh, check, cross, dot, norm, sub};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// Decimation limits.
#[derive(Clone, Copy, Debug)]
pub struct DecimateOptions {
    /// Stop as soon as the mesh has at most this many triangles.
    pub max_triangles: usize,
    /// No collapse whose quadric distance exceeds this: the root of the summed
    /// squared distances to all planes merged into the vertex (mm). That bounds
    /// the distance to each of those planes, so it is conservative on curved
    /// surfaces, and the triangle target may then be missed.
    pub max_error: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DecimateReport {
    pub triangles_before: usize,
    pub triangles_after: usize,
    pub collapses: usize,
    /// Largest quadric distance of any accepted collapse.
    pub max_error: f64,
    /// False when the error bound or topology stopped it above `max_triangles`.
    pub reached_target: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CleanupReport {
    pub collapsed_edges: usize,
    pub short_edges_remaining: usize,
}

struct Work<'a> {
    positions: Vec<[f64; 3]>,
    triangles: Vec<[u32; 3]>,
    tags: &'a [u32],
    alive: Vec<bool>,
    around: Vec<Vec<u32>>,
    locked: Vec<bool>,
    alive_count: usize,
}

impl<'a> Work<'a> {
    fn new(mesh: &'a TriMesh, locked: Option<&[bool]>) -> Result<Self, String> {
        let c = check(mesh);
        if c.boundary_edges + c.nonmanifold_edges + c.misoriented_edges + c.nonmanifold_vertices > 0
        {
            return Err(format!(
                "COLLAPSE_INPUT_NOT_MANIFOLD: boundary={} edges={} misoriented={} vertices={}",
                c.boundary_edges, c.nonmanifold_edges, c.misoriented_edges, c.nonmanifold_vertices
            ));
        }
        let nv = mesh.positions.len();
        if let Some(l) = locked
            && l.len() != nv
        {
            return Err(format!("COLLAPSE_MASK_LENGTH: {} != {nv}", l.len()));
        }
        let mut around = vec![Vec::new(); nv];
        for (t, tri) in mesh.triangles.iter().enumerate() {
            for &v in tri {
                around[v as usize].push(t as u32);
            }
        }
        Ok(Self {
            positions: mesh.positions.clone(),
            triangles: mesh.triangles.clone(),
            tags: &mesh.tags,
            alive: vec![true; mesh.triangles.len()],
            around,
            locked: locked.map_or_else(|| vec![false; nv], <[bool]>::to_vec),
            alive_count: mesh.triangles.len(),
        })
    }

    fn neighbours(&self, v: u32, out: &mut Vec<u32>) {
        out.clear();
        for &t in &self.around[v as usize] {
            out.extend(self.triangles[t as usize].iter().filter(|&&x| x != v));
        }
        out.sort_unstable();
        out.dedup();
    }

    /// The link condition: the common neighbours of u and v are exactly the two
    /// apexes of the edge's triangles, and the collapse leaves a real polyhedron.
    fn link_ok(&self, u: u32, v: u32) -> bool {
        let shared = self.around[u as usize]
            .iter()
            .filter(|&&t| self.triangles[t as usize].contains(&v))
            .count();
        if shared != 2 {
            return false;
        }
        let (mut nu, mut nv) = (Vec::new(), Vec::new());
        self.neighbours(u, &mut nu);
        self.neighbours(v, &mut nv);
        let common = nu.iter().filter(|x| nv.binary_search(x).is_ok()).count();
        // Other vertices around the merged vertex (excluding u and v themselves).
        let total = nu.len() + nv.len() - common - 2;
        common == 2 && total >= 3
    }

    /// Would moving u and v to `p` flip or degenerate a surviving triangle?
    /// `min_cos` limits the normal change; triangles under `sliver` height are
    /// exempt from the flip test because their normals are noise.
    fn placement_ok(&self, u: u32, v: u32, p: [f64; 3], min_cos: f64, sliver: f64) -> bool {
        for w in [u, v] {
            for &t in &self.around[w as usize] {
                let tri = self.triangles[t as usize];
                if tri.contains(&u) && tri.contains(&v) {
                    continue;
                }
                let old = tri.map(|x| self.positions[x as usize]);
                let new = tri.map(|x| {
                    if x == u || x == v {
                        p
                    } else {
                        self.positions[x as usize]
                    }
                });
                let nn = cross(sub(new[1], new[0]), sub(new[2], new[0]));
                let lnew = norm(nn);
                if lnew == 0.0 {
                    return false;
                }
                let no = cross(sub(old[1], old[0]), sub(old[2], old[0]));
                let lold = norm(no);
                let longest = [(0, 1), (1, 2), (2, 0)]
                    .iter()
                    .map(|&(a, b)| norm(sub(old[a], old[b])))
                    .fold(0.0, f64::max);
                if longest > 0.0 && lold / longest <= sliver {
                    continue;
                }
                if dot(nn, no) < min_cos * lnew * lold {
                    return false;
                }
            }
        }
        true
    }

    /// Merge v into u at position p.
    fn collapse(&mut self, u: u32, v: u32, p: [f64; 3]) {
        self.positions[u as usize] = p;
        let list = std::mem::take(&mut self.around[v as usize]);
        for t in list {
            if !self.alive[t as usize] {
                continue;
            }
            let tri = &mut self.triangles[t as usize];
            if tri.contains(&u) {
                self.alive[t as usize] = false;
                self.alive_count -= 1;
            } else {
                for x in tri.iter_mut() {
                    if *x == v {
                        *x = u;
                    }
                }
                self.around[u as usize].push(t);
            }
        }
        let alive = &self.alive;
        self.around[u as usize].retain(|&t| alive[t as usize]);
        self.around[u as usize].sort_unstable();
        self.locked[u as usize] |= self.locked[v as usize];
    }

    fn finish(self) -> TriMesh {
        let mut m = TriMesh::new();
        m.positions = self.positions;
        for (t, tri) in self.triangles.iter().enumerate() {
            if self.alive[t] {
                m.push_triangle(*tri, self.tags.get(t).copied().unwrap_or(0));
            }
        }
        m.compact();
        m
    }
}

#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);

impl Quadric {
    fn plane(n: [f64; 3], d: f64) -> Self {
        Quadric([
            n[0] * n[0],
            n[0] * n[1],
            n[0] * n[2],
            n[0] * d,
            n[1] * n[1],
            n[1] * n[2],
            n[1] * d,
            n[2] * n[2],
            n[2] * d,
            d * d,
        ])
    }
    fn add(&mut self, o: &Quadric) {
        for i in 0..10 {
            self.0[i] += o.0[i];
        }
    }
    fn value(&self, p: [f64; 3]) -> f64 {
        let q = &self.0;
        (q[0] * p[0] * p[0]
            + 2.0 * q[1] * p[0] * p[1]
            + 2.0 * q[2] * p[0] * p[2]
            + 2.0 * q[3] * p[0]
            + q[4] * p[1] * p[1]
            + 2.0 * q[5] * p[1] * p[2]
            + 2.0 * q[6] * p[1]
            + q[7] * p[2] * p[2]
            + 2.0 * q[8] * p[2]
            + q[9])
            .max(0.0)
    }
    fn optimum(&self) -> Option<[f64; 3]> {
        let q = &self.0;
        let (a, b, c, e, f, h) = (q[0], q[1], q[2], q[4], q[5], q[7]);
        let det = a * (e * h - f * f) - b * (b * h - f * c) + c * (b * f - e * c);
        let scale = (a * a + e * e + h * h).sqrt();
        if det.abs() <= 1e-6 * scale * scale * scale || scale == 0.0 {
            return None;
        }
        let (r0, r1, r2) = (-q[3], -q[6], -q[8]);
        Some([
            (r0 * (e * h - f * f) - b * (r1 * h - f * r2) + c * (r1 * f - e * r2)) / det,
            (a * (r1 * h - f * r2) - r0 * (b * h - f * c) + c * (b * r2 - r1 * c)) / det,
            (a * (e * r2 - r1 * f) - b * (b * r2 - r1 * c) + r0 * (b * f - e * c)) / det,
        ])
    }
}

struct Candidate {
    cost: f64,
    u: u32,
    v: u32,
    stamp_u: u32,
    stamp_v: u32,
    p: [f64; 3],
}

impl PartialEq for Candidate {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Candidate {}
impl PartialOrd for Candidate {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Candidate {
    fn cmp(&self, o: &Self) -> Ordering {
        // Max-heap: smallest cost, then lowest indices, first.
        o.cost
            .total_cmp(&self.cost)
            .then(o.u.cmp(&self.u))
            .then(o.v.cmp(&self.v))
            .then(o.stamp_u.cmp(&self.stamp_u))
            .then(o.stamp_v.cmp(&self.stamp_v))
    }
}

fn candidate(w: &Work, q: &[Quadric], stamps: &[u32], a: u32, b: u32) -> Option<Candidate> {
    let (u, v) = (a.min(b), a.max(b));
    let (lu, lv) = (w.locked[u as usize], w.locked[v as usize]);
    if lu && lv {
        return None;
    }
    let (pu, pv) = (w.positions[u as usize], w.positions[v as usize]);
    let mut sum = q[u as usize];
    sum.add(&q[v as usize]);
    let p = if lu {
        pu
    } else if lv {
        pv
    } else {
        let mid = [0, 1, 2].map(|i| 0.5 * (pu[i] + pv[i]));
        let mut best = (sum.value(mid), mid);
        let mut consider = |c: [f64; 3]| {
            let e = sum.value(c);
            if e < best.0 {
                best = (e, c);
            }
        };
        consider(pu);
        consider(pv);
        if let Some(o) = sum.optimum() {
            // An optimum far from the edge is an ill-conditioned one.
            let len = norm(sub(pu, pv));
            if norm(sub(o, mid)) <= 2.0 * len {
                consider(o);
            }
        }
        best.1
    };
    Some(Candidate {
        cost: sum.value(p),
        u,
        v,
        stamp_u: stamps[u as usize],
        stamp_v: stamps[v as usize],
        p,
    })
}

/// QEM decimation down to `max_triangles` within `max_error`. Input must be a
/// closed manifold; so is the output. Vertices with `locked[v]` keep their
/// position. Deterministic.
pub fn decimate(
    mesh: &TriMesh,
    options: DecimateOptions,
    locked: Option<&[bool]>,
) -> Result<(TriMesh, DecimateReport), String> {
    let mut report = DecimateReport {
        triangles_before: mesh.triangles.len(),
        ..Default::default()
    };
    let mut w = Work::new(mesh, locked)?;
    if w.alive_count <= options.max_triangles {
        report.triangles_after = w.alive_count;
        report.reached_target = true;
        return Ok((mesh.clone(), report));
    }
    let bound = options.max_error * options.max_error;
    let mut q = vec![Quadric::default(); mesh.positions.len()];
    for tri in &mesh.triangles {
        let [a, b, c] = tri.map(|v| mesh.positions[v as usize]);
        let n = cross(sub(b, a), sub(c, a));
        let l = norm(n);
        if l == 0.0 {
            continue;
        }
        let n = n.map(|x| x / l);
        let plane = Quadric::plane(n, -dot(n, a));
        for &v in tri {
            q[v as usize].add(&plane);
        }
    }
    let mut stamps = vec![0u32; mesh.positions.len()];
    let mut heap = BinaryHeap::new();
    let mut edges: Vec<(u32, u32)> = Vec::with_capacity(3 * mesh.triangles.len());
    for t in &mesh.triangles {
        for e in 0..3 {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            if a < b {
                edges.push((a, b));
            }
        }
    }
    edges.sort_unstable();
    for (a, b) in edges {
        if let Some(c) = candidate(&w, &q, &stamps, a, b)
            && c.cost <= bound
        {
            heap.push(c);
        }
    }
    let mut nb = Vec::new();
    while w.alive_count > options.max_triangles {
        let Some(c) = heap.pop() else { break };
        if c.cost > bound {
            break;
        }
        if c.stamp_u != stamps[c.u as usize] || c.stamp_v != stamps[c.v as usize] {
            continue;
        }
        if !w.link_ok(c.u, c.v) || !w.placement_ok(c.u, c.v, c.p, 0.2, 0.0) {
            continue;
        }
        w.collapse(c.u, c.v, c.p);
        let qv = q[c.v as usize];
        q[c.u as usize].add(&qv);
        stamps[c.u as usize] += 1;
        stamps[c.v as usize] += 1;
        report.collapses += 1;
        report.max_error = report.max_error.max(c.cost.sqrt());
        w.neighbours(c.u, &mut nb);
        for &x in &nb {
            stamps[x as usize] += 1;
        }
        // Everything touching the changed neighbours' rings is now stale.
        let mut stale: Vec<(u32, u32)> = Vec::new();
        let mut ring = Vec::new();
        for &x in &nb {
            w.neighbours(x, &mut ring);
            for &y in &ring {
                stale.push((x.min(y), x.max(y)));
            }
        }
        stale.sort_unstable();
        stale.dedup();
        for (a, b) in stale {
            if let Some(cand) = candidate(&w, &q, &stamps, a, b)
                && cand.cost <= bound
            {
                heap.push(cand);
            }
        }
    }
    report.triangles_after = w.alive_count;
    report.reached_target = w.alive_count <= options.max_triangles;
    Ok((w.finish(), report))
}

/// Collapse edges shorter than `min_length`, shortest first, keeping a closed
/// manifold. The merged vertex takes an endpoint's exact position (a locked one
/// if any). `short_edges_remaining` reports edges the link condition or a
/// locked pair kept. Deterministic.
pub fn collapse_short_edges(
    mesh: &TriMesh,
    min_length: f64,
    locked: Option<&[bool]>,
) -> Result<(TriMesh, CleanupReport), String> {
    let mut w = Work::new(mesh, locked)?;
    let mut report = CleanupReport::default();
    loop {
        // One sweep over the current short edges; collapses change neighbours,
        // so re-collect until a sweep makes no progress.
        let mut short: Vec<(f64, u32, u32)> = Vec::new();
        for (t, tri) in w.triangles.iter().enumerate() {
            if !w.alive[t] {
                continue;
            }
            for e in 0..3 {
                let (a, b) = (tri[e], tri[(e + 1) % 3]);
                if a < b {
                    let l = norm(sub(w.positions[a as usize], w.positions[b as usize]));
                    if l < min_length {
                        short.push((l, a, b));
                    }
                }
            }
        }
        short.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
        report.short_edges_remaining = short.len();
        let mut progress = false;
        let mut gone = vec![false; w.positions.len()];
        for &(_, a, b) in &short {
            if gone[a as usize] || gone[b as usize] {
                continue;
            }
            let (la, lb) = (w.locked[a as usize], w.locked[b as usize]);
            if la && lb {
                continue;
            }
            // Keep the locked endpoint, else the lower index.
            let (keep, drop) = if lb { (b, a) } else { (a, b) };
            let p = w.positions[keep as usize];
            if !w.link_ok(keep, drop) || !w.placement_ok(keep, drop, p, 0.0, min_length) {
                continue;
            }
            w.collapse(keep, drop, p);
            gone[drop as usize] = true;
            report.collapsed_edges += 1;
            progress = true;
        }
        if !progress {
            break;
        }
    }
    Ok((w.finish(), report))
}

/// A triangle lower than this (mm) has no real height once rounded to f32.
const FLAT_HEIGHT: f64 = 1e-7;
/// [`float32_safe`] only flips for this many passes before it also collapses.
const FLIP_ONLY_PASSES: usize = 3;

/// What [`float32_safe`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Float32Report {
    pub collapsed_edges: usize,
    /// Of `collapsed_edges`, those that removed the middle of a flat triangle.
    pub flat_collapses: usize,
    pub flipped_edges: usize,
    pub nudged_vertices: usize,
    pub passes: usize,
}

/// Make a closed manifold survive being written as float32. Its vertices are
/// rounded to f32 (the exact values STL will hold, and 3MF should too); edges
/// that round to nothing are collapsed, triangles that round flat are removed by
/// flipping their longest edge, and non-adjacent vertices that round to the same
/// point move one f32 step apart so a read-back weld cannot fuse them. The
/// result, passed through `f32` and welded, equals itself. Any vertex moves by
/// at most a few f32 steps (under 2e-5 mm at 100 mm), or by an edge under
/// `min_edge` when it is collapsed.
///
/// A chain of nearly collinear vertices (a crease cut by a boolean, rounded to
/// f32) can pass a flat triangle along for ever: each flip makes the next one.
/// So from pass [`FLIP_ONLY_PASSES`] on, a flat triangle's middle vertex is
/// instead collapsed along its shortest edge, if that edge is at most
/// `max_flat_edge`; it stays on the line through the triangle.
///
/// Fails rather than returning a mesh that is not closed. Deterministic.
pub fn float32_safe(
    mesh: &TriMesh,
    min_edge: f64,
    max_flat_edge: f64,
) -> Result<(TriMesh, Float32Report), String> {
    let mut report = Float32Report::default();
    let (mut m, r) = collapse_short_edges(mesh, min_edge, None)?;
    report.collapsed_edges += r.collapsed_edges;
    for pass in 1..=32 {
        report.passes = pass;
        for p in &mut m.positions {
            *p = p.map(|x| x as f32 as f64);
        }
        let (next, mut r) = collapse_zero_edges(&m)?;
        m = next;
        if pass > FLIP_ONLY_PASSES {
            let (next, flat) = collapse_flat_triangles(&m, max_flat_edge)?;
            m = next;
            report.flat_collapses += flat;
            r += flat;
        }
        report.collapsed_edges += r;
        let flips = flip_flat_triangles(&mut m);
        report.flipped_edges += flips;
        let nudged = separate_duplicates(&mut m);
        report.nudged_vertices += nudged;
        let c = check(&m);
        if flips == 0 && nudged == 0 && r == 0 {
            if !c.watertight {
                return Err(format!("FLOAT32_NOT_CLEAN: {c:?}"));
            }
            return Ok((m, report));
        }
    }
    Err(format!(
        "FLOAT32_DID_NOT_SETTLE: {report:?}; triangles too flat to write as float32 remain, and \
         their edges are over {max_flat_edge} mm; try another max_triangles or smooth_passes"
    ))
}

/// Remove the middle vertex of each triangle with no real height, by collapsing
/// it along the triangle's shortest edge (which always holds the middle vertex)
/// when that edge is at most `max_edge`. Returns the number of collapses.
fn collapse_flat_triangles(mesh: &TriMesh, max_edge: f64) -> Result<(TriMesh, usize), String> {
    let mut w = Work::new(mesh, None)?;
    let mut gone = vec![false; w.positions.len()];
    let mut done = 0;
    for t in 0..w.triangles.len() {
        if !w.alive[t] {
            continue;
        }
        let tri = w.triangles[t];
        if tri.iter().any(|&v| gone[v as usize]) {
            continue;
        }
        let p = tri.map(|v| w.positions[v as usize]);
        let lens = [
            norm(sub(p[0], p[1])),
            norm(sub(p[1], p[2])),
            norm(sub(p[2], p[0])),
        ];
        let long = (0..3).fold(0, |b, i| if lens[i] > lens[b] { i } else { b });
        let area2 = norm(cross(sub(p[1], p[0]), sub(p[2], p[0])));
        if lens[long] == 0.0 || area2 / lens[long] >= FLAT_HEIGHT {
            continue;
        }
        let short = (0..3).fold(0, |b, i| if lens[i] < lens[b] { i } else { b });
        if lens[short] > max_edge {
            continue;
        }
        // The middle vertex is opposite the longest edge.
        let middle = tri[(long + 2) % 3];
        let (a, b) = (tri[short], tri[(short + 1) % 3]);
        let keep = if a == middle { b } else { a };
        let at = w.positions[keep as usize];
        if !w.link_ok(keep, middle) || !w.placement_ok(keep, middle, at, 0.0, FLAT_HEIGHT) {
            continue;
        }
        w.collapse(keep, middle, at);
        gone[middle as usize] = true;
        done += 1;
    }
    Ok((w.finish(), done))
}

/// Collapse adjacent vertices at the same position. New flat triangles are
/// tolerated here; [`flip_flat_triangles`] handles them next.
fn collapse_zero_edges(mesh: &TriMesh) -> Result<(TriMesh, usize), String> {
    let mut w = Work::new(mesh, None)?;
    let mut done = 0;
    let mut progress = true;
    while progress {
        progress = false;
        let mut zero: Vec<(u32, u32)> = Vec::new();
        for (t, tri) in w.triangles.iter().enumerate() {
            if !w.alive[t] {
                continue;
            }
            for e in 0..3 {
                let (a, b) = (tri[e], tri[(e + 1) % 3]);
                if a < b && w.positions[a as usize] == w.positions[b as usize] {
                    zero.push((a, b));
                }
            }
        }
        zero.sort_unstable();
        let mut gone = vec![false; w.positions.len()];
        for (a, b) in zero {
            if gone[a as usize] || gone[b as usize] || !w.link_ok(a, b) {
                continue;
            }
            let p = w.positions[a as usize];
            w.collapse(a, b, p);
            gone[b as usize] = true;
            done += 1;
            progress = true;
        }
    }
    Ok((w.finish(), done))
}

/// Flip the longest edge of each triangle with no real height. Returns the
/// number of flips.
fn flip_flat_triangles(m: &mut TriMesh) -> usize {
    let mut edges: std::collections::BTreeMap<(u32, u32), Vec<u32>> = Default::default();
    for (i, t) in m.triangles.iter().enumerate() {
        for e in 0..3 {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            edges
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push(i as u32);
        }
    }
    let mut flips = 0;
    let mut touched = vec![false; m.triangles.len()];
    for t0 in 0..m.triangles.len() {
        if touched[t0] {
            continue;
        }
        let tri = m.triangles[t0];
        let p = tri.map(|v| m.positions[v as usize]);
        let lens = [
            norm(sub(p[0], p[1])),
            norm(sub(p[1], p[2])),
            norm(sub(p[2], p[0])),
        ];
        let long = (0..3).fold(0, |b, i| if lens[i] > lens[b] { i } else { b });
        let area2 = norm(cross(sub(p[1], p[0]), sub(p[2], p[0])));
        if lens[long] == 0.0 || area2 / lens[long] >= FLAT_HEIGHT {
            continue;
        }
        let (x, y, c) = (tri[long], tri[(long + 1) % 3], tri[(long + 2) % 3]);
        let key = (x.min(y), x.max(y));
        let Some(&t1) = edges
            .get(&key)
            .and_then(|l| l.iter().find(|&&o| o != t0 as u32))
        else {
            continue;
        };
        if touched[t1 as usize] {
            continue;
        }
        let other = m.triangles[t1 as usize];
        let Some(d) = other.into_iter().find(|&v| v != x && v != y) else {
            continue;
        };
        if c == d || edges.contains_key(&(c.min(d), c.max(d))) {
            continue;
        }
        m.triangles[t0] = [c, x, d];
        m.triangles[t1 as usize] = [d, y, c];
        touched[t0] = true;
        touched[t1 as usize] = true;
        // Keep the map right for the checks later in this sweep.
        edges.remove(&key);
        edges.insert((c.min(d), c.max(d)), vec![t0 as u32, t1]);
        let mut swap = |a: u32, b: u32, from: u32, to: u32| {
            if let Some(list) = edges.get_mut(&(a.min(b), a.max(b))) {
                for v in list.iter_mut() {
                    if *v == from {
                        *v = to;
                    }
                }
            }
        };
        swap(y, c, t0 as u32, t1);
        swap(x, d, t1, t0 as u32);
        flips += 1;
    }
    flips
}

/// Move later vertices sharing a position with an earlier one up one f32 step
/// in x until unique. Returns the number moved.
fn separate_duplicates(m: &mut TriMesh) -> usize {
    let mut seen: std::collections::BTreeSet<[u64; 3]> = Default::default();
    let mut moved = 0;
    for p in &mut m.positions {
        let mut key = p.map(|x| (x + 0.0).to_bits());
        if seen.contains(&key) {
            moved += 1;
            while seen.contains(&key) {
                p[0] = (p[0] as f32).next_up() as f64;
                key = p.map(|x| (x + 0.0).to_bits());
            }
        }
        seen.insert(key);
    }
    moved
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::primitives::{box_mesh, cylinder, uv_sphere};
    use crate::spatial::TriBvh;

    fn manifold(m: &TriMesh) {
        let c = check(m);
        assert!(c.watertight, "{c:?}");
    }

    #[test]
    fn decimate_sphere_within_bound_and_deterministic() {
        let m = uv_sphere([0.0; 3], 10.0, 256, 128).unwrap();
        let opts = DecimateOptions {
            max_triangles: 6000,
            max_error: 0.1,
        };
        let (d, r) = decimate(&m, opts, None).unwrap();
        manifold(&d);
        assert!(r.reached_target && d.triangles.len() <= 6000, "{r:?}");
        assert!((d.signed_volume() / m.signed_volume() - 1.0).abs() < 0.01);
        // Real surface deviation, both ways, against the bound.
        let (a, b) = (TriBvh::new(&m), TriBvh::new(&d));
        let dev = d
            .positions
            .iter()
            .map(|p| a.closest(*p).unwrap().distance)
            .chain(m.positions.iter().map(|p| b.closest(*p).unwrap().distance))
            .fold(0.0, f64::max);
        assert!(dev <= 0.1, "deviation {dev}");
        let (d2, _) = decimate(&m, opts, None).unwrap();
        assert_eq!(d, d2);
    }

    #[test]
    fn error_bound_stops_it_and_flat_box_cannot_collapse_corners() {
        let m = uv_sphere([0.0; 3], 10.0, 64, 32).unwrap();
        let (d, r) = decimate(
            &m,
            DecimateOptions {
                max_triangles: 10,
                max_error: 0.01,
            },
            None,
        )
        .unwrap();
        manifold(&d);
        assert!(!r.reached_target && r.max_error <= 0.01, "{r:?}");
        let cube = box_mesh([0.0; 3], [1.0; 3]).unwrap();
        let (d, _) = decimate(
            &cube,
            DecimateOptions {
                max_triangles: 4,
                max_error: 1e-6,
            },
            None,
        )
        .unwrap();
        assert_eq!(d.triangles.len(), 12);
    }

    #[test]
    fn locks_hold_and_open_meshes_are_refused() {
        let m = cylinder([0.0; 3], [0.0, 0.0, 20.0], 5.0, 0.01).unwrap();
        let locked: Vec<bool> = m.positions.iter().map(|p| p[2] == 0.0).collect();
        let keep: Vec<[f64; 3]> = m
            .positions
            .iter()
            .copied()
            .filter(|p| p[2] == 0.0)
            .collect();
        let (d, _) = decimate(
            &m,
            DecimateOptions {
                max_triangles: 20,
                max_error: 2.0,
            },
            Some(&locked),
        )
        .unwrap();
        manifold(&d);
        for p in keep {
            assert!(d.positions.contains(&p), "{p:?} moved");
        }
        let mut open = box_mesh([0.0; 3], [1.0; 3]).unwrap();
        open.triangles.pop();
        open.tags.pop();
        assert!(collapse_short_edges(&open, 0.1, None).is_err());
    }

    #[test]
    fn collapses_short_edges_and_keeps_manifold() {
        let mut m = uv_sphere([0.0; 3], 10.0, 32, 16).unwrap();
        // Split nothing: move a neighbour close to create a very short edge.
        let (a, b) = (m.triangles[0][1], m.triangles[0][2]);
        let pa = m.positions[a as usize];
        let pb = m.positions[b as usize];
        m.positions[b as usize] = [0, 1, 2].map(|i| pa[i] + 1e-7 * (pb[i] - pa[i]));
        let (out, r) = collapse_short_edges(&m, 1e-5, None).unwrap();
        manifold(&out);
        assert_eq!(r.collapsed_edges, 1);
        assert_eq!(out.triangles.len(), m.triangles.len() - 2);
        let (out2, r2) = collapse_short_edges(&out, 1e-5, None).unwrap();
        assert_eq!(r2.collapsed_edges, 0);
        assert_eq!(out, out2);
        // Locked endpoint wins.
        let mut locked = vec![false; m.positions.len()];
        locked[b as usize] = true;
        let keep = m.positions[b as usize];
        let (out, _) = collapse_short_edges(&m, 1e-5, Some(&locked)).unwrap();
        assert!(out.positions.contains(&keep));
    }
}
