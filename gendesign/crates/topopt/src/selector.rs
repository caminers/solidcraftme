//! Region selectors to surface patches on preserve bodies (part frame), and
//! their rotation to the printer frame.
use crate::intake::{Body, BodyRole};
use crate::problem::Transform;
use crate::spec::{Bounds, CylinderRegion, PlaneRegion, Region};
use gendesign_meshops::TriMesh;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PatchGeometry {
    Plane {
        point: [f64; 3],
        normal: [f64; 3],
    },
    Cylinder {
        point: [f64; 3],
        axis: [f64; 3],
        radius_mm: f64,
    },
}

impl PatchGeometry {
    /// The only direction a moment on this patch may have.
    pub fn axis(&self) -> [f64; 3] {
        match self {
            PatchGeometry::Plane { normal, .. } => *normal,
            PatchGeometry::Cylinder { axis, .. } => *axis,
        }
    }
}

/// A selected surface. `mesh` is an open triangle set with unshared vertices:
/// each triangle is a CAD triangle, or a piece of one where `within` cut it
/// (then `clipped` is true). Its tag is the index of the source body in the
/// spec's preserve list (boxes first, then meshes).
#[derive(Clone, Debug)]
pub struct SurfacePatch {
    pub region: String,
    pub geometry: PatchGeometry,
    pub mesh: TriMesh,
    pub area_mm2: f64,
    pub centroid_mm: [f64; 3],
    pub clipped: bool,
    /// Names of the preserve bodies the patch touches, in preserve order.
    pub bodies: Vec<String>,
}

impl SurfacePatch {
    pub fn transformed(&self, t: &Transform) -> SurfacePatch {
        let mut out = self.clone();
        for p in &mut out.mesh.positions {
            *p = t.point(*p);
        }
        out.centroid_mm = t.point(self.centroid_mm);
        out.geometry = match self.geometry {
            PatchGeometry::Plane { point, normal } => PatchGeometry::Plane {
                point: t.point(point),
                normal: t.vector(normal),
            },
            PatchGeometry::Cylinder {
                point,
                axis,
                radius_mm,
            } => PatchGeometry::Cylinder {
                point: t.point(point),
                axis: t.vector(axis),
                radius_mm,
            },
        };
        out
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    let n = dot(v, v).sqrt();
    (n.is_finite() && n > 0.0).then(|| v.map(|x| x / n))
}

/// Facet normals within about 25 degrees count as facing that way. Tessellated
/// faces are far inside this; the position tolerances do the real selection.
const NORMAL_DOT: f64 = 0.9;
/// Smaller clipped pieces are dropped.
const MIN_PIECE_AREA_MM2: f64 = 1e-12;

/// Clip a triangle to `within`. A triangle within `tol` of a bound on that side
/// is not cut by it, so round-off cannot shave CAD triangles. Returns the
/// pieces as a polygon, or `None` if unchanged.
fn clip(tri: [[f64; 3]; 3], within: &Bounds, tol: f64) -> Option<Vec<[f64; 3]>> {
    let mut poly: Vec<[f64; 3]> = tri.to_vec();
    let mut cut = false;
    for a in 0..3 {
        for (bound, keep_below) in [(within.max[a], true), (within.min[a], false)] {
            let outside = |p: &[f64; 3]| {
                if keep_below {
                    p[a] > bound
                } else {
                    p[a] < bound
                }
            };
            let beyond = |p: &[f64; 3]| {
                if keep_below {
                    p[a] > bound + tol
                } else {
                    p[a] < bound - tol
                }
            };
            if !poly.iter().any(beyond) {
                continue;
            }
            cut = true;
            let mut next = Vec::with_capacity(poly.len() + 1);
            for i in 0..poly.len() {
                let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
                let (po, qo) = (outside(&p), outside(&q));
                if !po {
                    next.push(p);
                }
                if po != qo {
                    let t = (bound - p[a]) / (q[a] - p[a]);
                    next.push([0, 1, 2].map(|d| p[d] + t * (q[d] - p[d])));
                }
            }
            poly = next;
            if poly.len() < 3 {
                return Some(Vec::new());
            }
        }
    }
    cut.then_some(poly)
}

struct Collector<'a> {
    region: &'a str,
    within: Option<Bounds>,
    tol: f64,
    mesh: TriMesh,
    clipped: bool,
    area: f64,
    moment: [f64; 3],
    bodies: Vec<String>,
}

