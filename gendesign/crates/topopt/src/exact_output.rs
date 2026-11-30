//! The exact output stage (`output = exact`): nodal density, marching
//! tetrahedra, smoothing, decimation, `((M_to ∩ Design) ∪ Preserve) − Obstacles`,
//! then checks (a)-(e) on the files actually written. On any failure no part
//! file stays on disk and the report says why.
use crate::exact::{ExactBody, ExactGeometry, InterfacePatch};
use crate::grid::{CellClass, StructuredGrid};
use crate::mtet::{self, NodeField};
use crate::selector::PatchGeometry;
use crate::spec::Printer;
use gendesign_analysis::geometry::inspect_3mf;
use gendesign_meshops::boolean::{overlap_volume, union_all};
use gendesign_meshops::decimate::{DecimateOptions, decimate, float32_safe};
use gendesign_meshops::primitives::cylinder;
use gendesign_meshops::smooth::{TAUBIN_LAMBDA, TAUBIN_MU, taubin};
use gendesign_meshops::spatial::TriBvh;
use gendesign_meshops::surface::{
    area_of, hausdorff_sampled, match_source_faces, split_components, submesh,
};
use gendesign_meshops::{Boolmesh, MeshBoolean, MeshCheck, TriMesh, check, stl, threemf};
use rayon::prelude::*;
use serde::Serialize;
use std::path::Path;
use std::time::Instant;

/// Fragments under this fraction of the volume are dropped; larger ones fail.
pub const FRAGMENT_FRACTION: f64 = 0.005;
/// Shells below this volume are boolean specks, not parts (mm3).
pub const SPECK_MM3: f64 = 1e-3;
/// Exposed interface area may differ from CAD by this, relative.
pub const INTERFACE_AREA_TOLERANCE: f64 = 1e-4;
/// Edges shorter than this are collapsed before writing float32 (mm).
pub const MIN_EDGE_MM: f64 = 1e-5;
/// Cap on Hausdorff samples per patch triangle set, roughly.
const SAMPLES_PER_REGION: f64 = 5000.0;

