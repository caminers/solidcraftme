//! Closed, outward-oriented primitive meshes: boxes, capped cylinders and UV
//! spheres. Cylinder and sphere vertices lie on the nominal radius (to f64
//! round-off), so a faceted hole or shank deviates inward by at most the chord.
use crate::{TriMesh, cross, dot, norm, sub};
use std::f64::consts::PI;

/// Tag values produced by [`cylinder`].
pub const CYLINDER_TAG_WALL: u32 = 0;
pub const CYLINDER_TAG_START_CAP: u32 = 1;
pub const CYLINDER_TAG_END_CAP: u32 = 2;

/// A closed box with outward triangles. `tags[t]` is the face index
/// `0..6` = -x, +x, -y, +y, -z, +z.
pub fn box_mesh(lo: [f64; 3], hi: [f64; 3]) -> Result<TriMesh, String> {
    if (0..3).any(|a| !lo[a].is_finite() || !hi[a].is_finite() || hi[a] <= lo[a]) {
        return Err(format!("PRIMITIVE_BOX_INVALID: {lo:?}..{hi:?}"));
    }
    let mut m = TriMesh::new();
    for k in 0..8 {
        m.push_vertex([0, 1, 2].map(|a| if k >> a & 1 == 1 { hi[a] } else { lo[a] }))?;
    }
    let quads = [
        [0, 4, 6, 2], // -x
        [1, 3, 7, 5], // +x
        [0, 1, 5, 4], // -y
        [2, 6, 7, 3], // +y
        [0, 2, 3, 1], // -z
        [4, 5, 7, 6], // +z
    ];
    for (tag, q) in quads.iter().enumerate() {
        m.push_triangle([q[0], q[1], q[2]], tag as u32);
        m.push_triangle([q[0], q[2], q[3]], tag as u32);
    }
    Ok(m)
}

/// Facets needed for a circle of `radius` so the sagitta is at most `chord`.
/// A multiple of 4, so with an axis-aligned cylinder the rings reach the
/// extreme coordinates; at least 12.
pub fn circle_segments(radius: f64, chord: f64) -> Result<usize, String> {
    if !(radius > 0.0 && chord > 0.0 && radius.is_finite() && chord.is_finite()) {
        return Err(format!("PRIMITIVE_CHORD_INVALID: r={radius} chord={chord}"));
    }
    let half_angle = (1.0 - (chord / radius).min(1.0)).acos();
    let n = (PI / half_angle).ceil();
    if n > 1e7 {
        return Err("PRIMITIVE_TOO_MANY_SEGMENTS".into());
    }
    Ok(((n as usize).div_ceil(4) * 4).max(12))
}

/// A capped cylinder from `start` to `end`. Tagged wall/start/end
/// ([`CYLINDER_TAG_WALL`] etc.). Ring vertices are exactly `radius` from the
/// axis up to round-off; both caps are fans around a centre vertex.
pub fn cylinder(
    start: [f64; 3],
    end: [f64; 3],
    radius: f64,
    chord: f64,
) -> Result<TriMesh, String> {
    let n = circle_segments(radius, chord)?;
    cylinder_segments(start, end, radius, n)
}

/// [`cylinder`] with an explicit facet count.
pub fn cylinder_segments(
    start: [f64; 3],
    end: [f64; 3],
    radius: f64,
    segments: usize,
) -> Result<TriMesh, String> {
    let axis = sub(end, start);
    let len = norm(axis);
    if !(len > 0.0 && len.is_finite() && radius > 0.0 && radius.is_finite()) || segments < 3 {
        return Err(format!(
            "PRIMITIVE_CYLINDER_INVALID: {start:?}..{end:?} r={radius} n={segments}"
        ));
    }
    let (u, v) = perpendicular_basis(axis.map(|x| x / len));
    let mut m = TriMesh::new();
    let n = segments as u32;
    for centre in [start, end] {
        for i in 0..segments {
            let (s, c) = unit_circle(i, segments);
            m.push_vertex([0, 1, 2].map(|a| centre[a] + radius * (c * u[a] + s * v[a])))?;
        }
    }
    let cs = m.push_vertex(start)?;
    let ce = m.push_vertex(end)?;
    for i in 0..n {
        let j = (i + 1) % n;
        m.push_triangle([i, j, n + j], CYLINDER_TAG_WALL);
        m.push_triangle([i, n + j, n + i], CYLINDER_TAG_WALL);
        m.push_triangle([cs, j, i], CYLINDER_TAG_START_CAP);
        m.push_triangle([ce, n + i, n + j], CYLINDER_TAG_END_CAP);
    }
    Ok(m)
}