impl Collector<'_> {
    fn add(&mut self, corners: &[[f64; 3]], tag: u32) -> Result<bool, String> {
        let mut any = false;
        for i in 1..corners.len().saturating_sub(1) {
            let (a, b, c) = (corners[0], corners[i], corners[i + 1]);
            let area = 0.5 * dot(cross(sub(b, a), sub(c, a)), cross(sub(b, a), sub(c, a))).sqrt();
            if area <= MIN_PIECE_AREA_MM2 {
                continue;
            }
            let base = self.mesh.push_vertex(a)?;
            self.mesh.push_vertex(b)?;
            self.mesh.push_vertex(c)?;
            self.mesh.push_triangle([base, base + 1, base + 2], tag);
            self.area += area;
            for d in 0..3 {
                self.moment[d] += area * (a[d] + b[d] + c[d]) / 3.0;
            }
            any = true;
        }
        Ok(any)
    }

    fn take(&mut self, tri: [[f64; 3]; 3], tag: u32, body: &str) -> Result<(), String> {
        let tol = self.tol;
        let piece = self.within.as_ref().and_then(|w| clip(tri, w, tol));
        let kept = match piece {
            Some(poly) => {
                let kept = self.add(&poly, tag)?;
                self.clipped |= kept;
                kept
            }
            None => self.add(&tri, tag)?,
        };
        if kept && self.bodies.last().map(String::as_str) != Some(body) {
            self.bodies.push(body.to_string());
        }
        Ok(())
    }

    fn finish(self, geometry: PatchGeometry) -> Result<SurfacePatch, String> {
        if self.mesh.triangles.is_empty() {
            return Err(format!(
                "REGION_EMPTY [{}]: the selector matches no preserve-body triangle",
                self.region
            ));
        }
        Ok(SurfacePatch {
            region: self.region.to_string(),
            geometry,
            area_mm2: self.area,
            centroid_mm: self.moment.map(|m| m / self.area),
            clipped: self.clipped,
            bodies: self.bodies,
            mesh: self.mesh,
        })
    }
}

fn preserve_bodies<'a>(
    bodies: &'a [Body],
    filter: Option<&str>,
    region: &str,
) -> Result<Vec<(u32, &'a Body)>, String> {
    let list: Vec<(u32, &Body)> = bodies
        .iter()
        .filter(|b| b.role == BodyRole::Preserve)
        .enumerate()
        .map(|(i, b)| (i as u32, b))
        .filter(|(_, b)| filter.is_none_or(|n| b.name == n))
        .collect();
    match filter {
        Some(n) if list.is_empty() => Err(format!(
            "REGION_BODY_UNKNOWN [{region}]: no preserve body named {n}"
        )),
        _ => Ok(list),
    }
}

fn collector(region: &str, within: Option<Bounds>, tol: f64) -> Collector<'_> {
    Collector {
        region,
        within,
        tol,
        mesh: TriMesh::new(),
        clipped: false,
        area: 0.0,
        moment: [0.0; 3],
        bodies: Vec::new(),
    }
}

/// Triangles coplanar with the plane, facing along `normal` (`either`: or
/// against it).
fn select_plane(
    name: &str,
    bodies: &[(u32, &Body)],
    point: [f64; 3],
    normal: [f64; 3],
    either: bool,
    within: Option<Bounds>,
    chord: f64,
) -> Result<SurfacePatch, String> {
    let n = unit(normal).ok_or_else(|| format!("REGION_NORMAL_INVALID [{name}]"))?;
    let tol = chord.max(1e-4);
    let mut out = collector(name, within, tol);
    for (tag, b) in bodies {
        for t in &b.mesh.triangles {
            let c = t.map(|v| b.mesh.positions[v as usize]);
            if c.iter().any(|p| dot(sub(*p, point), n).abs() > tol) {
                continue;
            }
            let Some(tn) = unit(cross(sub(c[1], c[0]), sub(c[2], c[0]))) else {
                continue;
            };
            let along = dot(tn, n);
            if along >= NORMAL_DOT || (either && along <= -NORMAL_DOT) {
                out.take(c, *tag, &b.name)?;
            }
        }
    }
    out.finish(PatchGeometry::Plane { point, normal: n })
}

