//! Explicit-tolerance tagged surface export for experimental study captures.
use crate::{IoError, MeshObject, Result, threemf, write_3mf};
use solidcraft_doc::ModelState;

/// Tolerance is an explicit millimetre chord parameter; the tessellator's
/// behavior is not a certified global CAD-distance bound.
pub fn tagged_surface(state: &ModelState, tolerance_mm: f64) -> Result<Vec<u8>> {
    if !tolerance_mm.is_finite() || !(0.00025..=1.0).contains(&tolerance_mm) {
        return Err(IoError::Invalid("study tessellation tolerance must be 0.00025..=1 mm".into()));
    }
    if state.bodies.is_empty() || state.bodies.len() > 1024 {
        return Err(IoError::Invalid("study body count invalid".into()));
    }
    let mut objects = Vec::with_capacity(state.bodies.len());
    let mut total_triangles = 0usize;
    for body in &state.bodies {
        // The chord tolerance alone, as the earlier `tessellate(tol)` gave.
        let mesh = body.body.mesh(&solidcraft_kernel::MeshTolerance::chord(tolerance_mm))?;
        if mesh.triangles.len() != mesh.tri_face.len()
            || mesh.triangles.is_empty()
            || mesh.triangles.len() > 2_000_000
            || mesh.positions.len() > 1_000_000
        {
            return Err(IoError::Invalid("study tessellation tags or size invalid".into()));
        }
        let faces = u32::try_from(body.body.face_count()).map_err(|_| IoError::Invalid("too many faces".into()))?;
        if faces == 0 || mesh.tri_face.iter().any(|&face| face >= faces) {
            return Err(IoError::Invalid("study tessellation face tag invalid".into()));
        }
        // The mesher leaves out a face it cannot mesh; a study surface must cover every face.
        let mut meshed = vec![false; faces as usize];
        for &face in &mesh.tri_face {
            meshed[face as usize] = true;
        }
        if meshed.contains(&false) {
            return Err(IoError::Invalid("study tessellation left a face unmeshed".into()));
        }
        let epsilon = (body.body.size() * 1e-6).max(1e-7);
        let (positions, triangles, tri_faces) = threemf::weld_tagged(&mesh.positions, &mesh.triangles, &mesh.tri_face, epsilon);
        total_triangles = total_triangles.checked_add(triangles.len()).ok_or_else(|| IoError::Invalid("study mesh size overflow".into()))?;
        if positions.len() > 1_000_000 || total_triangles > 2_000_000 || triangles.len() != tri_faces.len() {
            return Err(IoError::Invalid("study mesh size or tags invalid".into()));
        }
        objects.push(MeshObject { name: body.name.clone(), positions, triangles, tri_faces, faces, ..Default::default() });
    }
    let bytes = write_3mf(&objects)?;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err(IoError::Invalid("study surface exceeds artifact limit".into()));
    }
    Ok(bytes)
}

/// A generation selector for one picked face (Stage 3 M4): the `plane` or
/// `cylinder` region the gendesign generator resolves on the captured surface
/// (`crates/topopt/SPEC.md`, "Selectors"), cut to the face's box with `within`.
/// It describes the exported surface for the external generator, so it is
/// worked out on the same tessellation the capture exports.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceSelector {
    /// `{"plane": {..}, "within": {..}}` or `{"cylinder": {..}, "within": {..}}`.
    pub selector: serde_json::Value,
    /// "flat" or "round".
    pub kind: &'static str,
    pub area_mm2: f64,
    /// Plain words, for example "flat, facing -Z, 60.0 x 25.0 mm".
    pub description: String,
}

