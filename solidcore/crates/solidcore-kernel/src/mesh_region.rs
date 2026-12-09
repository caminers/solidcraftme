//! Mesh regions for experimental study captures, evaluated on the exported tessellation.
//! These are tolerance-based selectors, not certified analytic B-rep definitions.
//! Moved from SolidCraft IO; region growth remains iterative and bounded at one million facets.
use crate::geom::matrix::Matrix;
use crate::{Result, SolidError, Vec3};

fn invalid(reason: &'static str) -> SolidError {
    SolidError::InvalidInput {
        operation: "mesh_region",
        reason,
    }
}

/// A recognized patch, padded to bound the exported face.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceRegion {
    /// Lower corner of the padded region, in millimetres.
    pub min: [f64; 3],
    /// Upper corner of the padded region, in millimetres.
    pub max: [f64; 3],
    /// Sum of the selected facet areas, in square millimetres.
    pub area_mm2: f64,
    /// Recognized supporting shape and dimensions.
    pub shape: FaceShape,
}

/// Geometric values used by an application's selector and description.
#[derive(Clone, Debug, PartialEq)]
pub enum FaceShape {
    /// A planar patch with its outward normal.
    Plane {
        /// Area-weighted centroid.
        point: [f64; 3],
        /// Unit outward normal, snapped to a coordinate axis when close.
        normal: [f64; 3],
        /// Bounding extents along coordinate axes transverse to the normal.
        dimensions_mm: Vec<f64>,
    },
    /// A cylindrical patch; this is a fit to the exported facets.
    Cylinder {
        /// Axis point at the lower axial extent.
        point: [f64; 3],
        /// Unit axis oriented toward its positive dominant component.
        axis: [f64; 3],
        /// Fitted radius in millimetres.
        radius_mm: f64,
        /// Fitted diameter in millimetres.
        diameter_mm: f64,
        /// Axial extent in millimetres.
        length_mm: f64,
        /// Whether the facets face inward toward the axis.
        hole: bool,
    },
}