fn select_cylinder(
    name: &str,
    bodies: &[(u32, &Body)],
    r: &CylinderRegion,
    chord: f64,
) -> Result<SurfacePatch, String> {
    let d = &r.cylinder;
    let axis = unit(d.axis).ok_or_else(|| format!("REGION_AXIS_INVALID [{name}]"))?;
    if !(d.radius_mm.is_finite() && d.radius_mm > 0.0) {
        return Err(format!("REGION_RADIUS_INVALID [{name}]: {}", d.radius_mm));
    }
    let tol = (2.0 * chord).max(1e-3);
    let radial = |p: [f64; 3]| {
        let v = sub(p, d.point);
        let along = dot(v, axis);
        [0, 1, 2].map(|i| v[i] - along * axis[i])
    };
    let mut out = collector(name, r.within, tol);
    // How far the facets stray from the true cylinder: at the corners, edge
    // midpoints and centroid. A selector tolerance on vertices alone would pass
    // an octagon whose vertices all lie on the radius.
    let mut worst = 0.0f64;
    for (tag, b) in bodies {
        for t in &b.mesh.triangles {
            let c = t.map(|v| b.mesh.positions[v as usize]);
            let on = |p: &[f64; 3]| {
                let v = radial(*p);
                (dot(v, v).sqrt() - d.radius_mm).abs() <= tol
            };
            if !c.iter().all(on) {
                continue;
            }
            let Some(tn) = unit(cross(sub(c[1], c[0]), sub(c[2], c[0]))) else {
                continue;
            };
            let centroid = [0, 1, 2].map(|i| (c[0][i] + c[1][i] + c[2][i]) / 3.0);
            let Some(rhat) = unit(radial(centroid)) else {
                continue;
            };
            if dot(tn, rhat).abs() >= NORMAL_DOT {
                out.take(c, *tag, &b.name)?;
                let mid = |x: [f64; 3], y: [f64; 3]| [0, 1, 2].map(|i| 0.5 * (x[i] + y[i]));
                let off = |p: [f64; 3]| {
                    let v = radial(p);
                    (dot(v, v).sqrt() - d.radius_mm).abs()
                };
                for p in [
                    c[0],
                    c[1],
                    c[2],
                    mid(c[0], c[1]),
                    mid(c[1], c[2]),
                    mid(c[2], c[0]),
                    centroid,
                ] {
                    worst = worst.max(off(p));
                }
            }
        }
    }
    // Float32 STL rounding on top of the chord, not extra tolerance on it.
    let scale = bodies
        .iter()
        .flat_map(|(_, b)| b.mesh.positions.iter().flatten())
        .fold(0.0f64, |m, x| m.max(x.abs()));
    let limit = chord + 4.0 * f64::from(f32::EPSILON) * scale;
    if !out.mesh.triangles.is_empty() && worst > limit {
        return Err(format!(
            "REGION_TESSELLATION_TOO_COARSE [{name}]: facets stray {worst:.6} mm from the \
             {} mm radius, over the {chord} mm chord; re-export the body finer, or raise chord_mm",
            d.radius_mm
        ));
    }
    out.finish(PatchGeometry::Cylinder {
        point: d.point,
        axis,
        radius_mm: d.radius_mm,
    })
}

/// Resolve one region against the preserve bodies. `Ok(None)` is a volumetric
/// M1 box, which selects nodes but no surface.
pub fn resolve(
    name: &str,
    region: &Region,
    bodies: &[Body],
    chord: f64,
) -> Result<Option<SurfacePatch>, String> {
    match region {
        Region::Box(r) => {
            let thin: Vec<usize> = (0..3)
                .filter(|&a| (r.max[a] - r.min[a]).abs() <= 1e-9)
                .collect();
            if (0..3).any(|a| r.max[a] < r.min[a]) || thin.len() > 1 {
                return Err(format!(
                    "REGION_BOX_INVALID [{name}]: need min <= max with at most one thin axis"
                ));
            }
            let Some(&axis) = thin.first() else {
                return Ok(None);
            };
            let mut normal = [0.0; 3];
            normal[axis] = 1.0;
            let list = preserve_bodies(bodies, None, name)?;
            let within = Bounds {
                min: r.min,
                max: r.max,
            };
            select_plane(name, &list, r.min, normal, true, Some(within), chord).map(Some)
        }
        Region::Plane(PlaneRegion {
            plane,
            within,
            body,
            ..
        }) => {
            let list = preserve_bodies(bodies, body.as_deref(), name)?;
            select_plane(
                name,
                &list,
                plane.point,
                plane.normal,
                false,
                *within,
                chord,
            )
            .map(Some)
        }
        Region::Cylinder(r) => {
            let list = preserve_bodies(bodies, r.body.as_deref(), name)?;
            select_cylinder(name, &list, r, chord).map(Some)
        }
    }
}