type P3 = [f64; 3];
fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn scale(a: P3, s: f64) -> P3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn unit(a: P3) -> Option<P3> {
    let l = dot(a, a).sqrt();
    (l.is_finite() && l > 1e-300).then(|| scale(a, 1.0 / l))
}
/// A unit vector within `tol` of a signed coordinate axis becomes that axis exactly.
fn snap_axis(a: P3, tol: f64) -> P3 {
    for k in 0..3 {
        for s in [1.0, -1.0] {
            let mut e = [0.0; 3];
            e[k] = s;
            if dot(sub(a, e), sub(a, e)).sqrt() <= tol {
                return e;
            }
        }
    }
    a
}
fn axis_name(a: P3) -> String {
    for (k, n) in ["X", "Y", "Z"].iter().enumerate() {
        let mut e = [0.0; 3];
        e[k] = 1.0;
        let d = dot(a, e);
        if (d - 1.0).abs() < 1e-9 {
            return format!("+{n}");
        }
        if (d + 1.0).abs() < 1e-9 {
            return format!("-{n}");
        }
    }
    format!("({:.3}, {:.3}, {:.3})", a[0], a[1], a[2])
}
/// Eigenvector of the smallest eigenvalue of a symmetric 3x3 matrix (cyclic Jacobi).
fn smallest_eigenvector(mut m: [[f64; 3]; 3]) -> P3 {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..64 {
        let off = m[0][1].abs() + m[0][2].abs() + m[1][2].abs();
        if off < 1e-300 {
            break;
        }
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            if m[p][q].abs() < 1e-300 {
                continue;
            }
            let theta = (m[q][q] - m[p][p]) / (2.0 * m[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in &mut m {
                let (mkp, mkq) = (row[p], row[q]);
                row[p] = c * mkp - s * mkq;
                row[q] = s * mkp + c * mkq;
            }
            let (mut rp, mut rq) = (m[p], m[q]);
            for (a, b) in rp.iter_mut().zip(rq.iter_mut()) {
                let (mpk, mqk) = (*a, *b);
                *a = c * mpk - s * mqk;
                *b = s * mpk + c * mqk;
            }
            m[p] = rp;
            m[q] = rq;
            for row in &mut v {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    let mut k = 0;
    for i in 1..3 {
        if m[i][i] < m[k][k] {
            k = i;
        }
    }
    [v[0][k], v[1][k], v[2][k]]
}
/// Least-squares circle (Kasa) through 2D points: centre and radius.
fn fit_circle(pts: &[(f64, f64)]) -> Option<(f64, f64, f64)> {
    // Shift to the mean for conditioning.
    let n = pts.len() as f64;
    let (mx, my) = pts.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0 / n, a.1 + p.1 / n));
    let mut a = [[0.0f64; 3]; 3];
    let mut b = [0.0f64; 3];
    for &(x, y) in pts {
        let (x, y) = (x - mx, y - my);
        let row = [x, y, 1.0];
        let rhs = -(x * x + y * y);
        for i in 0..3 {
            for j in 0..3 {
                a[i][j] += row[i] * row[j];
            }
            b[i] += row[i] * rhs;
        }
    }
    // Gaussian elimination with partial pivoting.
    for c in 0..3 {
        let mut piv = c;
        for r in c + 1..3 {
            if a[r][c].abs() > a[piv][c].abs() {
                piv = r;
            }
        }
        if a[piv][c].abs() < 1e-300 {
            return None;
        }
        a.swap(c, piv);
        b.swap(c, piv);
        for r in 0..3 {
            if r != c {
                let f = a[r][c] / a[c][c];
                let ac = a[c];
                for (x, y) in a[r].iter_mut().zip(ac) {
                    *x -= f * y;
                }
                b[r] -= f * b[c];
            }
        }
    }
    let (d, e, f) = (b[0] / a[0][0], b[1] / a[1][1], b[2] / a[2][2]);
    let (cx, cy) = (-d / 2.0, -e / 2.0);
    let r2 = cx * cx + cy * cy - f;
    (r2.is_finite() && r2 > 0.0).then(|| (cx + mx, cy + my, r2.sqrt()))
}

struct Tri {
    v: [u32; 3],
    p: [P3; 3],
    n: P3,
    area: f64,
}

/// The selector of a body's face: on an exact body, face `face` (its index);
/// on a mesh body (one face), the facets around `point` grouped into one flat
/// or round patch. `chord_mm` is the capture's tessellation chord.
pub fn face_selector(body: &solidcraft_kernel::Body, face: Option<usize>, point: Option<P3>, chord_mm: f64) -> Result<FaceSelector> {
    let invalid = |m: &str| IoError::Invalid(m.into());
    if !chord_mm.is_finite() || !(0.00025..=1.0).contains(&chord_mm) {
        return Err(invalid("selector chord must be 0.00025..=1 mm"));
    }
    let mesh = body.mesh(&solidcraft_kernel::MeshTolerance::chord(chord_mm))?;
    if mesh.triangles.len() > 2_000_000 || mesh.triangles.len() != mesh.tri_face.len() {
        return Err(invalid("face mesh too large or untagged"));
    }
    let size = body.size().max(1e-9);
    let q = (size * 1e-9).max(1e-9);
    let mut ids = std::collections::HashMap::<(i64, i64, i64), u32>::new();
    let mut weld = |p: P3| -> u32 {
        let key = ((p[0] / q).round() as i64, (p[1] / q).round() as i64, (p[2] / q).round() as i64);
        let next = ids.len() as u32;
        *ids.entry(key).or_insert(next)
    };
    let mesh_body = body.is_mesh();
    let mut tris = Vec::new();
    for (t, f) in mesh.triangles.iter().zip(&mesh.tri_face) {
        if !mesh_body && face.is_some_and(|i| *f as usize != i) {
            continue;
        }
        let Some([a, b, c]) = mesh.tri(t) else { continue };
        let p = [[a.x, a.y, a.z], [b.x, b.y, b.z], [c.x, c.y, c.z]];
        let cr = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let area = 0.5 * dot(cr, cr).sqrt();
        let Some(n) = unit(cr) else { continue };
        tris.push(Tri { v: [weld(p[0]), weld(p[1]), weld(p[2])], p, n, area });
    }
    if tris.is_empty() {
        return Err(invalid("FACE_EMPTY: the face has no triangles"));
    }
    if !mesh_body {
        if face.is_none() {
            return Err(invalid("FACE_REQUIRED"));
        }
        let all: Vec<usize> = (0..tris.len()).collect();
        return classify(&tris, &all, chord_mm, size);
    }
    let point = point.ok_or_else(|| invalid("FACE_POINT_REQUIRED: pick the face on the mesh body"))?;
    let (flat, smooth) = group_facets(&tris, point, chord_mm, size)?;
    if let Some(smooth) = smooth
        && let Ok(round) = classify(&tris, &smooth, chord_mm, size)
        && round.kind == "round"
    {
        return Ok(round);
    }
    classify(&tris, &flat, chord_mm, size)
}

/// Facets of a mesh body grouped from the one nearest `point`: the flat patch,
/// and the smooth patch around it when the flat one does not end at sharp edges.
fn group_facets(tris: &[Tri], point: P3, chord_mm: f64, size: f64) -> Result<(Vec<usize>, Option<Vec<usize>>)> {
    let nearest = |t: &Tri| {
        let c = scale(add(add(t.p[0], t.p[1]), t.p[2]), 1.0 / 3.0);
        let off = dot(sub(point, t.p[0]), t.n).abs();
        let d = sub(point, c);
        off * 1e3 + dot(d, d).sqrt()
    };
    let seed =
        (0..tris.len()).min_by(|a, b| nearest(&tris[*a]).total_cmp(&nearest(&tris[*b]))).ok_or_else(|| IoError::Invalid("FACE_EMPTY".into()))?;
    let mut edges = std::collections::HashMap::<(u32, u32), Vec<usize>>::new();
    for (i, t) in tris.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t.v[k], t.v[(k + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let neighbours = |i: usize| -> Vec<usize> {
        let t = &tris[i];
        let mut out = Vec::new();
        for k in 0..3 {
            let (a, b) = (t.v[k], t.v[(k + 1) % 3]);
            if let Some(list) = edges.get(&(a.min(b), a.max(b))) {
                out.extend(list.iter().copied().filter(|j| *j != i));
            }
        }
        out
    };
    let plane_tol = chord_mm.max(1e-4) + size * 1e-7;
    let sharp = (30f64).to_radians().cos();
    let grow = |accept: &dyn Fn(usize, usize) -> bool| -> (Vec<usize>, bool) {
        let mut seen = vec![false; tris.len()];
        let mut out = vec![seed];
        seen[seed] = true;
        let mut smooth_border = false;
        let mut i = 0;
        while i < out.len() && out.len() < 1_000_000 {
            let cur = out[i];
            i += 1;
            for j in neighbours(cur) {
                if seen[j] {
                    continue;
                }
                if accept(cur, j) {
                    seen[j] = true;
                    out.push(j);
                } else if dot(tris[cur].n, tris[j].n) > sharp {
                    smooth_border = true;
                }
            }
        }
        (out, smooth_border)
    };
    let s = &tris[seed];
    let flat = |_: usize, j: usize| dot(tris[j].n, s.n) > 1.0 - 1e-6 && tris[j].p.iter().all(|p| dot(sub(*p, s.p[0]), s.n).abs() <= plane_tol);
    let (flat_region, smooth_border) = grow(&flat);
    if !smooth_border {
        return Ok((flat_region, None));
    }
    let smooth = |c: usize, j: usize| dot(tris[c].n, tris[j].n) > sharp;
    Ok((flat_region, Some(grow(&smooth).0)))
}

fn classify(tris: &[Tri], region: &[usize], chord_mm: f64, size: f64) -> Result<FaceSelector> {
    let invalid = |m: String| IoError::Invalid(m);
    let mut area = 0.0;
    let mut nsum = [0.0; 3];
    let mut m = [[0.0f64; 3]; 3];
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut centroid = [0.0; 3];
    for &i in region {
        let t = &tris[i];
        area += t.area;
        nsum = add(nsum, scale(t.n, t.area));
        centroid = add(centroid, scale(add(add(t.p[0], t.p[1]), t.p[2]), t.area / 3.0));
        for (row, nr) in m.iter_mut().zip(t.n) {
            for (cell, nc) in row.iter_mut().zip(t.n) {
                *cell += t.area * nr * nc;
            }
        }
        for p in &t.p {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    if !(area > 0.0) {
        return Err(invalid("FACE_EMPTY".into()));
    }
    centroid = scale(centroid, 1.0 / area);
    let pad = chord_mm.max(0.01);
    let within = serde_json::json!({"min": [lo[0] - pad, lo[1] - pad, lo[2] - pad], "max": [hi[0] + pad, hi[1] + pad, hi[2] + pad]});
    let ext = sub(hi, lo);
    let plane_tol = chord_mm.max(1e-4) + size * 1e-7;
    if let Some(n) = unit(nsum) {
        let n = snap_axis(n, 1e-6);
        let flat = region.iter().all(|&i| dot(tris[i].n, n) > 1.0 - 1e-5 && tris[i].p.iter().all(|p| dot(sub(*p, centroid), n).abs() <= plane_tol));
        if flat {
            let dims: Vec<f64> = (0..3).filter(|k| n[*k].abs() < 0.5).map(|k| ext[k]).collect();
            let size_words = match dims.as_slice() {
                [a, b] => format!("{a:.1} x {b:.1} mm"),
                _ => format!("{area:.0} mm2"),
            };
            return Ok(FaceSelector {
                selector: serde_json::json!({"plane": {"point": centroid, "normal": n}, "within": within}),
                kind: "flat",
                area_mm2: area,
                description: format!("flat, facing {}, {size_words}", axis_name(n)),
            });
        }
    }
    // Round: facet normals perpendicular to one axis.
    let mut axis = smallest_eigenvector(m);
    axis = snap_axis(unit(axis).ok_or_else(|| invalid("FACE_SHAPE_UNSUPPORTED".into()))?, 1e-6);
    let lead = (0..3).max_by(|a, b| axis[*a].abs().total_cmp(&axis[*b].abs())).unwrap_or(0);
    if axis[lead] < 0.0 {
        axis = scale(axis, -1.0);
    }
    let radial = region.iter().all(|&i| dot(tris[i].n, axis).abs() < 0.05);
    let unsupported = || invalid("FACE_SHAPE_UNSUPPORTED: only flat faces and round (cylindrical) faces can be used".into());
    if !radial {
        return Err(unsupported());
    }
    let helper = if axis[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let u = unit(cross(axis, helper)).ok_or_else(unsupported)?;
    let v = cross(axis, u);
    let mut pts = Vec::new();
    let (mut amin, mut amax) = (f64::INFINITY, f64::NEG_INFINITY);
    for &i in region {
        for p in &tris[i].p {
            pts.push((dot(*p, u), dot(*p, v)));
            let a = dot(*p, axis);
            amin = amin.min(a);
            amax = amax.max(a);
        }
    }
    let (cx, cy, r) = fit_circle(&pts).ok_or_else(unsupported)?;
    let worst = pts.iter().map(|(x, y)| (((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - r).abs()).fold(0.0, f64::max);
    if !(worst <= 1e-3 + 1e-4 * r + chord_mm) || r > size {
        return Err(unsupported());
    }
    let centre = add(add(scale(u, cx), scale(v, cy)), scale(axis, amin));
    // A hole's facets face the axis, a boss's face away.
    let inward = region.iter().map(|&i| {
        let t = &tris[i];
        let c = scale(add(add(t.p[0], t.p[1]), t.p[2]), 1.0 / 3.0);
        let d = sub(c, centre);
        let radial = sub(d, scale(axis, dot(d, axis)));
        dot(radial, t.n) * t.area
    });
    let hole = inward.sum::<f64>() < 0.0;
    Ok(FaceSelector {
        selector: serde_json::json!({"cylinder": {"point": centre, "axis": axis, "radius_mm": r}, "within": within}),
        kind: "round",
        area_mm2: area,
        description: format!(
            "round {}, diameter {:.2} mm, axis {}, {:.1} mm long",
            if hole { "hole" } else { "boss" },
            2.0 * r,
            axis_name(axis).trim_start_matches('+'),
            amax - amin
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use solidcraft_doc::ModelBody;
    use solidcraft_kernel::{box_solid, cylinder};

    fn state(bodies: Vec<(&str, solidcraft_kernel::Body)>) -> ModelState {
        let mut s = ModelState::default();
        for (i, (name, body)) in bodies.into_iter().enumerate() {
            s.bodies.push(ModelBody::new(name.into(), body, i as u64));
        }
        s
    }

    /// Every B-rep face is tagged in the capture, for a box and a cylinder, so the
    /// mesher's switch from `tessellate(tol)` to `mesh(chord(tol))` lost no face.
    #[test]
    fn capture_tags_every_face() {
        let b = box_solid([0.0; 3].into(), [10.0, 20.0, 30.0].into()).unwrap();
        let c = cylinder([40.0, 0.0, 0.0].into(), [0.0, 0.0, 1.0].into(), 5.0, 12.0).unwrap();
        let faces = [b.face_count(), c.face_count()];
        let bytes = tagged_surface(&state(vec![("box", b), ("cyl", c)]), 0.01).unwrap();
        let (objects, _) = crate::read_3mf(&bytes).unwrap();
        assert_eq!(objects.len(), 2);
        // read_3mf drops the face tags; read them from the model part.
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
        let mut xml = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("3D/3dmodel.model").unwrap(), &mut xml).unwrap();
        let parts: Vec<&str> = xml.split("<object ").skip(1).collect();
        assert_eq!(parts.len(), 2);
        for (part, f) in parts.iter().zip(faces) {
            for k in 0..f {
                assert!(part.contains(&format!("ft:face=\"{k}\"")), "face {k} of {f} untagged");
            }
            assert!(!part.contains(&format!("ft:face=\"{f}\"")));
        }
        assert!(tagged_surface(&state(vec![]), 0.01).is_err());
        let b = box_solid([0.0; 3].into(), [1.0, 1.0, 1.0].into()).unwrap();
        assert!(tagged_surface(&state(vec![("b", b)]), 2.0).is_err());
    }

    /// A picked planar face becomes a plane selector and a cylinder wall a
    /// cylinder selector, with the face's own geometry.
    #[test]
    fn face_selector_of_plane_and_cylinder() {
        let b = box_solid([0.0; 3].into(), [10.0, 20.0, 30.0].into()).unwrap();
        let mut planes = 0;
        for f in 0..b.face_count() {
            let s = face_selector(&b, Some(f), None, 0.01).unwrap();
            assert_eq!(s.kind, "flat", "{}", s.description);
            let n: Vec<f64> = s.selector["plane"]["normal"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            assert_eq!(n.iter().filter(|x| x.abs() == 1.0).count(), 1, "{n:?}");
            assert!([200.0, 300.0, 600.0].iter().any(|a| (s.area_mm2 - a).abs() < 1e-6), "{}", s.area_mm2);
            planes += 1;
        }
        assert_eq!(planes, 6);
        assert!(face_selector(&b, None, None, 0.01).is_err());

        let c = cylinder([0.0; 3].into(), [0.0, 0.0, 1.0].into(), 5.0, 12.0).unwrap();
        let round: Vec<FaceSelector> =
            (0..c.face_count()).filter_map(|f| face_selector(&c, Some(f), None, 0.01).ok()).filter(|s| s.kind == "round").collect();
        assert!(!round.is_empty());
        for s in &round {
            let r = s.selector["cylinder"]["radius_mm"].as_f64().unwrap();
            assert!((r - 5.0).abs() < 0.02, "{r}");
            let axis: Vec<f64> = s.selector["cylinder"]["axis"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
            assert_eq!(axis, vec![0.0, 0.0, 1.0]);
            assert!(s.description.starts_with("round boss, diameter 10.0"), "{}", s.description);
        }
    }
}