pub struct ExactInput<'a> {
    pub name: &'a str,
    pub grid: &'a StructuredGrid,
    pub classes: &'a [CellClass],
    /// Per-cell density to contour at `threshold`. Pass a smooth field (the
    /// filtered density, Preserve cells 1): a near-binary one puts every crossing
    /// near an edge midpoint, and a gently sloped wall comes out as 1-voxel
    /// terraces that smoothing cannot remove.
    pub field: &'a [f64],
    pub threshold: f64,
    pub geometry: &'a ExactGeometry,
    pub printer: &'a Printer,
    pub usable_extent_mm: [f64; 3],
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct TriangleCounts {
    pub marching: usize,
    pub after_small_components: usize,
    pub after_decimation: usize,
    pub after_design_intersect: usize,
    pub after_keep_outs: usize,
    pub after_preserve_union: usize,
    pub after_obstacle_subtract: usize,
    pub after_slivers: usize,
    pub after_fragments: usize,
    pub written: usize,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct BooleanTiming {
    pub marching_s: f64,
    pub smooth_s: f64,
    pub decimate_s: f64,
    pub design_intersect_s: f64,
    pub keep_outs_s: f64,
    pub preserve_union_s: f64,
    pub obstacle_subtract_s: f64,
    pub slivers_s: f64,
    pub checks_s: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct BodyVolume {
    pub name: String,
    pub role: &'static str,
    pub volume_mm3: f64,
    pub triangles: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct InterfaceResult {
    pub region: String,
    pub cad_area_mm2: f64,
    pub exposed_area_mm2: f64,
    /// (CAD - exposed) / CAD.
    pub area_shortfall: f64,
    /// Sampled, both directions (mm). Null when nothing is exposed.
    pub max_deviation_mm: Option<f64>,
    pub samples: usize,
    /// Hole walls only: what each end of the axis runs into.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bore_ends: Vec<BoreEnd>,
    pub passed: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ObstacleResult {
    pub name: String,
    pub overlap_mm3: f64,
    pub limit_mm3: f64,
    /// False when the boxes share no volume, so no boolean was needed.
    pub computed: bool,
    pub passed: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct CheckFlags {
    /// Closed and manifold through `meshops::check` and `inspect_3mf`.
    pub a_closed_manifold: bool,
    pub b_one_component: bool,
    pub c_interfaces: bool,
    pub d_obstacles: bool,
    pub e_build_volume: bool,
}

/// `report.json` field `exact_output`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct ExactOutputReport {
    pub checks: CheckFlags,
    /// Why nothing was written; empty when it was.
    pub failures: Vec<String>,
    pub files: Vec<String>,
    pub chord_mm: f64,
    pub threshold: f64,
    pub triangles: TriangleCounts,
    pub decimate_reached_target: bool,
    pub decimate_max_error_mm: f64,
    pub keep_outs: usize,
    pub small_components_dropped: usize,
    pub fragments_dropped: usize,
    pub fragment_volume_dropped_mm3: f64,
    /// Sealed cavities in the written mesh; each is also a failure.
    pub enclosed_voids: usize,
    pub voids_filled: usize,
    pub void_volume_filled_mm3: f64,
    pub covered_walls: Vec<CoveredWall>,
    pub z_shift_mm: f64,
    pub float32_collapsed_edges: usize,
    pub float32_nudged_vertices: usize,
    pub bed_contact_mm2: f64,
    pub bodies: Vec<BodyVolume>,
    pub to_volume_mm3: f64,
    pub part_volume_mm3: f64,
    pub interfaces: Vec<InterfaceResult>,
    pub obstacles: Vec<ObstacleResult>,
    pub slivers: SliverReport,
    pub inspect_3mf_triangles: usize,
    pub inspect_3mf_volume_mm3: f64,
    pub timing: BooleanTiming,
}

/// What `run` hands back to the report.
pub struct ExactOutcome {
    pub written: bool,
    pub check: MeshCheck,
    pub fits: bool,
    pub within_bed: bool,
    pub on_bed: bool,
    pub extent_mm: [f64; 3],
    pub warnings: Vec<String>,
    pub report: ExactOutputReport,
}

/// Carry the field from Design and Preserve cells into Obstacle and Outside
/// cells up to `depth_mm` away, one face-neighbour layer at a time, each new
/// cell taking the mean of its already-known neighbours. Returns the field and
/// the classes with the reached cells relabelled Design. Without this the
/// surface stops on the voxel boundary of the (dilated) obstacles and the
/// design space, a staircase the exact booleans then never touch; with it the
/// surface runs on into them and the booleans cut the true CAD faces. First,
/// the outer layer of Preserve cells takes its Design neighbours' mean (below).
///
/// `depth_mm` is a straight-line distance. Face-neighbour layers count steps
/// along the axes, so a cell `depth_mm` away diagonally can be up to sqrt(3)
/// times as many layers away; the layer count is `ceil(sqrt(3) depth / h)`.
/// With only `depth / h` layers the front fell short where a curved keep-out
/// meets another one (the M3 mount: the pulley cylinder against the belt slot),
/// and the surface stopped on a 1 mm staircase beside the exact cut.
pub fn extend_into_void(
    grid: &StructuredGrid,
    classes: &[CellClass],
    field: &[f64],
    depth_mm: f64,
) -> (Vec<f64>, Vec<CellClass>) {
    let mut value = field.to_vec();
    let mut cls = classes.to_vec();
    let layers = (3f64.sqrt() * depth_mm / grid.h_mm).ceil().max(0.0) as usize;
    let [nx, ny, nz] = grid.dims();
    let neighbours = |e: usize| {
        let [i, j, k] = grid.cell_ijk(e);
        let mut out = [usize::MAX; 6];
        if i > 0 {
            out[0] = e - 1;
        }
        if i + 1 < nx {
            out[1] = e + 1;
        }
        if j > 0 {
            out[2] = e - nx;
        }
        if j + 1 < ny {
            out[3] = e + nx;
        }
        if k > 0 {
            out[4] = e - nx * ny;
        }
        if k + 1 < nz {
            out[5] = e + nx * ny;
        }
        out
    };
    // The outer layer of Preserve cells takes the mean of its Design
    // neighbours. Otherwise nodes on a preserve face average 1 with the design
    // beside it, and a skin about half a voxel thick lies on the face wherever
    // the design is mostly empty, ending on voxel lines. Deeper Preserve cells
    // stay 1, so that surface closes inside the body and the union hides it.
    let skin: Vec<(usize, f64)> = (0..grid.cells())
        .into_par_iter()
        .filter(|&e| classes[e] == CellClass::Preserve)
        .filter_map(|e| {
            let (mut sum, mut n) = (0.0, 0u32);
            for m in neighbours(e) {
                if m != usize::MAX && classes[m] == CellClass::Design {
                    sum += field[m];
                    n += 1;
                }
            }
            (n > 0).then(|| (e, sum / f64::from(n)))
        })
        .collect();
    for (e, v) in skin {
        value[e] = v;
    }
    for _ in 0..layers {
        let known: Vec<bool> = cls
            .iter()
            .map(|c| matches!(c, CellClass::Design | CellClass::Preserve))
            .collect();
        let updates: Vec<(usize, f64)> = (0..grid.cells())
            .into_par_iter()
            .filter(|&e| !known[e])
            .filter_map(|e| {
                let (mut sum, mut n) = (0.0, 0u32);
                for m in neighbours(e) {
                    if m != usize::MAX && known[m] {
                        sum += value[m];
                        n += 1;
                    }
                }
                (n > 0).then(|| (e, sum / f64::from(n)))
            })
            .collect();
        if updates.is_empty() {
            break;
        }
        for (e, v) in updates {
            value[e] = v;
            cls[e] = CellClass::Design;
        }
    }
    (value, cls)
}

/// Gaussian smoothing of a per-cell field over Design and Preserve cells only,
/// normalised by the weight that lands on them (so walls against obstacles or
/// the grid edge stay put). Preserve cells keep their input value. Separable,
/// cut at 3 sigma; `sigma_mm` 0 returns the field unchanged. Like any Gaussian,
/// it moves a curved contour inward on convex sides by about sigma^2 / R (R the
/// radius of curvature) and outward on concave ones.
pub fn smooth_field(
    grid: &StructuredGrid,
    classes: &[CellClass],
    field: &[f64],
    sigma_mm: f64,
) -> Vec<f64> {
    let member: Vec<bool> = classes
        .iter()
        .map(|c| matches!(c, CellClass::Design | CellClass::Preserve))
        .collect();
    if sigma_mm <= 0.0 {
        return field.to_vec();
    }
    let s = sigma_mm / grid.h_mm;
    let r = (3.0 * s).ceil() as isize;
    let w: Vec<f64> = (-r..=r)
        .map(|d| (-0.5 * (d as f64 / s).powi(2)).exp())
        .collect();
    let dims = grid.dims();
    let pass = |v: &[f64], axis: usize| -> Vec<f64> {
        let stride = [1, dims[0], dims[0] * dims[1]][axis];
        let n = dims[axis] as isize;
        (0..v.len())
            .into_par_iter()
            .map(|e| {
                let t = ((e / stride) % dims[axis]) as isize;
                let mut acc = 0.0;
                for (k, wk) in w.iter().enumerate() {
                    let u = t + k as isize - r;
                    if (0..n).contains(&u) {
                        acc += wk * v[(e as isize + (u - t) * stride as isize) as usize];
                    }
                }
                acc
            })
            .collect()
    };
    let mut num: Vec<f64> = field
        .iter()
        .zip(&member)
        .map(|(f, m)| if *m { *f } else { 0.0 })
        .collect();
    let mut den: Vec<f64> = member.iter().map(|m| f64::from(u8::from(*m))).collect();
    for axis in 0..3 {
        num = pass(&num, axis);
        den = pass(&den, axis);
    }
    (0..field.len())
        .map(|e| match classes[e] {
            CellClass::Preserve => field[e],
            CellClass::Design if den[e] > 0.0 => num[e] / den[e],
            _ => 0.0,
        })
        .collect()
}

/// Mean of `rho` over incident Design and Preserve cells (nodes with none
/// are 0), on a lattice with two extra rings: the inner ring copies the nearest
/// grid node so the surface spills past the grid and the design intersect cuts
/// crisp faces there, and the outer ring is 0 so the surface closes.
pub fn nodal_field(grid: &StructuredGrid, classes: &[CellClass], rho: &[f64]) -> NodeField {
    const RINGS: usize = 2;
    let [nx, ny, nz] = grid.dims();
    let mut sum = vec![0.0; grid.nodes()];
    let mut count = vec![0u8; grid.nodes()];
    for e in 0..grid.cells() {
        if matches!(classes[e], CellClass::Design | CellClass::Preserve) {
            for n in grid.cell_nodes(e) {
                sum[n] += rho[e];
                count[n] += 1;
            }
        }
    }
    let dims = [nx + 1 + 2 * RINGS, ny + 1 + 2 * RINGS, nz + 1 + 2 * RINGS];
    let mut values = vec![0.0; dims[0] * dims[1] * dims[2]];
    let clamp = |i: usize, n: usize| i.saturating_sub(RINGS).min(n);
    let mut at = 0;
    for k in 0..dims[2] {
        for j in 0..dims[1] {
            for i in 0..dims[0] {
                let outer = [(i, dims[0]), (j, dims[1]), (k, dims[2])]
                    .iter()
                    .any(|&(x, d)| x == 0 || x + 1 == d);
                if !outer {
                    let n = grid.node(clamp(i, nx), clamp(j, ny), clamp(k, nz));
                    if count[n] > 0 {
                        values[at] = sum[n] / f64::from(count[n]);
                    }
                }
                at += 1;
            }
        }
    }
    NodeField {
        dims,
        origin_mm: grid.origin_mm.map(|o| o - RINGS as f64 * grid.h_mm),
        h_mm: grid.h_mm,
        values,
    }
}

/// Smoothing keeps vertices next to Obstacle or Outside cells, or off the grid.
/// Called with the classes from [`extend_into_void`], so cells the field was
/// carried into count as design and the surface beside obstacles smooths too.
/// Vertices beside Preserve cells move freely: the surface there runs into the
/// preserve body and the exact union shapes the junction.
fn locked_vertices(mesh: &TriMesh, grid: &StructuredGrid, classes: &[CellClass]) -> Vec<bool> {
    let dims = grid.dims();
    mesh.positions
        .iter()
        .map(|p| {
            let cell = [0, 1, 2].map(|a| ((p[a] - grid.origin_mm[a]) / grid.h_mm).floor() as i64);
            for dk in -1..=1i64 {
                for dj in -1..=1i64 {
                    for di in -1..=1i64 {
                        let q = [cell[0] + di, cell[1] + dj, cell[2] + dk];
                        if (0..3).any(|a| q[a] < 0 || q[a] >= dims[a] as i64) {
                            return true;
                        }
                        let e = grid.cell(q[0] as usize, q[1] as usize, q[2] as usize);
                        if classes[e].is_void() {
                            return true;
                        }
                    }
                }
            }
            false
        })
        .collect()
}

/// Rebuild a mesh from the shells for which `keep` holds.
fn merge(shells: &[TriMesh], keep: impl Fn(usize) -> bool) -> Result<TriMesh, String> {
    let mut out = TriMesh::new();
    for (i, s) in shells.iter().enumerate() {
        if keep(i) {
            out.append(s)?;
        }
    }
    Ok(out)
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
fn unit(a: [f64; 3]) -> Option<[f64; 3]> {
    let l = dot(a, a).sqrt();
    (l > 0.0).then(|| a.map(|x| x / l))
}

/// A hole wall among the interfaces: where it runs along its axis.
struct Bore {
    point: [f64; 3],
    axis: [f64; 3],
    radius_mm: f64,
    lo: f64,
    hi: f64,
}

impl Bore {
    fn of(i: &InterfacePatch) -> Option<Bore> {
        let PatchGeometry::Cylinder {
            point,
            axis,
            radius_mm,
        } = i.patch.geometry
        else {
            return None;
        };
        let axis = unit(axis)?;
        let m = &i.patch.mesh;
        let (mut facing, mut lo, mut hi) = (0.0, f64::INFINITY, f64::NEG_INFINITY);
        for t in &m.triangles {
            let [a, b, c] = t.map(|v| m.positions[v as usize]);
            let n = cross(sub(b, a), sub(c, a));
            let centroid = [0, 1, 2].map(|x| (a[x] + b[x] + c[x]) / 3.0);
            let along = dot(sub(centroid, point), axis);
            let radial = [0, 1, 2].map(|x| centroid[x] - point[x] - along * axis[x]);
            facing += dot(n, radial);
            for p in [a, b, c] {
                let s = dot(sub(p, point), axis);
                lo = f64::min(lo, s);
                hi = f64::max(hi, s);
            }
        }
        // A boss faces away from its axis: material may wrap it, and check (c)
        // will say so.
        (facing < 0.0).then_some(Bore {
            point,
            axis,
            radius_mm,
            lo,
            hi,
        })
    }

    fn half_length(&self) -> f64 {
        0.5 * (self.hi - self.lo)
    }

    /// Parallel rays' starting points across the bore at mid-length: the axis, a
    /// ring at half radius, and one just inside the (inscribed) facets. The
    /// irrational start angle keeps them off facet edges.
    fn ray_origins(&self, chord: f64) -> Vec<[f64; 3]> {
        let mid = 0.5 * (self.lo + self.hi);
        let helper = if self.axis[0].abs() < 0.5 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let Some(u) = unit(cross(self.axis, helper)) else {
            return Vec::new();
        };
        let v = cross(self.axis, u);
        let at = |rho: f64, angle: f64| {
            let (s, c) = angle.sin_cos();
            [0, 1, 2].map(|x| self.point[x] + mid * self.axis[x] + rho * (c * u[x] + s * v[x]))
        };
        let mut out = vec![at(0.0, 0.0)];
        let outer = (self.radius_mm - 2.0 * chord).max(0.5 * self.radius_mm);
        for (rho, count) in [(0.5 * self.radius_mm, 8), (outer, 16)] {
            for k in 0..count {
                let angle = std::f64::consts::TAU * (k as f64 + 0.381_966) / f64::from(count);
                out.push(at(rho, angle));
            }
        }
        out
    }
}

/// The nearest hit among `bodies` along a ray, up to `max`.
fn first_hit(bodies: &[TriBvh], p: [f64; 3], d: [f64; 3], max: f64) -> Option<f64> {
    bodies
        .iter()
        .filter_map(|b| b.first_hit(p, d, max).map(|h| h.0))
        .fold(None, |best, t| Some(t.min(best.unwrap_or(t))))
}

/// A closed tool for each hole wall among the interfaces: the patch's cylinder,
/// grown just past the wall, and swept `access` past each end that CAD leaves
/// open (or up to the preserve face that closes it, which it must not reach
/// through). Voxels cannot resolve a bolt hole, so the TO surface fills it; an
/// obstacle a little smaller than the hole would then leave a skin on the wall,
/// and past the wall the TO surface would cap the opening. Only the TO mesh is
/// cut with these; the preserve union restores what lies in a preserve body.
pub fn hole_keep_outs(
    interfaces: &[InterfacePatch],
    preserve: &[ExactBody],
    chord: f64,
    access: f64,
) -> Result<Vec<TriMesh>, String> {
    let solids: Vec<TriBvh> = preserve.iter().map(|b| TriBvh::new(&b.mesh)).collect();
    let mut out = Vec::new();
    for i in interfaces {
        let Some(bore) = Bore::of(i) else { continue };
        let half = bore.half_length();
        let origins = bore.ray_origins(chord);
        let sweep = |sign: f64| {
            let d = bore.axis.map(|x| sign * x);
            origins
                .iter()
                .filter_map(|&o| first_hit(&solids, o, d, half + access))
                .fold(half + access, f64::min)
                - half
        };
        // Facets are inscribed: three chords out leaves two clear of the wall.
        let grow = 3.0 * chord;
        let (down, up) = (sweep(-1.0).max(0.0), sweep(1.0).max(0.0));
        let at = |s: f64| [0, 1, 2].map(|x| bore.point[x] + s * bore.axis[x]);
        out.push(cylinder(
            at(bore.lo - grow - down),
            at(bore.hi + grow + up),
            bore.radius_mm + grow,
            chord,
        )?);
    }
    Ok(out)
}

/// What one end of a hole's axis runs into, on the part as written.
#[derive(Clone, Debug, Serialize)]
pub struct BoreEnd {
    /// +1 along the axis, -1 against it (printer frame).
    pub direction: f64,
    /// From the end of the wall to the first optimized material over the bore's
    /// section. Null if there is none before a preserve face or the part's end.
    pub clear_mm: Option<f64>,
    /// From the end of the wall to a preserve face that closes the bore, if any.
    pub cad_closed_at_mm: Option<f64>,
    /// An obstacle sits just past this end, so access was modelled.
    pub obstacle_at_exit: bool,
}

/// Line of sight down one hole, both ways, on the written part.
fn bore_ends(
    bore: &Bore,
    part: &TriBvh,
    span: f64,
    solids: &[TriBvh],
    obstacles: &[TriBvh],
    chord: f64,
) -> Vec<BoreEnd> {
    let half = bore.half_length();
    let origins = bore.ray_origins(chord);
    let mid = 0.5 * (bore.lo + bore.hi);
    [1.0, -1.0]
        .iter()
        .map(|&sign| {
            let d = bore.axis.map(|x| sign * x);
            let (mut clear, mut closed) = (None::<f64>, None::<f64>);
            for &o in &origins {
                let cad = first_hit(solids, o, d, span);
                if let Some(c) = cad {
                    closed = Some(closed.map_or(c - half, |x: f64| x.min(c - half)));
                }
                if let Some((t, _)) = part.first_hit(o, d, span)
                    && cad.is_none_or(|c| t < c - 2.0 * chord)
                {
                    clear = Some(clear.map_or(t - half, |x: f64| x.min(t - half)));
                }
            }
            let probe = half + (2.0 * chord).max(0.01);
            let exit = [0, 1, 2].map(|x| bore.point[x] + mid * bore.axis[x] + probe * d[x]);
            BoreEnd {
                direction: sign,
                clear_mm: clear,
                cad_closed_at_mm: closed,
                obstacle_at_exit: obstacles.iter().any(|b| b.contains(exit)),
            }
        })
        .collect()
}

/// Facing wall pairs of a preserve body that end up under material: holes, slots
/// and pockets, found by shooting each facet's normal at its own shell. A pair is
/// the same whether or not it was listed, but a listed one has passed check (c),
/// so anything reported here is either unlisted or was already a failure.
#[derive(Clone, Debug, Serialize)]
pub struct CoveredWall {
    pub body: String,
    pub wall_area_mm2: f64,
    pub exposed_area_mm2: f64,
    /// Printer frame, on the part as written.
    pub bbox_min_mm: [f64; 3],
    pub bbox_max_mm: [f64; 3],
}

fn covered_walls(
    preserve: &[ExactBody],
    output: &TriMesh,
    z_shift: f64,
    chord: f64,
) -> Vec<CoveredWall> {
    let mut out = Vec::new();
    for body in preserve {
        let mut placed = body.mesh.clone();
        placed.translate([0.0, 0.0, z_shift]);
        for shell in split_components(&placed) {
            let Some((lo, hi)) = shell.bbox() else {
                continue;
            };
            let reach = (0..3).map(|a| hi[a] - lo[a]).sum::<f64>();
            let bvh = TriBvh::new(&shell);
            let normal = |t: usize| {
                let [a, b, c] = shell.triangles[t].map(|v| shell.positions[v as usize]);
                unit(cross(sub(b, a), sub(c, a)))
            };
            let facing: Vec<bool> = (0..shell.triangles.len())
                .map(|t| {
                    let Some(n) = normal(t) else { return false };
                    let [a, b, c] = shell.triangles[t].map(|v| shell.positions[v as usize]);
                    let from = [0, 1, 2].map(|x| (a[x] + b[x] + c[x]) / 3.0 + 1e-6 * n[x]);
                    bvh.first_hit(from, n, reach).is_some_and(|(_, hit)| {
                        let h = bvh.triangle(hit);
                        unit(cross(sub(h[1], h[0]), sub(h[2], h[0])))
                            .is_some_and(|m| dot(m, n) <= -0.9)
                    })
                })
                .collect();
            // Connected groups over shared edges, in triangle order.
            let mut by_edge: std::collections::BTreeMap<(u32, u32), Vec<u32>> = Default::default();
            for (t, tri) in shell.triangles.iter().enumerate() {
                if facing[t] {
                    for e in 0..3 {
                        let (a, b) = (tri[e], tri[(e + 1) % 3]);
                        by_edge
                            .entry((a.min(b), a.max(b)))
                            .or_default()
                            .push(t as u32);
                    }
                }
            }
            let mut seen = vec![false; shell.triangles.len()];
            for t0 in 0..shell.triangles.len() {
                if !facing[t0] || seen[t0] {
                    continue;
                }
                seen[t0] = true;
                let mut group = vec![t0 as u32];
                let mut stack = vec![t0];
                while let Some(t) = stack.pop() {
                    let tri = shell.triangles[t];
                    for e in 0..3 {
                        let (a, b) = (tri[e], tri[(e + 1) % 3]);
                        for &o in by_edge.get(&(a.min(b), a.max(b))).into_iter().flatten() {
                            if !seen[o as usize] {
                                seen[o as usize] = true;
                                group.push(o);
                                stack.push(o as usize);
                            }
                        }
                    }
                }
                group.sort_unstable();
                let patch = submesh(&shell, &group);
                let wall = area_of(&shell, &group);
                let (exposed, _) = exposed_surface(&patch, output, chord);
                if (wall - exposed) / wall > INTERFACE_AREA_TOLERANCE {
                    let (l, h) = patch.bbox().unwrap_or((lo, hi));
                    out.push(CoveredWall {
                        body: body.name.clone(),
                        wall_area_mm2: wall,
                        exposed_area_mm2: exposed,
                        bbox_min_mm: l,
                        bbox_max_mm: h,
                    });
                }
            }
        }
    }
    out
}

/// A flat (z-up) polygon clipped by a convex counter-clockwise polygon.
fn clip_polygon(subject: Vec<[f64; 2]>, clip: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out = subject;
    for i in 0..clip.len() {
        if out.is_empty() {
            break;
        }
        let (a, b) = (clip[i], clip[(i + 1) % clip.len()]);
        let side = |p: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        let input = std::mem::take(&mut out);
        for j in 0..input.len() {
            let (p, q) = (input[j], input[(j + 1) % input.len()]);
            let (sp, sq) = (side(p), side(q));
            if sp >= 0.0 {
                out.push(p);
            }
            if (sp > 0.0 && sq < 0.0) || (sp < 0.0 && sq > 0.0) {
                let t = sp / (sp - sq);
                out.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
            }
        }
    }
    out
}

fn polygon_area(p: &[[f64; 2]]) -> f64 {
    let mut a = 0.0;
    for i in 0..p.len() {
        let (u, v) = (p[i], p[(i + 1) % p.len()]);
        a += u[0] * v[1] - u[1] * v[0];
    }
    0.5 * a
}

/// The part of `patch` that `output` still shows: for each patch triangle, the
/// output triangles lying in its plane within `tolerance` and facing the same
/// way, cut to its footprint. Whole-triangle tags would not do: the boolean
/// re-triangulates a flat region, so one output triangle can run past the CAD
/// face into coplanar TO material, or across a `within` cut. Returns the area
/// inside the patch and those pieces, on the output's surface.
pub fn exposed_surface(patch: &TriMesh, output: &TriMesh, tolerance: f64) -> (f64, TriMesh) {
    let bvh = TriBvh::new(output);
    let mut pieces = TriMesh::new();
    let mut area = 0.0;
    let mut found = Vec::new();
    for t in &patch.triangles {
        let [a, b, c] = t.map(|v| patch.positions[v as usize]);
        let Some(n) = unit(cross(sub(b, a), sub(c, a))) else {
            continue;
        };
        let Some(u) = unit(sub(b, a)) else { continue };
        let v = cross(n, u);
        let flat = |p: [f64; 3]| [dot(sub(p, a), u), dot(sub(p, a), v)];
        let footprint = [flat(a), flat(b), flat(c)];
        let patch_area = polygon_area(&footprint);
        let lo = [0, 1, 2].map(|x| a[x].min(b[x]).min(c[x]) - tolerance);
        let hi = [0, 1, 2].map(|x| a[x].max(b[x]).max(c[x]) + tolerance);
        found.clear();
        bvh.query_box(lo, hi, &mut found);
        found.sort_unstable();
        let mut here = 0.0;
        for &o in &found {
            let tri = bvh.triangle(o);
            let Some(no) = unit(cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]))) else {
                continue;
            };
            if dot(no, n) < 0.9 || tri.iter().any(|p| dot(sub(*p, a), n).abs() > tolerance) {
                continue;
            }
            let piece = clip_polygon(tri.iter().map(|p| flat(*p)).collect(), &footprint);
            if piece.len() < 3 {
                continue;
            }
            here += polygon_area(&piece);
            // Back onto the output triangle's own plane, for the deviation.
            let denominator = dot(no, n);
            let base = pieces.positions.len() as u32;
            for q in &piece {
                let on_patch = [0, 1, 2].map(|x| a[x] + q[0] * u[x] + q[1] * v[x]);
                let d = dot(no, sub(tri[0], on_patch)) / denominator;
                pieces
                    .positions
                    .push([0, 1, 2].map(|x| on_patch[x] + d * n[x]));
            }
            for k in 1..piece.len() as u32 - 1 {
                pieces.push_triangle([base, base + k, base + k + 1], 0);
            }
        }
        area += here.min(patch_area);
    }
    (area, pieces)
}

fn interface_result(
    i: &InterfacePatch,
    output: &TriMesh,
    z_shift: f64,
    chord: f64,
    h: f64,
) -> Result<(InterfaceResult, Vec<String>), String> {
    let mut patch = i.patch.mesh.clone();
    patch.translate([0.0, 0.0, z_shift]);
    let cad_area = i.patch.area_mm2;
    let (exposed, pieces) = exposed_surface(&patch, output, chord);
    let shortfall = (cad_area - exposed) / cad_area;
    let name = &i.patch.region;
    let mut failures = Vec::new();
    if shortfall.abs() > INTERFACE_AREA_TOLERANCE {
        failures.push(format!(
            "INTERFACE_COVERED [{name}]: {exposed:.4} of {cad_area:.4} mm2 exposed (shortfall \
             {shortfall:.2e}, limit {INTERFACE_AREA_TOLERANCE:.0e}); material covers this face, \
             so add an obstacle envelope over it"
        ));
    }
    let (deviation, samples) = if pieces.triangles.is_empty() {
        (None, 0)
    } else {
        let spacing = (0.25 * h).max((cad_area / SAMPLES_PER_REGION).sqrt());
        let d = hausdorff_sampled(&pieces, &patch, spacing)?;
        (Some(d.max()), d.samples)
    };
    if let Some(d) = deviation
        && d > chord
    {
        failures.push(format!(
            "INTERFACE_DEVIATION [{name}]: {d:.6} mm > chord {chord} mm"
        ));
    }
    Ok((
        InterfaceResult {
            region: name.clone(),
            cad_area_mm2: cad_area,
            exposed_area_mm2: exposed,
            area_shortfall: shortfall,
            max_deviation_mm: deviation,
            samples,
            bore_ends: Vec::new(),
            passed: failures.is_empty(),
        },
        failures,
    ))
}

fn boxes_share_volume(a: &TriMesh, b: &TriMesh) -> bool {
    match (a.bbox(), b.bbox()) {
        (Some((al, ah)), Some((bl, bh))) => (0..3).all(|x| al[x] < bh[x] && bl[x] < ah[x]),
        _ => false,
    }
}

/// Names of the preserve bodies a shell carries faces of.
fn preserve_on_shell(shell: &TriMesh, preserve: &[ExactBody], chord: f64, z: f64) -> Vec<String> {
    preserve
        .iter()
        .filter(|b| {
            let mut source = b.mesh.clone();
            source.translate([0.0, 0.0, z]);
            match_source_faces(shell, &source, chord)
                .iter()
                .any(Option::is_some)
        })
        .map(|b| b.name.clone())
        .collect()
}

/// A sealed cavity that must not be filled: it holds or touches an obstacle, or
/// it is entirely preserve faces (a hollow CAD body). Names why, or `None`.
fn void_reason(
    shell: &TriMesh,
    preserve: &[ExactBody],
    obstacles: &[ExactBody],
    chord: f64,
) -> Option<String> {
    let inside = TriBvh::new(shell);
    for o in obstacles {
        let bvh = TriBvh::new(&o.mesh);
        let holds = o.mesh.positions.iter().any(|&p| inside.contains(p));
        let touches = shell
            .positions
            .iter()
            .any(|&p| bvh.contains(p) || bvh.closest_within(p, chord).is_some());
        if holds || touches {
            return Some(format!("obstacle {}", o.name));
        }
    }
    for b in preserve {
        let faces = match_source_faces(shell, &b.mesh, chord);
        if !faces.is_empty() && faces.iter().all(Option::is_some) {
            return Some(format!("hollow preserve body {}", b.name));
        }
    }
    None
}

/// Drop what check (b) allows to be dropped, and fill sealed cavities (inspect_3mf
/// takes one surface, and a slicer cannot print a sealed void anyway). Keeps the
/// largest solid, cavities that must not be filled, and fragments that are too
/// large or carry a preserve body, which fail later.
fn drop_fragments(
    mesh: &TriMesh,
    preserve: &[ExactBody],
    obstacles: &[ExactBody],
    chord: f64,
    report: &mut ExactOutputReport,
    warnings: &mut Vec<String>,
) -> Result<TriMesh, String> {
    let shells = split_components(mesh);
    let volumes: Vec<f64> = shells.iter().map(TriMesh::signed_volume).collect();
    let total: f64 = volumes.iter().filter(|v| **v > 0.0).sum();
    let main = volumes
        .iter()
        .enumerate()
        .fold((0, f64::NEG_INFINITY), |best, (i, v)| {
            if *v > best.1 { (i, *v) } else { best }
        })
        .0;
    let mut keep = vec![true; shells.len()];
    let (mut dropped, mut lost, mut specks) = (0, 0.0, 0);
    for (i, &v) in volumes.iter().enumerate() {
        if i == main {
            continue;
        }
        if v.abs() < SPECK_MM3 {
            keep[i] = false;
            specks += 1;
        } else if v > 0.0
            && v < FRAGMENT_FRACTION * total
            && preserve_on_shell(&shells[i], preserve, chord, 0.0).is_empty()
        {
            keep[i] = false;
            dropped += 1;
            lost += v;
        } else if v < 0.0 && void_reason(&shells[i], preserve, obstacles, chord).is_none() {
            keep[i] = false;
            report.voids_filled += 1;
            report.void_volume_filled_mm3 -= v;
        }
    }
    if report.voids_filled > 0 {
        warnings.push(format!(
            "ENCLOSED_VOIDS_FILLED: {} sealed cavities, {:.3} mm3 in all, are now solid",
            report.voids_filled, report.void_volume_filled_mm3
        ));
    }
    if dropped > 0 {
        warnings.push(format!(
            "FRAGMENTS_DROPPED: {dropped} bodies, {lost:.3} mm3 in all, each under {:.1}% of \
             the part volume",
            100.0 * FRAGMENT_FRACTION
        ));
    }
    if specks > 0 {
        warnings.push(format!(
            "BOOLEAN_SPECKS_DROPPED: {specks} shells under {SPECK_MM3} mm3"
        ));
    }
    report.fragments_dropped = dropped + specks;
    report.fragment_volume_dropped_mm3 = lost;
    merge(&shells, |i| keep[i])
}

/// M_to as far as the booleans start from.
fn build_to_mesh(
    input: &ExactInput<'_>,
    report: &mut ExactOutputReport,
    warnings: &mut Vec<String>,
) -> Result<TriMesh, String> {
    let g = input.geometry;
    let t = Instant::now();
    let (extended, classes) =
        extend_into_void(input.grid, input.classes, input.field, g.void_extension_mm);
    let smoothed = smooth_field(input.grid, &classes, &extended, g.field_smooth_mm);
    let field = nodal_field(input.grid, &classes, &smoothed);
    let mesh = mtet::marching_tetrahedra(&field, input.threshold)?;
    report.triangles.marching = mesh.triangles.len();
    if mesh.triangles.is_empty() {
        report.timing.marching_s = t.elapsed().as_secs_f64();
        return Ok(mesh);
    }
    let c = check(&mesh);
    if c.boundary_edges + c.nonmanifold_edges + c.misoriented_edges + c.nonmanifold_vertices > 0 {
        return Err(format!("MARCHING_TETRAHEDRA_NOT_CLOSED: {c:?}"));
    }
    // Small bodies, and small sealed voids, which are filled by dropping them.
    let shells = split_components(&mesh);
    let volumes: Vec<f64> = shells.iter().map(TriMesh::signed_volume).collect();
    let total: f64 = volumes.iter().filter(|v| **v > 0.0).sum();
    let keep: Vec<bool> = volumes
        .iter()
        .map(|v| v.abs() >= FRAGMENT_FRACTION * total)
        .collect();
    report.small_components_dropped = keep.iter().filter(|k| !**k).count();
    if report.small_components_dropped > 0 {
        warnings.push(format!(
            "TO_SMALL_COMPONENTS_DROPPED: {} shells of the extracted surface, each under {:.1}% \
             of its volume",
            report.small_components_dropped,
            100.0 * FRAGMENT_FRACTION
        ));
    }
    let mut mesh = merge(&shells, |i| keep[i])?;
    report.triangles.after_small_components = mesh.triangles.len();
    report.timing.marching_s = t.elapsed().as_secs_f64();

    let t = Instant::now();
    let locked = locked_vertices(&mesh, input.grid, &classes);
    taubin(
        &mut mesh,
        g.smooth_passes,
        TAUBIN_LAMBDA,
        TAUBIN_MU,
        Some(&locked),
    )?;
    report.timing.smooth_s = t.elapsed().as_secs_f64();

    // The budget covers the output, so leave room for the CAD triangles.
    let t = Instant::now();
    let cad: usize = g
        .preserve
        .iter()
        .chain(&g.obstacles)
        .map(|b| b.mesh.triangles.len())
        .sum();
    let target = g.max_triangles.saturating_sub(cad).max(g.max_triangles / 4);
    let (decimated, d) = decimate(
        &mesh,
        DecimateOptions {
            max_triangles: target,
            max_error: 0.25 * input.grid.h_mm,
        },
        None,
    )?;
    report.decimate_reached_target = d.reached_target;
    report.decimate_max_error_mm = d.max_error;
    if !d.reached_target {
        warnings.push(format!(
            "DECIMATION_STOPPED_ABOVE_TARGET: {} triangles, target {target}, error bound {} mm",
            d.triangles_after,
            0.25 * input.grid.h_mm
        ));
    }
    report.triangles.after_decimation = decimated.triangles.len();
    report.timing.decimate_s = t.elapsed().as_secs_f64();
    report.to_volume_mm3 = decimated.signed_volume();
    Ok(decimated)
}

/// `((M_to ∩ Design) ∪ Preserve) − Obstacles`, with interface bodies as the exact
/// operand throughout.
fn booleans(
    input: &ExactInput<'_>,
    to: &TriMesh,
    report: &mut ExactOutputReport,
) -> Result<TriMesh, String> {
    let g = input.geometry;
    let b = Boolmesh::default();
    let t = Instant::now();
    let design_refs: Vec<&TriMesh> = g.design.iter().map(|x| &x.mesh).collect();
    let design = union_all(&b, &design_refs)?;
    let mut part = b.intersect(&design, to)?;
    report.triangles.after_design_intersect = part.triangles.len();
    report.timing.design_intersect_s = t.elapsed().as_secs_f64();

    let t = Instant::now();
    let keep_outs = hole_keep_outs(&g.interfaces, &g.preserve, g.chord_mm, g.hole_access_mm)?;
    report.keep_outs = keep_outs.len();
    for k in &keep_outs {
        if boxes_share_volume(&part, k) {
            part = b.subtract(&part, k)?;
        }
    }
    report.triangles.after_keep_outs = part.triangles.len();
    report.timing.keep_outs_s = t.elapsed().as_secs_f64();

    let t = Instant::now();
    let preserve_refs: Vec<&TriMesh> = g.preserve.iter().map(|x| &x.mesh).collect();
    let preserve = union_all(&b, &preserve_refs)?;
    part = b.union(&preserve, &part)?;
    report.triangles.after_preserve_union = part.triangles.len();
    report.timing.preserve_union_s = t.elapsed().as_secs_f64();

    let t = Instant::now();
    for o in &g.obstacles {
        if boxes_share_volume(&part, &o.mesh) {
            part = b.subtract(&part, &o.mesh)?;
        }
    }
    report.triangles.after_obstacle_subtract = part.triangles.len();
    report.timing.obstacle_subtract_s = t.elapsed().as_secs_f64();

    let t = Instant::now();
    let walls: Vec<&TriMesh> = g
        .obstacles
        .iter()
        .chain(&g.design)
        .map(|x| &x.mesh)
        .collect();
    let solids: Vec<&TriMesh> = g.preserve.iter().map(|x| &x.mesh).collect();
    let (part, s) = remove_cad_slivers(&b, part, &walls, &solids, SLIVER_MM)?;
    report.slivers = s;
    report.triangles.after_slivers = part.triangles.len();
    report.timing.slivers_s = t.elapsed().as_secs_f64();
    Ok(part)
}

/// Free space between two CAD walls (obstacle or design-space faces) narrower
/// than this (mm) carries no material.
pub const SLIVER_MM: f64 = 0.1;
/// Distance (mm) within which a point counts as lying on a CAD wall.
const ON_WALL_MM: f64 = 1e-6;
/// Thin triangles smaller than this (mm2) are boolean residue, not walls.
const SLIVER_MIN_AREA_MM2: f64 = 1e-6;
/// Each sliver's cutting hull is grown by this (mm), so none of its faces is
/// coplanar with a part face (boolmesh leaves zero-volume residue on faces
/// coplanar only to round-off, and its triangulation of that residue changes
/// from run to run). Where the sliver stands on the part the cut goes this
/// deep into the face below it, far below anything printable.
const SLIVER_GROW_MM: f64 = 1e-3;

/// `report.json` `exact_output.slivers`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct SliverReport {
    pub limit_mm: f64,
    /// Part triangles on a CAD wall whose inward ray met another CAD wall
    /// within `limit_mm` and that make up a whole sliver.
    pub thin_triangles: usize,
    /// Slivers found and removed.
    pub found: usize,
    pub removed: usize,
    pub removed_mm3: f64,
    /// Slivers not removed because the hull cut would have taken more than
    /// twice their area x thickness (so it would have reached real material).
    pub rejected: usize,
    /// Bounding boxes of the removed slivers.
    pub boxes_mm: Vec<[[f64; 3]; 2]>,
}

/// Remove slivers of material in free space thinner than `limit` between CAD
/// walls. Such a pocket is where two keep-outs (or a keep-out and the design
/// boundary) nearly touch: the M3 mount's belt keep-out corner lies 0.036 mm
/// outside the M3 access cylinder, so the TO material that runs into both
/// leaves a 2.6 mm tall fin in the gap after the exact subtraction. Voxels
/// cannot see a gap that small, so it is cleaned on the mesh:
/// - a part triangle is thin when it lies on a wall and its inward ray meets
///   another wall within `limit` (faces on preserve bodies, and gaps whose
///   middle lies in one, stay as modelled);
/// - edge-connected thin triangles form a sliver, unless the gap only narrows
///   to a tip there (see [`sliver_clusters`]);
/// - each sliver's convex hull (its vertices and the far-wall hits), grown by
///   [`SLIVER_GROW_MM`], is subtracted. Its other sides lie in keep-out space or
///   outside the design, so it takes only the sliver, unless the sliver curves
///   round real material: a cut that removes more than twice the sliver's area
///   x thickness is not applied and is counted in `rejected`.
fn remove_cad_slivers(
    b: &Boolmesh,
    mut part: TriMesh,
    walls: &[&TriMesh],
    preserve: &[&TriMesh],
    limit: f64,
) -> Result<(TriMesh, SliverReport), String> {
    let mut rep = SliverReport {
        limit_mm: limit,
        ..Default::default()
    };
    if part.triangles.is_empty() {
        return Ok((part, rep));
    }
    let wall_bvh: Vec<TriBvh> = walls.iter().map(|m| TriBvh::new(m)).collect();
    let solid_bvh: Vec<TriBvh> = preserve.iter().map(|m| TriBvh::new(m)).collect();
    let on = |bvh: &[TriBvh], p: [f64; 3]| {
        bvh.iter()
            .any(|x| x.closest_within(p, ON_WALL_MM).is_some())
    };
    let corners = |m: &TriMesh, t: usize| m.triangles[t].map(|v| m.positions[v as usize]);
    let centroid = |c: &[[f64; 3]; 3]| [0, 1, 2].map(|a| (c[0][a] + c[1][a] + c[2][a]) / 3.0);
    let bvh = TriBvh::new(&part);
    // (triangle, thickness, far-wall point, far-wall triangle)
    let thin: Vec<(usize, f64, [f64; 3], usize)> = (0..part.triangles.len())
        .into_par_iter()
        .filter_map(|t| {
            let c = corners(&part, t);
            let e = cross(sub(c[1], c[0]), sub(c[2], c[0]));
            if 0.5 * dot(e, e).sqrt() < SLIVER_MIN_AREA_MM2 {
                return None;
            }
            let n = unit(e)?;
            let m = centroid(&c);
            if !on(&wall_bvh, m) || on(&solid_bvh, m) {
                return None;
            }
            let inward = n.map(|x| -x);
            let start = 1e-7;
            let p = [0, 1, 2].map(|a| m[a] + start * inward[a]);
            let (at, hit) = bvh.first_hit(p, inward, limit)?;
            let d = at + start;
            let q = [0, 1, 2].map(|a| m[a] + d * inward[a]);
            let mid = [0, 1, 2].map(|a| m[a] + 0.5 * d * inward[a]);
            (on(&wall_bvh, q) && !solid_bvh.iter().any(|s| s.contains(mid))).then_some((
                t,
                d,
                q,
                hit as usize,
            ))
        })
        .collect();
    if thin.is_empty() {
        return Ok((part, rep));
    }
    let clusters = sliver_clusters(&part, &thin, |u, edge| {
        // The wall continues into `u`: still thin just across the shared edge?
        let c = corners(&part, u);
        let cu = centroid(&c);
        if !on(&wall_bvh, cu) {
            return false;
        }
        let Some(n) = unit(cross(sub(c[1], c[0]), sub(c[2], c[0]))) else {
            return false;
        };
        let [a, b] = edge.map(|v| part.positions[v as usize]);
        let e = [0, 1, 2].map(|k| 0.5 * (a[k] + b[k]));
        let Some(step) = unit(sub(cu, e)) else {
            return false;
        };
        let p = [0, 1, 2].map(|k| e[k] + 1e-3 * step[k] - 1e-7 * n[k]);
        // ...and between two walls: a gap that goes on narrowing between CAD
        // faces. A knife edge between a wall and the TO surface below a fin
        // (the M5 supportless mount) is ordinary geometry and does not stop
        // the fin above it from being removed.
        let inward = n.map(|x| -x);
        bvh.first_hit(p, inward, 2.0 * limit)
            .is_some_and(|(at, _)| on(&wall_bvh, [0, 1, 2].map(|k| p[k] + at * inward[k])))
    });
    // Gather every sliver from this mesh before any cut renumbers it.
    let slivers: Vec<(usize, f64, Vec<[f64; 3]>)> = clusters
        .iter()
        .map(|cluster| {
            let mut points = Vec::new();
            let mut expected = 0.0;
            for &k in cluster {
                let (t, d, q, _) = thin[k];
                let c = corners(&part, t);
                let e = cross(sub(c[1], c[0]), sub(c[2], c[0]));
                expected += 0.5 * dot(e, e).sqrt() * d;
                points.extend_from_slice(&c);
                points.push(q);
            }
            (cluster.len(), expected, points)
        })
        .collect();
    for (members, expected, points) in slivers {
        rep.found += 1;
        let Some(mut hull) = convex_hull(&points) else {
            rep.rejected += 1;
            continue;
        };
        let (lo, hi) = hull.bbox().unwrap_or(([0.0; 3], [0.0; 3]));
        let mid = [0, 1, 2].map(|a| 0.5 * (lo[a] + hi[a]));
        for p in &mut hull.positions {
            if let Some(u) = unit(sub(*p, mid)) {
                *p = [0, 1, 2].map(|a| p[a] + SLIVER_GROW_MM * u[a]);
            }
        }
        let cut = b.subtract(&part, &hull)?;
        let removed = part.signed_volume() - cut.signed_volume();
        if cut.triangles.is_empty() || removed > 2.0 * expected + 1e-6 {
            rep.rejected += 1;
            continue;
        }
        rep.removed += 1;
        rep.thin_triangles += members;
        rep.removed_mm3 += removed;
        rep.boxes_mm.push([lo, hi]);
        part = cut;
    }
    Ok((part, rep))
}

/// Convex hull of `points` (incremental; points within 1e-9 of the scale of a
/// face count as on it), as a closed outward-oriented mesh. `None` when the
/// points are (nearly) coplanar.
fn convex_hull(points: &[[f64; 3]]) -> Option<TriMesh> {
    let n = points.len();
    if n < 4 {
        return None;
    }
    let (mut lo, mut hi) = (points[0], points[0]);
    for p in points {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    let scale = (0..3).map(|a| hi[a] - lo[a]).fold(0.0, f64::max);
    let eps = 1e-9 * scale.max(1e-9);
    // Initial tetrahedron: farthest pair, farthest from their line, farthest
    // from their plane.
    let i0 = 0;
    let i1 = (0..n).max_by(|&a, &b| {
        let da = sub(points[a], points[i0]);
        let db = sub(points[b], points[i0]);
        dot(da, da).total_cmp(&dot(db, db))
    })?;
    let line = sub(points[i1], points[i0]);
    let i2 = (0..n).max_by(|&a, &b| {
        let ca = cross(line, sub(points[a], points[i0]));
        let cb = cross(line, sub(points[b], points[i0]));
        dot(ca, ca).total_cmp(&dot(cb, cb))
    })?;
    let normal = cross(line, sub(points[i2], points[i0]));
    let nn = dot(normal, normal).sqrt();
    if nn <= eps * dot(line, line).sqrt() {
        return None;
    }
    let i3 = (0..n).max_by(|&a, &b| {
        dot(normal, sub(points[a], points[i0]))
            .abs()
            .total_cmp(&dot(normal, sub(points[b], points[i0])).abs())
    })?;
    if dot(normal, sub(points[i3], points[i0])).abs() / nn <= eps {
        return None;
    }
    let plane = |f: [usize; 3]| {
        let nrm = cross(
            sub(points[f[1]], points[f[0]]),
            sub(points[f[2]], points[f[0]]),
        );
        (nrm, dot(nrm, points[f[0]]))
    };
    let above = |f: [usize; 3], p: [f64; 3]| {
        let (nrm, off) = plane(f);
        let l = dot(nrm, nrm).sqrt();
        l > 0.0 && (dot(nrm, p) - off) / l > eps
    };
    let mut faces: Vec<[usize; 3]> = Vec::new();
    let tet = [i0, i1, i2, i3];
    for skip in 0..4 {
        let f: Vec<usize> = (0..4).filter(|&k| k != skip).map(|k| tet[k]).collect();
        let mut f = [f[0], f[1], f[2]];
        if above(f, points[tet[skip]]) {
            f.swap(1, 2);
        }
        faces.push(f);
    }
    for (p, &pt) in points.iter().enumerate() {
        if tet.contains(&p) {
            continue;
        }
        let visible: Vec<bool> = faces.iter().map(|f| above(*f, pt)).collect();
        if !visible.iter().any(|v| *v) {
            continue;
        }
        let mut horizon = Vec::new();
        for (k, f) in faces.iter().enumerate() {
            if !visible[k] {
                continue;
            }
            for i in 0..3 {
                let (a, b) = (f[i], f[(i + 1) % 3]);
                let shared = faces.iter().enumerate().any(|(m, g)| {
                    visible[m] && m != k && (0..3).any(|j| g[j] == b && g[(j + 1) % 3] == a)
                });
                if !shared {
                    horizon.push((a, b));
                }
            }
        }
        let mut kept: Vec<[usize; 3]> = faces
            .iter()
            .zip(&visible)
            .filter(|(_, v)| !**v)
            .map(|(f, _)| *f)
            .collect();
        for (a, b) in horizon {
            kept.push([a, b, p]);
        }
        faces = kept;
    }
    let mut mesh = TriMesh::new();
    let mut map = vec![u32::MAX; n];
    for f in &faces {
        let mut t = [0u32; 3];
        for (k, &v) in f.iter().enumerate() {
            if map[v] == u32::MAX {
                map[v] = mesh.push_vertex(points[v]).ok()?;
            }
            t[k] = map[v];
        }
        mesh.push_triangle(t, 0);
    }
    Some(mesh)
}

/// Clusters of the `thin` entries (indices into it), joined across shared edges
/// and across the gap (a thin triangle and the one its ray hit), that make up a
/// whole sliver.
/// A cluster is dropped when one of its edges borders a triangle in the same
/// plane that is not thin itself but for which `tapers(neighbour, edge)` holds:
/// the same wall, still under twice the limit to another wall just across the
/// edge. There the
/// gap only narrows to a tip (two walls meeting at an angle, the edge of a
/// larger body), and cutting the thin part would leave a ragged step on a flat
/// face. Where the thickness jumps at the edge (a fin standing on a face of the
/// part), the cut ends on that face and leaves it flat.
fn sliver_clusters(
    part: &TriMesh,
    thin: &[(usize, f64, [f64; 3], usize)],
    tapers: impl Fn(usize, [u32; 2]) -> bool,
) -> Vec<Vec<usize>> {
    use std::collections::HashMap;
    let mut edges: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (t, tri) in part.triangles.iter().enumerate() {
        for i in 0..3 {
            let (a, b) = (tri[i], tri[(i + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(t);
        }
    }
    let index: HashMap<usize, usize> = thin
        .iter()
        .enumerate()
        .map(|(k, (t, _, _, _))| (*t, k))
        .collect();
    let mut parent: Vec<usize> = (0..thin.len()).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    let normal = |t: usize| {
        let c = part.triangles[t].map(|v| part.positions[v as usize]);
        unit(cross(sub(c[1], c[0]), sub(c[2], c[0]))).unwrap_or([0.0; 3])
    };
    let mut open = vec![false; thin.len()];
    for (k, &(t, _, _, hit)) in thin.iter().enumerate() {
        // The two sides of one sliver.
        if let Some(&j) = index.get(&hit) {
            let (ra, rb) = (find(&mut parent, k), find(&mut parent, j));
            parent[ra] = rb;
        }
        let tri = part.triangles[t];
        for i in 0..3 {
            let (a, b) = (tri[i], tri[(i + 1) % 3]);
            for &u in edges
                .get(&(a.min(b), a.max(b)))
                .map_or(&[][..], Vec::as_slice)
            {
                if u == t {
                    continue;
                }
                if let Some(&j) = index.get(&u) {
                    let (ra, rb) = (find(&mut parent, k), find(&mut parent, j));
                    parent[ra] = rb;
                } else if dot(normal(t), normal(u)) > 0.99 && tapers(u, [a, b]) {
                    open[k] = true;
                }
            }
        }
    }
    let mut open_root = vec![false; thin.len()];
    for (k, &o) in open.iter().enumerate() {
        if o {
            let r = find(&mut parent, k);
            open_root[r] = true;
        }
    }
    // Clusters in order of their first member, members ascending.
    let mut slot = vec![usize::MAX; thin.len()];
    let mut out: Vec<Vec<usize>> = Vec::new();
    for k in 0..thin.len() {
        let r = find(&mut parent, k);
        if open_root[r] {
            continue;
        }
        if slot[r] == usize::MAX {
            slot[r] = out.len();
            out.push(Vec::new());
        }
        out[slot[r]].push(k);
    }
    out
}

/// Run the stage. `Err` only for I/O on the output directory; a part that cannot
/// be made, or fails a check, is `written: false` with the reasons in the report.
pub fn run(input: &ExactInput<'_>, out: &Path) -> Result<ExactOutcome, String> {
    run_staged(input, out, true)
}

/// Candidate file names of [`run_staged`] with `commit` false.
pub const CANDIDATE_STL: &str = "part.candidate.stl";
pub const CANDIDATE_3MF: &str = "part.candidate.3mf";

/// [`run`]; with `commit` false a part that passes its checks stays in
/// [`CANDIDATE_STL`] and [`CANDIDATE_3MF`] (`written` true, `files` naming
/// them) for the caller to rename to `part.stl` / `part.3mf` or delete (the
/// strength check gates it).
pub fn run_staged(
    input: &ExactInput<'_>,
    out: &Path,
    commit: bool,
) -> Result<ExactOutcome, String> {
    let g = input.geometry;
    let mut warnings = Vec::new();
    let mut report = ExactOutputReport {
        chord_mm: g.chord_mm,
        threshold: input.threshold,
        bodies: g
            .design
            .iter()
            .chain(&g.preserve)
            .chain(&g.obstacles)
            .map(|b| BodyVolume {
                name: b.name.clone(),
                role: b.role.as_str(),
                volume_mm3: b.mesh.signed_volume(),
                triangles: b.mesh.triangles.len(),
            })
            .collect(),
        ..Default::default()
    };
    let candidate_stl = out.join(CANDIDATE_STL);
    let candidate_3mf = out.join(CANDIDATE_3MF);

    let built = build_to_mesh(input, &mut report, &mut warnings)
        .and_then(|to| booleans(input, &to, &mut report))
        .and_then(|part| {
            let part = drop_fragments(
                &part,
                &g.preserve,
                &g.obstacles,
                g.chord_mm,
                &mut report,
                &mut warnings,
            )?;
            report.triangles.after_fragments = part.triangles.len();
            if part.triangles.is_empty() {
                return Err("PART_EMPTY: no material and no preserve body".to_string());
            }
            let z = part.bbox().map_or(0.0, |(lo, _)| 0.0 - lo[2]);
            let mut placed = part;
            if z != 0.0 {
                placed.translate([0.0, 0.0, z]);
            }
            report.z_shift_mm = z;
            let (safe, f) = float32_safe(&placed, MIN_EDGE_MM, 0.25 * input.grid.h_mm)?;
            report.float32_collapsed_edges = f.collapsed_edges;
            report.float32_nudged_vertices = f.nudged_vertices;
            Ok(safe)
        });
    let safe = match built {
        Ok(m) => m,
        Err(e) => {
            report.failures.push(format!("EXACT_PIPELINE_FAILED: {e}"));
            return Ok(ExactOutcome {
                written: false,
                check: check(&TriMesh::new()),
                fits: false,
                within_bed: false,
                on_bed: false,
                extent_mm: [0.0; 3],
                warnings,
                report,
            });
        }
    };

    let s = &report.slivers;
    if s.removed_mm3 > 0.0 {
        warnings.push(format!(
            "CAD_SLIVERS_REMOVED: {:.5} mm3 of material in gaps under {} mm between keep-outs or \
             the design boundary ({} faces in {} slivers)",
            s.removed_mm3, s.limit_mm, s.thin_triangles, s.removed
        ));
    }
    if s.rejected > 0 {
        warnings.push(format!(
            "CAD_SLIVER_KEPT: {} slivers under {} mm between keep-outs were not removed: \
             cutting their hull would have taken real material",
            s.rejected, s.limit_mm
        ));
    }

    // Everything from here on looks at the files.
    let t = Instant::now();
    stl::write_binary_file(
        &safe,
        &format!("gendesign {} M2 exact mm", input.name),
        &candidate_stl,
    )?;
    threemf::write_file(&safe, input.name, &candidate_3mf)?;
    let mut back = stl::read_any_file(&candidate_stl)?;
    back.weld_exact();
    let c = check(&back);
    report.triangles.written = c.triangles;

    let shells = split_components(&back);

    // (a)
    let mut closed = c.watertight;
    if !c.watertight {
        report.failures.push(format!(
            "PART_NOT_CLOSED: read back from part.stl: boundary {} nonmanifold edges {} \
             misoriented {} nonmanifold vertices {} degenerate {} volume {}",
            c.boundary_edges,
            c.nonmanifold_edges,
            c.misoriented_edges,
            c.nonmanifold_vertices,
            c.degenerate_triangles,
            c.volume
        ));
    }
    let bytes = std::fs::read(&candidate_3mf)
        .map_err(|e| format!("3MF_READ {}: {e}", candidate_3mf.display()))?;
    match inspect_3mf(&bytes, 1, 1e-9) {
        Ok(i) => {
            report.inspect_3mf_triangles = i.triangles.len();
            report.inspect_3mf_volume_mm3 = i.signed_volume_m3 * 1e9;
            if i.triangles.len() != c.triangles {
                closed = false;
                report.failures.push(format!(
                    "PART_3MF_MISMATCH: {} triangles in part.3mf, {} in part.stl",
                    i.triangles.len(),
                    c.triangles
                ));
            }
        }
        // Closed but in several shells: check (b) says what they are.
        Err(e) if e == "SURFACE_MULTIPLE_COMPONENTS" && shells.len() > 1 => {}
        Err(e) => {
            closed = false;
            report.failures.push(format!("PART_3MF_INSPECT: {e}"));
        }
    }
    report.checks.a_closed_manifold = closed;

    // (b)
    let volumes: Vec<f64> = shells.iter().map(TriMesh::signed_volume).collect();
    let main = volumes
        .iter()
        .enumerate()
        .fold((0, f64::NEG_INFINITY), |best, (i, v)| {
            if *v > best.1 { (i, *v) } else { best }
        })
        .0;
    let extra: Vec<usize> = (0..shells.len())
        .filter(|&i| i != main && volumes[i] > 0.0)
        .collect();
    report.enclosed_voids = volumes.iter().filter(|v| **v < 0.0).count();
    let unshifted: Vec<ExactBody> = g
        .preserve
        .iter()
        .chain(&g.obstacles)
        .map(|b| {
            let mut b = b.clone();
            b.mesh.translate([0.0, 0.0, report.z_shift_mm]);
            b
        })
        .collect();
    let (shifted_preserve, shifted_obstacles) = unshifted.split_at(g.preserve.len());
    for (i, shell) in shells.iter().enumerate() {
        if volumes[i] < 0.0 {
            let why = void_reason(shell, shifted_preserve, shifted_obstacles, g.chord_mm)
                .unwrap_or_else(|| "a cavity the part cannot hold".into());
            let (lo, hi) = shell.bbox().unwrap_or(([0.0; 3], [0.0; 3]));
            report.failures.push(format!(
                "SEALED_CAVITY: {:.3} mm3 in box {lo:?} to {hi:?}, from {why}; the output must be \
                 one surface, so open the cavity to the outside or remove what encloses it",
                -volumes[i]
            ));
        }
    }
    for &i in &extra {
        let carries = preserve_on_shell(&shells[i], &g.preserve, g.chord_mm, report.z_shift_mm);
        let share = 100.0 * volumes[i] / c.volume.max(f64::MIN_POSITIVE);
        report.failures.push(if carries.is_empty() {
            format!(
                "PART_NOT_ONE_COMPONENT: a separate body of {:.3} mm3 ({share:.2}% of the part)",
                volumes[i]
            )
        } else {
            format!(
                "PRESERVE_UNCONNECTED [{}]: a separate body of {:.3} mm3 ({share:.2}% of the \
                 part); the optimized material does not reach it",
                carries.join(", "),
                volumes[i]
            )
        });
    }
    report.checks.b_one_component = extra.is_empty() && report.enclosed_voids == 0;

    // (c)
    let h = input.grid.h_mm;
    let part_bvh = TriBvh::new(&back);
    let solids: Vec<TriBvh> = shifted_preserve
        .iter()
        .map(|b| TriBvh::new(&b.mesh))
        .collect();
    let blockers: Vec<TriBvh> = shifted_obstacles
        .iter()
        .map(|b| TriBvh::new(&b.mesh))
        .collect();
    let diagonal = (0..3)
        .map(|a| (c.bbox_max[a] - c.bbox_min[a]).powi(2))
        .sum::<f64>()
        .sqrt();
    let results: Vec<Result<(InterfaceResult, Vec<String>), String>> = g
        .interfaces
        .par_iter()
        .map(|i| {
            let (mut res, mut failures) =
                interface_result(i, &back, report.z_shift_mm, g.chord_mm, h)?;
            let mut shifted = i.clone();
            shifted.patch.mesh.translate([0.0, 0.0, report.z_shift_mm]);
            if let PatchGeometry::Cylinder { point, .. } = &mut shifted.patch.geometry {
                point[2] += report.z_shift_mm;
            }
            if let Some(bore) = Bore::of(&shifted) {
                res.bore_ends =
                    bore_ends(&bore, &part_bvh, diagonal, &solids, &blockers, g.chord_mm);
                for e in &res.bore_ends {
                    if let Some(s) = e.clear_mm
                        && s <= g.hole_access_mm
                    {
                        failures.push(format!(
                            "HOLE_BLOCKED [{}]: material crosses the bore {s:.3} mm past its end \
                             (direction {:+.0} along the axis); add an access obstacle",
                            res.region, e.direction
                        ));
                        res.passed = false;
                    }
                }
            }
            Ok((res, failures))
        })
        .collect();
    let mut interfaces_ok = true;
    for r in results {
        match r {
            Ok((res, f)) => {
                interfaces_ok &= res.passed;
                report.failures.extend(f);
                report.interfaces.push(res);
            }
            Err(e) => {
                interfaces_ok = false;
                report.failures.push(format!("INTERFACE_CHECK_FAILED: {e}"));
            }
        }
    }
    report.checks.c_interfaces = interfaces_ok;
    for r in &report.interfaces {
        for e in &r.bore_ends {
            if let Some(s) = e.clear_mm
                && !e.obstacle_at_exit
            {
                warnings.push(format!(
                    "HOLE_AXIS_CROSSES_PART [{}]: the bore is clear for {s:.2} mm past its end \
                     (direction {:+.0}), then material crosses it; a longer bolt or driver needs \
                     an access obstacle",
                    r.region, e.direction
                ));
            }
        }
    }
    report.covered_walls = covered_walls(&g.preserve, &back, report.z_shift_mm, g.chord_mm);
    for w in &report.covered_walls {
        warnings.push(format!(
            "PRESERVE_WALL_COVERED [{}]: {:.3} of {:.3} mm2 of a hole, slot or pocket wall in box \
             {:?} to {:?} stays exposed; material narrows or fills it. If it matters, list it in \
             interfaces and model its access as an obstacle",
            w.body, w.exposed_area_mm2, w.wall_area_mm2, w.bbox_min_mm, w.bbox_max_mm
        ));
    }

    // (d)
    let b = Boolmesh::default();
    let mut obstacles_ok = true;
    for o in &g.obstacles {
        let mut mesh = o.mesh.clone();
        mesh.translate([0.0, 0.0, report.z_shift_mm]);
        let area = c.area + check(&mesh).area;
        let limit = SPECK_MM3 + 1e-8 * area;
        let computed = boxes_share_volume(&back, &mesh);
        let overlap = if computed {
            overlap_volume(&b, &back, &mesh)
        } else {
            Ok(0.0)
        };
        let overlap = match overlap {
            Ok(v) => v,
            Err(e) => {
                obstacles_ok = false;
                report
                    .failures
                    .push(format!("OBSTACLE_CHECK_FAILED [{}]: {e}", o.name));
                f64::NAN
            }
        };
        let passed = overlap <= limit;
        if overlap > limit {
            obstacles_ok = false;
            report.failures.push(format!(
                "OBSTACLE_OVERLAP [{}]: {overlap:.6} mm3 > {limit:.6} mm3",
                o.name
            ));
        }
        report.obstacles.push(ObstacleResult {
            name: o.name.clone(),
            overlap_mm3: overlap,
            limit_mm3: limit,
            computed,
            passed,
        });
    }
    report.checks.d_obstacles = obstacles_ok;

    // (e)
    let extent = [0, 1, 2].map(|a| c.bbox_max[a] - c.bbox_min[a]);
    let fits = gendesign_meshops::fits_extent(c.bbox_min, c.bbox_max, input.usable_extent_mm);
    let p = input.printer;
    let m = p.margin_mm;
    let within_bed = c.bbox_min[0] >= m - 1e-6
        && c.bbox_min[1] >= m - 1e-6
        && c.bbox_max[0] <= p.bed_mm[0] - m + 1e-6
        && c.bbox_max[1] <= p.bed_mm[1] - m + 1e-6
        && c.bbox_max[2] <= p.height_mm - m + 1e-6;
    let on_bed = c.bbox_min[2].abs() < 1e-6;
    report.checks.e_build_volume = fits && within_bed && on_bed;
    if !report.checks.e_build_volume {
        report.failures.push(format!(
            "PART_OUTSIDE_BUILD_VOLUME: min {:?} max {:?} (fits {fits}, within bed {within_bed}, \
             on bed {on_bed})",
            c.bbox_min, c.bbox_max
        ));
    }
    report.part_volume_mm3 = c.volume;
    report.bed_contact_mm2 = bed_contact(&back);
    report.timing.checks_s = t.elapsed().as_secs_f64();

    if c.triangles > g.max_triangles {
        warnings.push(format!(
            "MAX_TRIANGLES_EXCEEDED: {} written, budget {}",
            c.triangles, g.max_triangles
        ));
    }

    let written = report.failures.is_empty();
    if written && !commit {
        report.files = vec![CANDIDATE_STL.into(), CANDIDATE_3MF.into()];
    } else if written {
        std::fs::rename(&candidate_stl, out.join("part.stl"))
            .map_err(|e| format!("STL_RENAME: {e}"))?;
        std::fs::rename(&candidate_3mf, out.join("part.3mf"))
            .map_err(|e| format!("3MF_RENAME: {e}"))?;
        report.files = vec!["part.stl".into(), "part.3mf".into()];
    } else {
        let _ = std::fs::remove_file(&candidate_stl);
        let _ = std::fs::remove_file(&candidate_3mf);
    }
    Ok(ExactOutcome {
        written,
        check: c,
        fits,
        within_bed,
        on_bed,
        extent_mm: extent,
        warnings,
        report,
    })
}

/// Downward-facing area within a micrometre of z = 0.
fn bed_contact(mesh: &TriMesh) -> f64 {
    (0..mesh.triangles.len())
        .filter(|&t| {
            let [a, b, c] = mesh.triangles[t].map(|v| mesh.positions[v as usize]);
            [a, b, c].iter().all(|p| p[2].abs() < 1e-3) && cross(sub(b, a), sub(c, a))[2] < 0.0
        })
        .map(|t| mesh.triangle_area(t))
        .sum()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    /// Two keep-outs 0.05 mm apart over a block leave a fin standing on the
    /// block; the cleanup removes it and leaves the block's top flat. 0.3 mm
    /// apart, the wall stays.
    #[test]
    fn sliver_between_keep_outs_is_removed() {
        use gendesign_meshops::primitives::box_mesh;
        let b = Boolmesh::default();
        for (gap, removed) in [(0.05, true), (0.3, false)] {
            let block = box_mesh([0.0; 3], [10.0, 10.0, 10.0]).unwrap();
            let a = box_mesh([-1.0, 2.0, 5.0], [5.0, 8.0, 11.0]).unwrap();
            let c = box_mesh([5.0 + gap, 2.0, 5.0], [11.0, 8.0, 11.0]).unwrap();
            let part = b.subtract(&b.subtract(&block, &a).unwrap(), &c).unwrap();
            let before = part.signed_volume();
            let (out, rep) = remove_cad_slivers(&b, part, &[&a, &c], &[], SLIVER_MM).unwrap();
            let lost = before - out.signed_volume();
            if removed {
                let fin = gap * 6.0 * 5.0;
                // The hull is grown 1e-3 mm, so a notch that deep goes too.
                assert!(
                    lost >= fin - 1e-9 && lost < fin + 1e-3,
                    "lost {lost} fin {fin} {rep:?}"
                );
                assert_eq!((rep.found, rep.removed, rep.rejected), (1, 1, 0));
                let shells = split_components(&out);
                let vols: Vec<f64> = shells.iter().map(TriMesh::signed_volume).collect();
                // Boolean specks (drop_fragments removes them) may remain.
                assert_eq!(
                    vols.iter().filter(|v| v.abs() >= SPECK_MM3).count(),
                    1,
                    "{vols:?}"
                );
                // Nothing is left above the block top inside the keep-out span.
                let main = shells
                    .iter()
                    .max_by(|x, y| x.signed_volume().total_cmp(&y.signed_volume()))
                    .unwrap();
                let top = main
                    .triangles
                    .iter()
                    .flatten()
                    .map(|&v| main.positions[v as usize])
                    // Boolean films narrower than 1e-3 mm may stay at the walls.
                    .filter(|p| p[1] > 2.001 && p[1] < 7.999)
                    .map(|p| p[2])
                    .fold(f64::NEG_INFINITY, f64::max);
                assert!(top <= 5.0 + 1e-4, "top {top} {rep:?}");
            } else {
                assert_eq!(lost, 0.0, "{rep:?}");
                assert_eq!(rep.thin_triangles, 0);
            }
        }
    }

    #[test]
    fn void_extension_reaches_the_set_depth_only() {
        let g = StructuredGrid {
            nx: 10,
            ny: 1,
            nz: 1,
            h_mm: 1.0,
            origin_mm: [0.0; 3],
        };
        let mut classes = vec![CellClass::Obstacle; 10];
        classes[0] = CellClass::Design;
        classes[1] = CellClass::Design;
        let mut f = vec![0.0; 10];
        f[0] = 0.2;
        f[1] = 0.8;
        // 1.5 mm at h = 1 is ceil(sqrt(3) 1.5) = 3 face-neighbour layers.
        let (v, c) = extend_into_void(&g, &classes, &f, 1.5);
        assert_eq!(&v[..5], &[0.2, 0.8, 0.8, 0.8, 0.8]);
        assert_eq!(v[5], 0.0);
        assert!(c[..5].iter().all(|x| *x == CellClass::Design));
        assert!(c[5..].iter().all(|x| *x == CellClass::Obstacle));

        // Diagonal: from one corner cell, 2 mm reaches (2, 2) (4 layers, 2.83 mm
        // between centres, inside the sqrt(3) bound) but not (3, 3) (6 layers).
        let g2 = StructuredGrid {
            nx: 4,
            ny: 4,
            nz: 1,
            h_mm: 1.0,
            origin_mm: [0.0; 3],
        };
        let mut classes = vec![CellClass::Obstacle; 16];
        classes[0] = CellClass::Design;
        let mut f = vec![0.0; 16];
        f[0] = 1.0;
        let (v, c) = extend_into_void(&g2, &classes, &f, 2.0);
        assert_eq!(v[2 + 2 * 4], 1.0);
        assert_eq!(c[2 + 2 * 4], CellClass::Design);
        assert_eq!(v[3 + 3 * 4], 0.0);
        assert_eq!(c[3 + 3 * 4], CellClass::Obstacle);

        // Preserve: the face layer takes its design neighbours, deeper stays.
        let mut classes = vec![CellClass::Preserve; 10];
        classes[0] = CellClass::Design;
        let mut f = vec![1.0; 10];
        f[0] = 0.1;
        let (v, c) = extend_into_void(&g, &classes, &f, 1.5);
        assert_eq!(&v[..3], &[0.1, 0.1, 1.0]);
        assert_eq!(c, classes);
    }

    #[test]
    fn field_smoothing_flattens_a_terraced_wall_and_keeps_preserve() {
        // A wall rising one voxel every five along x: z-surface at 2 + x / 5.
        let g = StructuredGrid {
            nx: 30,
            ny: 3,
            nz: 12,
            h_mm: 1.0,
            origin_mm: [0.0; 3],
        };
        let mut classes = vec![CellClass::Design; g.cells()];
        let mut f: Vec<f64> = (0..g.cells())
            .map(|e| {
                let [i, _, k] = g.cell_ijk(e);
                f64::from(u8::from((k as f64) < 2.0 + (i / 5) as f64))
            })
            .collect();
        classes[g.cell(0, 0, 11)] = CellClass::Preserve;
        f[g.cell(0, 0, 11)] = 1.0;
        assert_eq!(smooth_field(&g, &classes, &f, 0.0), f);
        let s = smooth_field(&g, &classes, &f, 1.5);
        assert_eq!(s[g.cell(0, 0, 11)], 1.0);
        // Crossing height per column, interior only: within 0.15 voxel of the
        // straight line, where the terraces are 0.5 voxel off it.
        for i in 8..22 {
            let col: Vec<f64> = (0..g.nz).map(|k| s[g.cell(i, 1, k)]).collect();
            let k = (0..g.nz - 1)
                .find(|&k| col[k] > 0.5 && col[k + 1] <= 0.5)
                .unwrap();
            let z = k as f64 + 0.5 + (col[k] - 0.5) / (col[k] - col[k + 1]);
            let line = 2.0 + (i as f64 + 0.5 - 2.5) / 5.0;
            assert!((z - line).abs() < 0.15, "column {i}: {z} vs {line}");
        }
    }

    use super::*;
    use gendesign_meshops::primitives::box_mesh;

    #[test]
    fn exposed_area_ignores_how_the_output_is_triangulated() {
        let source = box_mesh([0.0; 3], [2.0, 2.0, 1.0]).unwrap();
        // The output's top face continues past the source's and covers its corner.
        let output = box_mesh([-1.0, -1.0, 0.0], [1.0, 3.0, 1.0]).unwrap();
        let top: Vec<u32> = (0..source.triangles.len() as u32)
            .filter(|&t| {
                source.triangles[t as usize]
                    .iter()
                    .all(|&v| source.positions[v as usize][2] == 1.0)
            })
            .collect();
        let patch = gendesign_meshops::surface::submesh(&source, &top);
        let (area, pieces) = exposed_surface(&patch, &output, 1e-6);
        assert!((area - 2.0).abs() < 1e-12, "{area}");
        let again: f64 = (0..pieces.triangles.len())
            .map(|t| pieces.triangle_area(t))
            .sum();
        assert!((again - 2.0).abs() < 1e-12, "{again}");
        // Facing the other way, or a chord away: not exposed.
        let mut flipped = output.clone();
        flipped.flip();
        assert_eq!(exposed_surface(&patch, &flipped, 1e-6).0, 0.0);
        let mut higher = output.clone();
        higher.translate([0.0, 0.0, 0.01]);
        assert_eq!(exposed_surface(&patch, &higher, 1e-3).0, 0.0);
    }
}