/// A UV sphere with `nu` meridians and `nv` latitude bands, vertices exactly on
/// the radius. Closed and outward.
pub fn uv_sphere(centre: [f64; 3], radius: f64, nu: usize, nv: usize) -> Result<TriMesh, String> {
    if !(radius > 0.0 && radius.is_finite()) || nu < 3 || nv < 2 {
        return Err(format!(
            "PRIMITIVE_SPHERE_INVALID: r={radius} nu={nu} nv={nv}"
        ));
    }
    let mut m = TriMesh::new();
    let north = m.push_vertex([centre[0], centre[1], centre[2] + radius])?;
    for i in 1..nv {
        let th = PI * i as f64 / nv as f64;
        for j in 0..nu {
            let ph = 2.0 * PI * j as f64 / nu as f64;
            m.push_vertex([
                centre[0] + radius * th.sin() * ph.cos(),
                centre[1] + radius * th.sin() * ph.sin(),
                centre[2] + radius * th.cos(),
            ])?;
        }
    }
    let south = m.push_vertex([centre[0], centre[1], centre[2] - radius])?;
    let id = |i: usize, j: usize| (1 + (i - 1) * nu + j % nu) as u32;
    for j in 0..nu {
        m.push_triangle([north, id(1, j), id(1, j + 1)], 0);
        m.push_triangle([south, id(nv - 1, j + 1), id(nv - 1, j)], 0);
    }
    for i in 1..nv - 1 {
        for j in 0..nu {
            let (a, b, c, d) = (id(i, j), id(i, j + 1), id(i + 1, j), id(i + 1, j + 1));
            m.push_triangle([a, c, d], 0);
            m.push_triangle([a, d, b], 0);
        }
    }
    Ok(m)
}

/// A right-handed orthonormal pair perpendicular to unit `axis`, so that
/// `u x v = axis`. Deterministic.
fn perpendicular_basis(axis: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let mut helper = [0.0; 3];
    let smallest = (0..3).fold(0, |b, a| if axis[a].abs() < axis[b].abs() { a } else { b });
    helper[smallest] = 1.0;
    let v = cross(axis, helper);
    let v = v.map(|x| x / norm(v));
    let u = cross(v, axis);
    let u = u.map(|x| x / norm(u));
    debug_assert!(dot(u, v).abs() < 1e-12);
    (u, v)
}

/// (sin, cos) of `2 pi i / n`, exact at the quadrant points.
fn unit_circle(i: usize, n: usize) -> (f64, f64) {
    if n.is_multiple_of(4) {
        let q = n / 4;
        if i.is_multiple_of(q) {
            return [(0.0, 1.0), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)][i / q % 4];
        }
    }
    (2.0 * PI * i as f64 / n as f64).sin_cos()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::check;

    #[test]
    fn box_closed_outward() {
        let c = check(&box_mesh([-1.0, 0.0, 2.0], [1.0, 3.0, 7.0]).unwrap());
        assert!(c.watertight, "{c:?}");
        assert!((c.volume - 30.0).abs() < 1e-12);
    }

    #[test]
    fn cylinder_any_axis_on_radius() {
        for end in [
            [0.0, 0.0, 10.0],
            [0.0, -10.0, 0.0],
            [3.0, 4.0, 5.0],
            [-7.0, 1.0, 2.0],
        ] {
            let start = [1.0, 2.0, 3.0];
            let e = [start[0] + end[0], start[1] + end[1], start[2] + end[2]];
            let m = cylinder(start, e, 2.7, 0.005).unwrap();
            let c = check(&m);
            assert!(c.watertight, "{c:?}");
            let len = norm(end);
            let axis = end.map(|x| x / len);
            let n = circle_segments(2.7, 0.005).unwrap();
            for p in &m.positions[..2 * n] {
                let d = sub(*p, start);
                let along = dot(d, axis);
                let r = norm(sub(d, axis.map(|x| x * along)));
                assert!((r - 2.7).abs() < 1e-13, "r={r}");
            }
            // Inscribed polygon: area between the polygon and the true circle
            // is within what the chord allows.
            let exact = PI * 2.7 * 2.7 * len;
            assert!(c.volume < exact && (exact - c.volume) / exact < 2.0 * 0.005 / 2.7);
        }
        let n = circle_segments(2.7, 0.005).unwrap();
        assert!(2.7 * (1.0 - (PI / n as f64).cos()) <= 0.005);
    }

    #[test]
    fn sphere_closed() {
        let c = check(&uv_sphere([1.0, 1.0, 1.0], 2.0, 32, 16).unwrap());
        assert!(c.watertight, "{c:?}");
    }

    #[test]
    fn invalid_inputs_are_errors() {
        assert!(box_mesh([0.0; 3], [0.0, 1.0, 1.0]).is_err());
        assert!(cylinder([0.0; 3], [0.0; 3], 1.0, 0.01).is_err());
        assert!(cylinder([0.0; 3], [1.0, 0.0, 0.0], -1.0, 0.01).is_err());
        assert!(uv_sphere([0.0; 3], 1.0, 2, 2).is_err());
    }
}