type P3 = [f64; 3];
fn sub(a: P3, b: P3) -> P3 {
    (Vec3::from_array(a) - Vec3::from_array(b)).to_array()
}
fn dot(a: P3, b: P3) -> f64 {
    Vec3::from_array(a).dot(Vec3::from_array(b))
}
fn cross(a: P3, b: P3) -> P3 {
    Vec3::from_array(a).cross(Vec3::from_array(b)).to_array()
}
fn scale(a: P3, s: f64) -> P3 {
    (Vec3::from_array(a) * s).to_array()
}
fn add(a: P3, b: P3) -> P3 {
    (Vec3::from_array(a) + Vec3::from_array(b)).to_array()
}
fn unit(a: P3) -> Option<P3> {
    let l = dot(a, a).sqrt();
    (l.is_finite() && l > 1e-300).then(|| scale(a, 1.0 / l))
}
/// A unit vector within `tol` of a signed coordinate axis becomes that axis exactly.
fn snap_axis(a: P3, tol: f64) -> P3 {
    for basis in [Vec3::X, Vec3::Y, Vec3::Z] {
        for s in [1.0, -1.0] {
            let e = (basis * s).to_array();
            if dot(sub(a, e), sub(a, e)).sqrt() <= tol {
                return e;
            }
        }
    }
    a
}
/// Eigenvector of the smallest eigenvalue of a symmetric 3x3 matrix (cyclic Jacobi).
fn smallest_eigenvector(m: [[f64; 3]; 3]) -> Option<P3> {
    // Uniform scaling preserves eigenvectors and keeps the shared solver's
    // absolute convergence threshold independent of the patch area.
    let magnitude = m.iter().flatten().map(|v| v.abs()).fold(0.0, f64::max);
    if !magnitude.is_finite() || magnitude <= 0.0 {
        return None;
    }
    let mut matrix = Matrix::from_row_major(
        3,
        3,
        m.into_iter().flatten().map(|v| v / magnitude).collect(),
    )
    .ok()?;
    let (_, vectors) = matrix.compute_3x3_eigen_vectors().ok()?;
    Some(vectors.first()?.to_array())
}
/// Least-squares circle (Kasa) through 2D points: centre and radius.
fn fit_circle(pts: &[(f64, f64)]) -> Option<(f64, f64, f64)> {
    // Shift to the mean for conditioning.
    let n = pts.len() as f64;
    let (mx, my) = pts
        .iter()
        .fold((0.0, 0.0), |a, p| (a.0 + p.0 / n, a.1 + p.1 / n));
    // A uniform coordinate change leaves the Kasa fit unchanged. It prevents
    // millimetre scale alone from tripping the shared solver's pivot floor.
    let spread = pts
        .iter()
        .map(|(x, y)| (x - mx).abs().max((y - my).abs()))
        .fold(0.0, f64::max);
    if !spread.is_finite() || spread <= 0.0 {
        return None;
    }
    let mut a = [[0.0f64; 3]; 3];
    let mut b = [0.0f64; 3];
    for &(x, y) in pts {
        let (x, y) = ((x - mx) / spread, (y - my) / spread);
        let row = [x, y, 1.0];
        let rhs = -(x * x + y * y);
        for ((cells, b), ri) in a.iter_mut().zip(&mut b).zip(row) {
            for (cell, rj) in cells.iter_mut().zip(row) {
                *cell += ri * rj;
            }
            *b += ri * rhs;
        }
    }
    let matrix = Matrix::from_row_major(3, 3, a.into_iter().flatten().collect()).ok()?;
    let solution = matrix.solve_linear_system(&b).ok()?;
    if solution.near_singular {
        return None;
    }
    let [d, e, f] = solution.x.as_slice() else {
        return None;
    };
    let (cx, cy) = (-d / 2.0, -e / 2.0);
    let r2 = cx * cx + cy * cy - f;
    (r2.is_finite() && r2 > 0.0).then(|| (cx * spread + mx, cy * spread + my, r2.sqrt() * spread))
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
pub fn face_selector(
    positions: &[Vec3],
    facets: &[[u32; 3]],
    tags: &[u32],
    mesh_body: bool,
    body_size: f64,
    face: Option<usize>,
    point: Option<P3>,
    chord_mm: f64,
) -> Result<FaceRegion> {
    if !chord_mm.is_finite() || !(0.00025..=1.0).contains(&chord_mm) {
        return Err(invalid("selector chord must be 0.00025..=1 mm"));
    }
    if facets.len() > 2_000_000 || facets.len() != tags.len() || positions.len() > 1_000_000 {
        return Err(invalid("face mesh too large or untagged"));
    }
    if !body_size.is_finite()
        || positions
            .iter()
            .any(|p| p.to_array().iter().any(|c| !c.is_finite()))
        || point.is_some_and(|p| p.iter().any(|c| !c.is_finite()))
    {
        return Err(invalid("face mesh coordinates invalid"));
    }
    let size = body_size.max(1e-9);
    let q = (size * 1e-9).max(1e-9);
    let mut ids = std::collections::HashMap::<(i64, i64, i64), u32>::new();
    let mut weld = |p: P3| -> u32 {
        let key = (
            (p[0] / q).round() as i64,
            (p[1] / q).round() as i64,
            (p[2] / q).round() as i64,
        );
        let next = ids.len() as u32;
        *ids.entry(key).or_insert(next)
    };
    let mut tris = Vec::new();
    for (t, f) in facets.iter().zip(tags) {
        if !mesh_body && face.is_some_and(|i| *f as usize != i) {
            continue;
        }
        let [a, b, c] = *t;
        let (Some(a), Some(b), Some(c)) = (
            positions.get(a as usize),
            positions.get(b as usize),
            positions.get(c as usize),
        ) else {
            return Err(invalid("face mesh index invalid"));
        };
        let p = [[a.x, a.y, a.z], [b.x, b.y, b.z], [c.x, c.y, c.z]];
        let cr = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let area = 0.5 * dot(cr, cr).sqrt();
        let Some(n) = unit(cr) else { continue };
        tris.push(Tri {
            v: [weld(p[0]), weld(p[1]), weld(p[2])],
            p,
            n,
            area,
        });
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
    let point =
        point.ok_or_else(|| invalid("FACE_POINT_REQUIRED: pick the face on the mesh body"))?;
    let (flat, smooth) = group_facets(&tris, point, chord_mm, size)?;
    if let Some(smooth) = smooth {
        if let Ok(round) = classify(&tris, &smooth, chord_mm, size) {
            if matches!(round.shape, FaceShape::Cylinder { .. }) {
                return Ok(round);
            }
        }
    }
    classify(&tris, &flat, chord_mm, size)
}

/// Facets of a mesh body grouped from the one nearest `point`: the flat patch,
/// and the smooth patch around it when the flat one does not end at sharp edges.
fn group_facets(
    tris: &[Tri],
    point: P3,
    chord_mm: f64,
    size: f64,
) -> Result<(Vec<usize>, Option<Vec<usize>>)> {
    let nearest = |t: &Tri| {
        let c = scale(add(add(t.p[0], t.p[1]), t.p[2]), 1.0 / 3.0);
        let off = dot(sub(point, t.p[0]), t.n).abs();
        let d = sub(point, c);
        off * 1e3 + dot(d, d).sqrt()
    };
    let seed = tris
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| nearest(a).total_cmp(&nearest(b)))
        .map(|(i, _)| i)
        .ok_or_else(|| invalid("FACE_EMPTY"))?;
    let mut edges = std::collections::HashMap::<(u32, u32), Vec<usize>>::new();
    let sides = |t: &Tri| [(t.v[0], t.v[1]), (t.v[1], t.v[2]), (t.v[2], t.v[0])];
    for (i, t) in tris.iter().enumerate() {
        for (a, b) in sides(t) {
            edges.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let neighbours = |i: usize| -> Vec<usize> {
        let mut out = Vec::new();
        if let Some(t) = tris.get(i) {
            for (a, b) in sides(t) {
                if let Some(list) = edges.get(&(a.min(b), a.max(b))) {
                    out.extend(list.iter().copied().filter(|j| *j != i));
                }
            }
        }
        out
    };
    let plane_tol = chord_mm.max(1e-4) + size * 1e-7;
    let sharp = crate::math::det::cos((30f64).to_radians());
    let grow = |accept: &dyn Fn(usize, usize) -> bool| -> (Vec<usize>, bool) {
        let mut seen = vec![false; tris.len()];
        let mut out = vec![seed];
        if let Some(entry) = seen.get_mut(seed) {
            *entry = true;
        }
        let mut smooth_border = false;
        let mut i = 0;
        while let Some(&cur) = out.get(i) {
            if out.len() >= 1_000_000 {
                break;
            }
            i += 1;
            for j in neighbours(cur) {
                let Some(entry) = seen.get_mut(j) else {
                    continue;
                };
                if *entry {
                    continue;
                }
                if accept(cur, j) {
                    *entry = true;
                    out.push(j);
                } else if tris
                    .get(cur)
                    .zip(tris.get(j))
                    .is_some_and(|(c, t)| dot(c.n, t.n) > sharp)
                {
                    smooth_border = true;
                }
            }
        }
        (out, smooth_border)
    };
    let s = tris.get(seed).ok_or_else(|| invalid("FACE_EMPTY"))?;
    let flat = |_: usize, j: usize| {
        tris.get(j).is_some_and(|t| {
            dot(t.n, s.n) > 1.0 - 1e-6
                && t.p
                    .iter()
                    .all(|p| dot(sub(*p, s.p[0]), s.n).abs() <= plane_tol)
        })
    };
    let (flat_region, smooth_border) = grow(&flat);
    if !smooth_border {
        return Ok((flat_region, None));
    }
    let smooth = |c: usize, j: usize| {
        tris.get(c)
            .zip(tris.get(j))
            .is_some_and(|(c, t)| dot(c.n, t.n) > sharp)
    };
    Ok((flat_region, Some(grow(&smooth).0)))
}

fn classify(tris: &[Tri], region: &[usize], chord_mm: f64, size: f64) -> Result<FaceRegion> {
    let region: Vec<&Tri> = region
        .iter()
        .map(|&i| {
            tris.get(i)
                .ok_or_else(|| invalid("face region index invalid"))
        })
        .collect::<Result<_>>()?;
    let mut area = 0.0;
    let mut nsum = [0.0; 3];
    let mut m = [[0.0f64; 3]; 3];
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut centroid = [0.0; 3];
    for t in &region {
        area += t.area;
        nsum = add(nsum, scale(t.n, t.area));
        centroid = add(
            centroid,
            scale(add(add(t.p[0], t.p[1]), t.p[2]), t.area / 3.0),
        );
        for (row, nr) in m.iter_mut().zip(t.n) {
            for (cell, nc) in row.iter_mut().zip(t.n) {
                *cell += t.area * (nr * nc);
            }
        }
        for p in &t.p {
            for ((lo, hi), &value) in lo.iter_mut().zip(&mut hi).zip(p) {
                *lo = lo.min(value);
                *hi = hi.max(value);
            }
        }
    }
    if area.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return Err(invalid("FACE_EMPTY"));
    }
    centroid = scale(centroid, 1.0 / area);
    let pad = chord_mm.max(0.01);
    let min = lo.map(|v| v - pad);
    let max = hi.map(|v| v + pad);
    let ext = sub(hi, lo);
    let plane_tol = chord_mm.max(1e-4) + size * 1e-7;
    if let Some(n) = unit(nsum) {
        let n = snap_axis(n, 1e-6);
        let flat = region.iter().all(|t| {
            dot(t.n, n) > 1.0 - 1e-5
                && t.p
                    .iter()
                    .all(|p| dot(sub(*p, centroid), n).abs() <= plane_tol)
        });
        if flat {
            let dims: Vec<f64> = n
                .iter()
                .zip(ext)
                .filter(|(n, _)| n.abs() < 0.5)
                .map(|(_, e)| e)
                .collect();
            return Ok(FaceRegion {
                min,
                max,
                area_mm2: area,
                shape: FaceShape::Plane {
                    point: centroid,
                    normal: n,
                    dimensions_mm: dims,
                },
            });
        }
    }
    // Round: facet normals perpendicular to one axis.
    let mut axis = smallest_eigenvector(m).ok_or_else(|| invalid("FACE_SHAPE_UNSUPPORTED"))?;
    axis = snap_axis(
        unit(axis).ok_or_else(|| invalid("FACE_SHAPE_UNSUPPORTED"))?,
        1e-6,
    );
    let lead = axis
        .iter()
        .max_by(|a, b| a.abs().total_cmp(&b.abs()))
        .copied()
        .unwrap_or(0.0);
    if lead < 0.0 {
        axis = scale(axis, -1.0);
    }
    let radial = region.iter().all(|t| dot(t.n, axis).abs() < 0.05);
    let unsupported = || {
        invalid("FACE_SHAPE_UNSUPPORTED: only flat faces and round (cylindrical) faces can be used")
    };
    if !radial {
        return Err(unsupported());
    }
    let helper = if axis[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = unit(cross(axis, helper)).ok_or_else(unsupported)?;
    let v = cross(axis, u);
    let mut pts = Vec::new();
    let (mut amin, mut amax) = (f64::INFINITY, f64::NEG_INFINITY);
    for t in &region {
        for p in &t.p {
            pts.push((dot(*p, u), dot(*p, v)));
            let a = dot(*p, axis);
            amin = amin.min(a);
            amax = amax.max(a);
        }
    }
    let (cx, cy, r) = fit_circle(&pts).ok_or_else(unsupported)?;
    let worst = pts
        .iter()
        .map(|(x, y)| (((x - cx) * (x - cx) + (y - cy) * (y - cy)).sqrt() - r).abs())
        .fold(0.0, f64::max);
    if !matches!(
        worst.partial_cmp(&(1e-3 + 1e-4 * r + chord_mm)),
        Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
    ) || r > size
    {
        return Err(unsupported());
    }
    let centre = add(add(scale(u, cx), scale(v, cy)), scale(axis, amin));
    // A hole's facets face the axis, a boss's face away.
    let inward = region.iter().map(|t| {
        let c = scale(add(add(t.p[0], t.p[1]), t.p[2]), 1.0 / 3.0);
        let d = sub(c, centre);
        let radial = sub(d, scale(axis, dot(d, axis)));
        dot(radial, t.n) * t.area
    });
    let hole = inward.sum::<f64>() < 0.0;
    Ok(FaceRegion {
        min,
        max,
        area_mm2: area,
        shape: FaceShape::Cylinder {
            point: centre,
            axis,
            radius_mm: r,
            diameter_mm: 2.0 * r,
            length_mm: amax - amin,
            hole,
        },
    })
}

/// Weld and validate the face-tagged surface used by study exports.
pub fn tagged_surface(
    positions: &[Vec3],
    facets: &[[u32; 3]],
    tags: &[u32],
    faces: usize,
    size: f64,
) -> Result<TaggedSurface> {
    if facets.len() != tags.len()
        || facets.is_empty()
        || facets.len() > 2_000_000
        || positions.len() > 1_000_000
    {
        return Err(invalid("study tessellation tags or size invalid"));
    }
    let face_count = u32::try_from(faces).map_err(|_| invalid("too many faces"))?;
    if faces == 0 || tags.iter().any(|&face| face >= face_count) {
        return Err(invalid("study tessellation face tag invalid"));
    }
    if !size.is_finite()
        || positions
            .iter()
            .any(|p| p.to_array().iter().any(|c| !c.is_finite()))
        || facets
            .iter()
            .flatten()
            .any(|&i| i as usize >= positions.len())
    {
        return Err(invalid("study tessellation coordinates or indices invalid"));
    }
    if faces > facets.len() {
        return Err(invalid("study tessellation left a face unmeshed"));
    }
    let mut meshed = vec![false; faces];
    for &face in tags {
        let entry = meshed
            .get_mut(face as usize)
            .ok_or_else(|| invalid("study tessellation face tag invalid"))?;
        *entry = true;
    }
    if meshed.contains(&false) {
        return Err(invalid("study tessellation left a face unmeshed"));
    }
    let epsilon = (size * 1e-6).max(1e-7);
    let (positions, facets, tags, _) =
        crate::mesh_weld::weld_tagged_lines(positions, facets, tags, epsilon, &[]);
    if positions.len() > 1_000_000 || facets.len() > 2_000_000 || facets.len() != tags.len() {
        return Err(invalid("study mesh size or tags invalid"));
    }
    Ok((positions, facets, tags, face_count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plane_patch_has_closed_form_area_normal_and_bounds() {
        let points = [
            Vec3::new(0.0, 0.0, 7.0),
            Vec3::new(4.0, 0.0, 7.0),
            Vec3::new(4.0, 3.0, 7.0),
            Vec3::new(0.0, 3.0, 7.0),
        ];
        let facets = [[0, 1, 2], [0, 2, 3]];
        for mesh in [false, true] {
            let region = face_selector(
                &points,
                &facets,
                &[0, 0],
                mesh,
                5.0,
                Some(0),
                Some([2.0, 1.5, 7.0]),
                0.01,
            )
            .unwrap();
            assert_eq!(region.area_mm2, 12.0);
            assert_eq!(region.min, [-0.01, -0.01, 6.99]);
            assert_eq!(region.max, [4.01, 3.01, 7.01]);
            let FaceShape::Plane {
                point,
                normal,
                dimensions_mm,
            } = region.shape
            else {
                panic!("plane expected");
            };
            assert_eq!(normal, [0.0, 0.0, 1.0]);
            assert_eq!(point, [2.0, 1.5, 7.0]);
            assert_eq!(dimensions_mm, [4.0, 3.0]);
        }
    }

    #[test]
    fn round_patch_recovers_radius_length_axis_and_hole_orientation() {
        // A regular 64-sided cylinder, radius 5 and length 12. The fit sees its
        // exact circle vertices; polygonal normals have the same cylinder axis.
        for hole in [false, true] {
            let mut points = Vec::new();
            for i in 0..64 {
                let angle = std::f64::consts::TAU * f64::from(i) / 64.0;
                let (s, c) = crate::math::det::sin_cos(angle);
                for z in [0.0, 12.0] {
                    points.push(Vec3::new(40.0 + 5.0 * c, 5.0 * s, z));
                }
            }
            let mut facets = Vec::new();
            for i in 0..64u32 {
                let (a, b) = (2 * i, 2 * ((i + 1) % 64));
                for mut facet in [[a, b, b + 1], [a, b + 1, a + 1]] {
                    if hole {
                        facet.swap(1, 2);
                    }
                    facets.push(facet);
                }
            }
            for mesh in [false, true] {
                let region = face_selector(
                    &points,
                    &facets,
                    &vec![0; facets.len()],
                    mesh,
                    20.0,
                    Some(0),
                    Some([45.0, 0.0, 6.0]),
                    0.01,
                )
                .unwrap();
                let FaceShape::Cylinder {
                    point,
                    axis,
                    radius_mm,
                    length_mm,
                    hole: actual,
                    ..
                } = region.shape
                else {
                    panic!("cylinder expected");
                };
                assert_eq!(actual, hole);
                assert_eq!(axis, [0.0, 0.0, 1.0]);
                assert!((radius_mm - 5.0).abs() < 1e-9);
                assert!(
                    (point[0] - 40.0).abs() < 1e-9
                        && point[1].abs() < 1e-9
                        && point[2].abs() < 1e-9
                );
                assert!((length_mm - 12.0).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn circle_and_axis_solves_are_independent_of_units() {
        for scale in [1e-18, 1e-9, 1e-6, 1.0, 1e6, 1e9] {
            let points: Vec<_> = (0..32)
                .map(|i| {
                    let (s, c) =
                        crate::math::det::sin_cos(std::f64::consts::TAU * f64::from(i) / 32.0);
                    ((3.0 + 5.0 * c) * scale, (-2.0 + 5.0 * s) * scale)
                })
                .collect();
            let (x, y, r) = fit_circle(&points).unwrap();
            assert!((x / scale - 3.0).abs() < 1e-9);
            assert!((y / scale + 2.0).abs() < 1e-9);
            assert!((r / scale - 5.0).abs() < 1e-9);
            // The null direction of I - a*a^T for a=(1,2,2)/3 is a.
            let a = [1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0];
            let mut m = [[0.0; 3]; 3];
            for i in 0..3 {
                for j in 0..3 {
                    m[i][j] = (if i == j { 1.0 } else { 0.0 } - a[i] * a[j]) * scale;
                }
            }
            let axis = smallest_eigenvector(m).unwrap();
            assert!((dot(axis, a).abs() - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn tilted_small_and_large_cylinders_keep_their_axis_and_radius() {
        let axis = Vec3::new(1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0);
        let u = Vec3::new(
            0.0,
            -std::f64::consts::FRAC_1_SQRT_2,
            std::f64::consts::FRAC_1_SQRT_2,
        );
        let v = axis.cross(u);
        for scale in [1e-6, 1.0, 1e6] {
            let mut points = Vec::new();
            let mut facets = Vec::new();
            for i in 0..64u32 {
                let (s, c) = crate::math::det::sin_cos(std::f64::consts::TAU * f64::from(i) / 64.0);
                for z in [0.0, 12.0] {
                    points.push((u * (5.0 * c) + v * (5.0 * s) + axis * z) * scale);
                }
                let (a, b) = (2 * i, 2 * ((i + 1) % 64));
                facets.extend([[a, b, b + 1], [a, b + 1, a + 1]]);
            }
            let region = face_selector(
                &points,
                &facets,
                &vec![0; facets.len()],
                false,
                20.0 * scale,
                Some(0),
                None,
                0.01,
            )
            .unwrap();
            let FaceShape::Cylinder {
                axis: actual,
                radius_mm,
                length_mm,
                ..
            } = region.shape
            else {
                panic!("cylinder expected");
            };
            assert!((dot(actual, axis.to_array()) - 1.0).abs() < 1e-9);
            assert!((radius_mm / scale - 5.0).abs() < 1e-9);
            assert!((length_mm / scale - 12.0).abs() < 1e-9);
        }
    }

    #[test]
    fn malformed_capture_geometry_is_refused() {
        let points = [Vec3::ZERO, Vec3::X, Vec3::Y];
        assert!(
            face_selector(&points, &[[0, 1, 9]], &[0], false, 1.0, Some(0), None, 0.01).is_err()
        );
        assert!(face_selector(
            &points,
            &[[0, 1, 2]],
            &[0],
            true,
            1.0,
            None,
            Some([f64::NAN, 0.0, 0.0]),
            0.01
        )
        .is_err());
        assert!(
            face_selector(&points, &[[0, 1, 2]], &[], false, 1.0, Some(0), None, 0.01).is_err()
        );
        assert!(tagged_surface(&points, &[[0, 1, 2]], &[0], 2, 1.0).is_err());
        assert!(tagged_surface(&points, &[[0, 1, 9]], &[0], 1, 1.0).is_err());
        assert!(tagged_surface(&points, &[[0, 1, 2]], &[1], 1, 1.0).is_err());
    }
}

/// Welded positions, facets, source face tags and total face count.
pub type TaggedSurface = (Vec<Vec3>, Vec<[u32; 3]>, Vec<u32>, u32);
