//! Printability report (Stage 3 M3; SPEC.md "Printability"). A screen of the
//! part as written, for the Ender-3 S1 and the solid-print recipe: build
//! volume, bed contact, overhangs steeper than 45 degrees, flat downward faces
//! above the bed, horizontal holes over 8 mm, walls thinner than 1.2 mm (on the
//! re-voxelized part of the strength analysis), mass and a crude print time.
use crate::boundary::{BoundaryGeometry, BoundaryModel};
use crate::grid::StructuredGrid;
use crate::problem::Transform;
use crate::selector::PatchGeometry;
use crate::spec::Printer;
use gendesign_meshops::TriMesh;
use rayon::prelude::*;
use serde::Serialize;

/// Overhang limit, degrees from vertical.
pub const OVERHANG_LIMIT_DEG: f64 = 45.0;
/// A downward face within this many degrees of horizontal counts as flat.
pub const FLAT_DOWN_DEG: f64 = 5.0;
/// Warn when the bed contact is under this.
pub const MIN_BED_CONTACT_MM2: f64 = 150.0;
/// Horizontal holes above this diameter need bridging or a teardrop.
pub const MAX_HORIZONTAL_HOLE_MM: f64 = 8.0;
/// A cylinder axis within this angle of the bed plane counts as horizontal.
pub const HORIZONTAL_AXIS_DEG: f64 = 30.0;
/// Thin-wall screen limit.
pub const MIN_WALL_MM: f64 = 1.2;
/// Crude print-rate range, mm^3/s (solid PLA, 0.4 mm nozzle).
pub const PRINT_RATE_MM3_S: [f64; 2] = [8.0, 10.0];
/// Regions listed individually (largest first); the rest are only counted.
pub const MAX_LISTED: usize = 10;

pub struct PrintabilityInput<'a> {
    /// The part as written: printer frame, on the bed, welded.
    pub mesh: &'a TriMesh,
    /// What the file is ("part.stl", "part.candidate.stl (not written)", a path).
    pub part: String,
    /// Printer frame of the optimizer = written - (0, 0, z_shift).
    pub z_shift_mm: f64,
    pub transform: &'a Transform,
    pub printer: &'a Printer,
    pub usable_extent_mm: [f64; 3],
    pub density_kg_m3: f64,
    /// The resolved study material used for mass and strength.
    pub material_label: &'a str,
    /// Selectors, for the hole check (printer frame before the z shift).
    pub boundary: &'a BoundaryModel,
    /// Re-voxelized part (the strength analysis grid and its solid mask,
    /// printer frame before the z shift), for the wall-thickness screen.
    pub solid: Option<(&'a StructuredGrid, &'a [u8])>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Place {
    pub part_mm: [f64; 3],
    /// Printer frame as written (on the bed).
    pub printer_mm: [f64; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct OverhangPatch {
    pub area_mm2: f64,
    /// Of which within 5 degrees of horizontal.
    pub flat_area_mm2: f64,
    pub triangles: usize,
    /// Area-weighted centroid.
    pub centroid: Place,
    /// Printer frame as written.
    pub box_min_mm: [f64; 3],
    pub box_max_mm: [f64; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct Overhangs {
    pub limit_deg_from_vertical: f64,
    /// Downward area steeper than the limit, bed contact excluded.
    pub area_mm2: f64,
    /// Downward faces within 5 degrees of horizontal above the bed (a subset).
    pub flat_down_area_mm2: f64,
    /// Vertex-connected patches; the largest `MAX_LISTED` are listed.
    pub patch_count: usize,
    pub patches: Vec<OverhangPatch>,
}

#[derive(Clone, Debug, Serialize)]
pub struct HoleCheck {
    pub region: String,
    /// "hole" (facets face the axis) or "boss".
    pub kind: &'static str,
    pub diameter_mm: f64,
    /// Axis angle above the bed plane, degrees (0 = horizontal).
    pub axis_elevation_deg: f64,
    pub horizontal: bool,
    /// A horizontal hole over 8 mm: bridging or a teardrop needed.
    pub needs_bridging: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ThinRegion {
    pub cells: usize,
    pub volume_mm3: f64,
    pub centroid: Place,
    pub box_min_mm: [f64; 3],
    pub box_max_mm: [f64; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct ThinWalls {
    pub limit_mm: f64,
    /// Voxel size of the screen (the strength analysis grid).
    pub voxel_mm: f64,
    pub solid_cells: usize,
    pub thin_cells: usize,
    pub volume_mm3: f64,
    pub fraction_of_solid: f64,
    /// 26-connected regions; the largest `MAX_LISTED` are listed.
    pub region_count: usize,
    pub regions: Vec<ThinRegion>,
    pub method: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct Recipe {
    pub material: String,
    pub nozzle_mm: f64,
    pub layer_mm: f64,
    pub walls: usize,
    pub infill_percent: f64,
    pub supports: String,
    pub bed_adhesion: String,
    pub slicing: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct PrintabilityReport {
    pub part: String,
    pub printer: String,
    pub bbox_min_mm: [f64; 3],
    pub bbox_max_mm: [f64; 3],
    pub extent_mm: [f64; 3],
    pub usable_extent_mm: [f64; 3],
    pub fits_build_volume: bool,
    pub within_bed_margins: bool,
    pub on_bed: bool,
    pub bed_contact_mm2: f64,
    pub overhangs: Overhangs,
    /// Every cylinder selector in the spec, with its print direction.
    pub holes: Vec<HoleCheck>,
    /// `None` when there was no re-voxelized part (the strength analysis did
    /// not run).
    pub thin_walls: Option<ThinWalls>,
    pub volume_cm3: f64,
    /// At 100% infill.
    pub mass_g: f64,
    /// volume / 10 and volume / 8 mm^3/s, hours. Crude; slice to know.
    pub print_time_h: [f64; 2],
    pub recipe: Recipe,
    pub warnings: Vec<String>,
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
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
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

impl PrintabilityInput<'_> {
    /// A point as written on the bed, in both frames.
    fn place(&self, written: [f64; 3]) -> Place {
        let p = [written[0], written[1], written[2] - self.z_shift_mm];
        Place {
            part_mm: self.transform.point_to_part(p),
            printer_mm: written,
        }
    }
}

/// Overhangs and bed contact of the written mesh.
fn overhangs(input: &PrintabilityInput<'_>) -> (Overhangs, f64) {
    let m = input.mesh;
    let nt = m.triangles.len();
    let limit = OVERHANG_LIMIT_DEG.to_radians().sin();
    let flat = FLAT_DOWN_DEG.to_radians().cos();
    let mut bed = 0.0;
    // (area, unit n_z) of each overhang triangle; None otherwise.
    let mut over: Vec<Option<(f64, bool)>> = vec![None; nt];
    for (t, tri) in m.triangles.iter().enumerate() {
        let [a, b, c] = tri.map(|v| m.positions[v as usize]);
        let n = cross(sub(b, a), sub(c, a));
        let len = dot(n, n).sqrt();
        if len <= 0.0 {
            continue;
        }
        let nz = n[2] / len;
        let area = 0.5 * len;
        if nz >= 0.0 {
            continue;
        }
        if [a, b, c].iter().all(|p| p[2].abs() < 1e-3) {
            bed += area;
            continue;
        }
        if -nz > limit {
            over[t] = Some((area, -nz > flat));
        }
    }
    // Vertex-connected patches.
    let mut parent: Vec<usize> = (0..nt).collect();
    let mut first: Vec<usize> = vec![usize::MAX; m.positions.len()];
    for (t, tri) in m.triangles.iter().enumerate() {
        if over[t].is_none() {
            continue;
        }
        for &v in tri {
            let f = &mut first[v as usize];
            if *f == usize::MAX {
                *f = t;
            } else {
                union(&mut parent, *f, t);
            }
        }
    }
    struct Acc {
        area: f64,
        flat: f64,
        n: usize,
        c: [f64; 3],
        lo: [f64; 3],
        hi: [f64; 3],
    }
    let mut groups: std::collections::BTreeMap<usize, Acc> = std::collections::BTreeMap::new();
    let (mut total, mut total_flat) = (0.0, 0.0);
    for (t, o) in over.iter().enumerate() {
        let Some((area, is_flat)) = *o else {
            continue;
        };
        total += area;
        if is_flat {
            total_flat += area;
        }
        let r = find(&mut parent, t);
        let pts = m.triangles[t].map(|v| m.positions[v as usize]);
        let g = groups.entry(r).or_insert(Acc {
            area: 0.0,
            flat: 0.0,
            n: 0,
            c: [0.0; 3],
            lo: [f64::INFINITY; 3],
            hi: [f64::NEG_INFINITY; 3],
        });
        g.area += area;
        if is_flat {
            g.flat += area;
        }
        g.n += 1;
        for a in 0..3 {
            g.c[a] += area * (pts[0][a] + pts[1][a] + pts[2][a]) / 3.0;
            for p in &pts {
                g.lo[a] = g.lo[a].min(p[a]);
                g.hi[a] = g.hi[a].max(p[a]);
            }
        }
    }
    let mut list: Vec<OverhangPatch> = groups
        .values()
        .map(|g| OverhangPatch {
            area_mm2: g.area,
            flat_area_mm2: g.flat,
            triangles: g.n,
            centroid: input.place(g.c.map(|v| v / g.area)),
            box_min_mm: g.lo,
            box_max_mm: g.hi,
        })
        .collect();
    let count = list.len();
    // Stable: equal areas keep the lowest-root order.
    list.sort_by(|a, b| b.area_mm2.total_cmp(&a.area_mm2));
    list.truncate(MAX_LISTED);
    (
        Overhangs {
            limit_deg_from_vertical: OVERHANG_LIMIT_DEG,
            area_mm2: total,
            flat_down_area_mm2: total_flat,
            patch_count: count,
            patches: list,
        },
        bed,
    )
}

/// Every cylinder selector: hole or boss, and whether it prints horizontal.
fn holes(boundary: &BoundaryModel) -> Vec<HoleCheck> {
    let BoundaryGeometry::Patches(patches) = &boundary.geometry else {
        return Vec::new();
    };
    let sin_h = HORIZONTAL_AXIS_DEG.to_radians().sin();
    patches
        .iter()
        .filter_map(|(name, p)| {
            let PatchGeometry::Cylinder {
                point,
                axis,
                radius_mm,
            } = p.geometry
            else {
                return None;
            };
            let l = dot(axis, axis).sqrt();
            if l <= 0.0 {
                return None;
            }
            let ax = axis.map(|v| v / l);
            let mut facing = 0.0;
            for t in &p.mesh.triangles {
                let [a, b, c] = t.map(|v| p.mesh.positions[v as usize]);
                let n = cross(sub(b, a), sub(c, a));
                let centroid = [0, 1, 2].map(|x| (a[x] + b[x] + c[x]) / 3.0);
                let along = dot(sub(centroid, point), ax);
                let radial = [0, 1, 2].map(|x| centroid[x] - point[x] - along * ax[x]);
                facing += dot(n, radial);
            }
            let kind = if facing < 0.0 { "hole" } else { "boss" };
            let horizontal = ax[2].abs() < sin_h;
            let d = 2.0 * radius_mm;
            Some(HoleCheck {
                region: name.clone(),
                kind,
                diameter_mm: d,
                axis_elevation_deg: ax[2].abs().min(1.0).asin().to_degrees(),
                horizontal,
                needs_bridging: kind == "hole" && horizontal && d > MAX_HORIZONTAL_HOLE_MM,
            })
        })
        .collect()
}

const INF: f64 = 1e30;

/// Exact 1D squared distance transform (Felzenszwalb and Huttenlocher) of
/// `f` in place, unit spacing.
fn dt1(f: &mut [f64], v: &mut Vec<usize>, z: &mut Vec<f64>, out: &mut Vec<f64>) {
    let n = f.len();
    if n == 0 {
        return;
    }
    v.clear();
    z.clear();
    out.clear();
    out.resize(n, INF);
    // Only finite parabolas take part (all-INF lines stay INF).
    for q in 0..n {
        if f[q] >= INF {
            continue;
        }
        loop {
            let Some(&p) = v.last() else {
                v.push(q);
                z.push(f64::NEG_INFINITY);
                break;
            };
            let s = ((f[q] + (q * q) as f64) - (f[p] + (p * p) as f64)) / (2.0 * (q - p) as f64);
            if s <= *z.last().unwrap_or(&f64::NEG_INFINITY) {
                v.pop();
                z.pop();
                continue;
            }
            v.push(q);
            z.push(s);
            break;
        }
    }
    if v.is_empty() {
        return;
    }
    let mut k = 0;
    for (q, o) in out.iter_mut().enumerate() {
        while k + 1 < v.len() && z[k + 1] < q as f64 {
            k += 1;
        }
        let p = v[k];
        let d = q as f64 - p as f64;
        *o = d * d + f[p];
    }
    f.copy_from_slice(out);
}

/// Squared Euclidean distance (in cells) from every cell centre to the
/// nearest `feature` cell centre; INF when there is none. Separable, each pass
/// parallel over independent lines, so the result does not depend on threads.
pub fn squared_edt(grid: &StructuredGrid, feature: &[bool]) -> Vec<f64> {
    let (nx, ny, nz) = (grid.nx, grid.ny, grid.nz);
    let mut d: Vec<f64> = feature.iter().map(|&f| if f { 0.0 } else { INF }).collect();
    // X lines are contiguous.
    d.par_chunks_mut(nx).for_each(|line| {
        let (mut v, mut z, mut o) = (Vec::new(), Vec::new(), Vec::new());
        dt1(line, &mut v, &mut z, &mut o);
    });
    // Y lines: per z slab.
    d.par_chunks_mut(nx * ny).for_each(|slab| {
        let (mut v, mut z, mut o) = (Vec::new(), Vec::new(), Vec::new());
        let mut line = vec![0.0; ny];
        for i in 0..nx {
            for j in 0..ny {
                line[j] = slab[i + nx * j];
            }
            dt1(&mut line, &mut v, &mut z, &mut o);
            for j in 0..ny {
                slab[i + nx * j] = line[j];
            }
        }
    });
    // Z lines: gather per (i, j) column, in parallel, then scatter.
    let cols: Vec<Vec<f64>> = (0..nx * ny)
        .into_par_iter()
        .map(|c| {
            let (mut v, mut z, mut o) = (Vec::new(), Vec::new(), Vec::new());
            let mut line: Vec<f64> = (0..nz).map(|k| d[c + nx * ny * k]).collect();
            dt1(&mut line, &mut v, &mut z, &mut o);
            line
        })
        .collect();
    for (c, line) in cols.iter().enumerate() {
        for (k, v) in line.iter().enumerate() {
            d[c + nx * ny * k] = *v;
        }
    }
    d
}

/// Solid cells in walls thinner than `limit_mm`: an opening by a ball. Core
/// cells lie at least `rc = limit/2 + h/2` (centre to centre) from every void
/// cell, so a ball of radius `limit/2` round them stays in the part; a wall
/// thinner than `limit` has no core at all. A solid cell within `sqrt(3) rc` of
/// a core cell is covered: that reaches the corner of a thick block, which a
/// true opening would shave off. The rest is thin. The grid boundary counts as
/// void.
pub fn thin_cells(grid: &StructuredGrid, solid: &[bool], limit_mm: f64) -> Vec<bool> {
    let h = grid.h_mm;
    let (nx, ny, nz) = (grid.nx, grid.ny, grid.nz);
    // Treat the grid boundary as void: a solid cell on the outer layer is
    // at most h/2 from outside.
    let mut void: Vec<bool> = solid.iter().map(|s| !s).collect();
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                if i == 0 || j == 0 || k == 0 || i + 1 == nx || j + 1 == ny || k + 1 == nz {
                    let e = i + nx * (j + ny * k);
                    void[e] = true;
                }
            }
        }
    }
    let to_void = squared_edt(grid, &void);
    let r_core = (0.5 * limit_mm + 0.5 * h) / h;
    let core: Vec<bool> = (0..solid.len())
        .map(|e| solid[e] && to_void[e] >= r_core * r_core - 1e-9)
        .collect();
    let to_core = squared_edt(grid, &core);
    let r_cover = 3f64.sqrt() * r_core;
    (0..solid.len())
        .map(|e| solid[e] && to_core[e] > r_cover * r_cover + 1e-9)
        .collect()
}

fn thin_walls(input: &PrintabilityInput<'_>) -> Option<ThinWalls> {
    let (grid, solid_u8) = input.solid?;
    let solid: Vec<bool> = solid_u8.iter().map(|s| *s != 0).collect();
    let thin = thin_cells(grid, &solid, MIN_WALL_MM);
    let (nx, ny, nz) = (grid.nx, grid.ny, grid.nz);
    let h = grid.h_mm;
    let n = solid.len();
    // 26-connected regions by union-find in index order.
    let mut parent: Vec<usize> = (0..n).collect();
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let e = i + nx * (j + ny * k);
                if !thin[e] {
                    continue;
                }
                for dk in -1i64..=0 {
                    for dj in -1i64..=1 {
                        for di in -1i64..=1 {
                            if (dk, dj, di) >= (0, 0, 0) {
                                continue;
                            }
                            let (a, b, c) = (i as i64 + di, j as i64 + dj, k as i64 + dk);
                            if a < 0 || b < 0 || c < 0 || a >= nx as i64 || b >= ny as i64 {
                                continue;
                            }
                            let f = a as usize + nx * (b as usize + ny * c as usize);
                            if thin[f] {
                                union(&mut parent, e, f);
                            }
                        }
                    }
                }
            }
        }
    }
    struct Acc {
        n: usize,
        c: [f64; 3],
        lo: [f64; 3],
        hi: [f64; 3],
    }
    let mut groups: std::collections::BTreeMap<usize, Acc> = std::collections::BTreeMap::new();
    let mut count = 0;
    for (e, &is_thin) in thin.iter().enumerate() {
        if !is_thin {
            continue;
        }
        count += 1;
        let r = find(&mut parent, e);
        let (i, j, k) = (e % nx, (e / nx) % ny, e / (nx * ny));
        let c = [
            grid.origin_mm[0] + (i as f64 + 0.5) * h,
            grid.origin_mm[1] + (j as f64 + 0.5) * h,
            grid.origin_mm[2] + (k as f64 + 0.5) * h + input.z_shift_mm,
        ];
        let g = groups.entry(r).or_insert(Acc {
            n: 0,
            c: [0.0; 3],
            lo: [f64::INFINITY; 3],
            hi: [f64::NEG_INFINITY; 3],
        });
        g.n += 1;
        for (a, &ca) in c.iter().enumerate() {
            g.c[a] += ca;
            g.lo[a] = g.lo[a].min(ca - 0.5 * h);
            g.hi[a] = g.hi[a].max(ca + 0.5 * h);
        }
    }
    let v = h * h * h;
    let mut regions: Vec<ThinRegion> = groups
        .values()
        .map(|g| ThinRegion {
            cells: g.n,
            volume_mm3: g.n as f64 * v,
            centroid: input.place(g.c.map(|x| x / g.n as f64)),
            box_min_mm: g.lo,
            box_max_mm: g.hi,
        })
        .collect();
    let region_count = regions.len();
    regions.sort_by_key(|r| std::cmp::Reverse(r.cells));
    regions.truncate(MAX_LISTED);
    let solid_cells = solid.iter().filter(|s| **s).count();
    Some(ThinWalls {
        limit_mm: MIN_WALL_MM,
        voxel_mm: h,
        solid_cells,
        thin_cells: count,
        volume_mm3: count as f64 * v,
        fraction_of_solid: count as f64 / solid_cells.max(1) as f64,
        region_count,
        regions,
        method: "re-voxelized part: solid cells not within sqrt(3) rc of a core cell, a core \
                 cell being at least rc = limit/2 + h/2 from void (centre distances, exact EDT); a \
                 voxel-resolution screen: thin edges and tips of tapered members show too",
    })
}

/// The printability report of a written part.
pub fn report(input: &PrintabilityInput<'_>) -> PrintabilityReport {
    let m = input.mesh;
    let (lo, hi) = m.bbox().unwrap_or(([0.0; 3], [0.0; 3]));
    let extent = [0, 1, 2].map(|a| hi[a] - lo[a]);
    let fits = gendesign_meshops::fits_extent(lo, hi, input.usable_extent_mm);
    let p = input.printer;
    let mg = p.margin_mm;
    let within = lo[0] >= mg - 1e-6
        && lo[1] >= mg - 1e-6
        && hi[0] <= p.bed_mm[0] - mg + 1e-6
        && hi[1] <= p.bed_mm[1] - mg + 1e-6
        && hi[2] <= p.height_mm - mg + 1e-6;
    let on_bed = lo[2].abs() < 1e-6;
    let (over, bed) = overhangs(input);
    let holes = holes(input.boundary);
    let thin = thin_walls(input);
    let volume_mm3 = m.signed_volume();
    let mut warnings = Vec::new();
    if !fits || !within {
        warnings.push(format!(
            "PRINT_OUTSIDE_BUILD_VOLUME: extent {:.1} x {:.1} x {:.1} mm, usable {:.0} x {:.0} x \
             {:.0} mm",
            extent[0],
            extent[1],
            extent[2],
            input.usable_extent_mm[0],
            input.usable_extent_mm[1],
            input.usable_extent_mm[2]
        ));
    }
    if !on_bed {
        warnings.push(format!(
            "PRINT_NOT_ON_BED: lowest point at z = {:.3} mm",
            lo[2]
        ));
    }
    if bed < MIN_BED_CONTACT_MM2 {
        warnings.push(format!(
            "PRINT_SMALL_BED_CONTACT: {bed:.0} mm2 < {MIN_BED_CONTACT_MM2} mm2; use a brim"
        ));
    }
    if over.area_mm2 > 0.0 {
        let worst = over.patches.first();
        warnings.push(format!(
            "PRINT_OVERHANGS: {:.0} mm2 steeper than {OVERHANG_LIMIT_DEG} deg from vertical \
             ({:.0} mm2 flat downward above the bed) in {} patches{}",
            over.area_mm2,
            over.flat_down_area_mm2,
            over.patch_count,
            worst
                .map(|w| format!(
                    "; largest {:.0} mm2 at part ({:.1}, {:.1}, {:.1}) mm, z {:.1}-{:.1} mm on \
                     the bed",
                    w.area_mm2,
                    w.centroid.part_mm[0],
                    w.centroid.part_mm[1],
                    w.centroid.part_mm[2],
                    w.box_min_mm[2],
                    w.box_max_mm[2]
                ))
                .unwrap_or_default()
        ));
    }
    for hc in holes.iter().filter(|h| h.needs_bridging) {
        warnings.push(format!(
            "PRINT_HORIZONTAL_HOLE [{}]: diameter {:.1} mm > {MAX_HORIZONTAL_HOLE_MM} mm with a \
             horizontal axis; it needs bridging or a teardrop",
            hc.region, hc.diameter_mm
        ));
    }
    if let Some(t) = &thin
        && t.thin_cells > 0
    {
        let worst = t.regions.first();
        warnings.push(format!(
            "PRINT_THIN_WALLS: {:.1} mm3 ({:.2}% of the part) in {} regions thinner than {} mm \
             (screen at {} mm voxels){}",
            t.volume_mm3,
            100.0 * t.fraction_of_solid,
            t.region_count,
            t.limit_mm,
            t.voxel_mm,
            worst
                .map(|w| format!(
                    "; largest {:.1} mm3 at part ({:.1}, {:.1}, {:.1}) mm",
                    w.volume_mm3,
                    w.centroid.part_mm[0],
                    w.centroid.part_mm[1],
                    w.centroid.part_mm[2]
                ))
                .unwrap_or_default()
        ));
    }
    let supports = if over.area_mm2 <= 0.0 {
        "none needed by the 45 degree rule".to_string()
    } else {
        format!(
            "needed under {:.0} mm2 of overhang in {} patches (largest listed under \
             printability.overhangs, part and bed coordinates); supports touching the build plate \
             only where they reach it; do not let supports fill the bolt holes",
            over.area_mm2, over.patch_count
        )
    };
    let bed_adhesion = if bed < MIN_BED_CONTACT_MM2 {
        format!("brim (bed contact only {bed:.0} mm2)")
    } else {
        format!("none needed ({bed:.0} mm2 bed contact); clean, levelled bed")
    };
    PrintabilityReport {
        part: input.part.clone(),
        printer: p.name.clone(),
        bbox_min_mm: lo,
        bbox_max_mm: hi,
        extent_mm: extent,
        usable_extent_mm: input.usable_extent_mm,
        fits_build_volume: fits,
        within_bed_margins: within,
        on_bed,
        bed_contact_mm2: bed,
        overhangs: over,
        holes,
        thin_walls: thin,
        volume_cm3: volume_mm3 / 1000.0,
        mass_g: volume_mm3 * input.density_kg_m3 * 1e-6,
        print_time_h: [
            volume_mm3 / PRINT_RATE_MM3_S[1] / 3600.0,
            volume_mm3 / PRINT_RATE_MM3_S[0] / 3600.0,
        ],
        recipe: Recipe {
            material: input.material_label.to_owned(),
            nozzle_mm: p.nozzle_mm,
            layer_mm: 0.2,
            walls: 4,
            infill_percent: 100.0,
            supports,
            bed_adhesion,
            slicing: "manual; print in the orientation of the file (it is already on the bed)",
        },
        warnings,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn edt_matches_brute_force() {
        let g = StructuredGrid {
            nx: 7,
            ny: 5,
            nz: 4,
            h_mm: 1.0,
            origin_mm: [0.0; 3],
        };
        let n = g.nx * g.ny * g.nz;
        let feature: Vec<bool> = (0..n).map(|e| (e * 7919) % 13 == 0).collect();
        let d = squared_edt(&g, &feature);
        for (e, de) in d.iter().enumerate() {
            let (i, j, k) = (e % 7, (e / 7) % 5, e / 35);
            let mut best = INF;
            for f in (0..n).filter(|&f| feature[f]) {
                let (a, b, c) = (f % 7, (f / 7) % 5, f / 35);
                let dd = (i as f64 - a as f64).powi(2)
                    + (j as f64 - b as f64).powi(2)
                    + (k as f64 - c as f64).powi(2);
                best = best.min(dd);
            }
            assert_eq!(*de, best, "cell {e}");
        }
    }

    #[test]
    fn thin_screen_flags_plates_under_the_limit_only() {
        // h = 0.25 mm: a 1.0 mm plate (4 cells) is thin, a 2.0 mm plate (8
        // cells) and a 4 mm block are not, corners included; at h = 0.5 a
        // 1.0 mm plate (2 cells) is thin and a 1.5 mm one (3 cells) is not.
        let g = StructuredGrid {
            nx: 40,
            ny: 24,
            nz: 24,
            h_mm: 0.25,
            origin_mm: [0.0; 3],
        };
        let mut solid = vec![false; g.cells()];
        let idx = |i: usize, j: usize, k: usize| i + g.nx * (j + g.ny * k);
        for k in 2..22 {
            for j in 2..22 {
                for i in 2..6 {
                    solid[idx(i, j, k)] = true; // 1.0 mm plate
                }
                for i in 10..18 {
                    solid[idx(i, j, k)] = true; // 2.0 mm plate
                }
                for i in 22..38 {
                    solid[idx(i, j, k)] = true; // 4 mm block
                }
            }
        }
        let thin = thin_cells(&g, &solid, 1.2);
        let count = |lo: usize, hi: usize| {
            (0..g.cells())
                .filter(|&e| thin[e] && (lo..hi).contains(&(e % g.nx)))
                .count()
        };
        assert_eq!(count(2, 6), 4 * 20 * 20);
        assert_eq!(count(10, 18), 0);
        assert_eq!(count(22, 38), 0);
        let g = StructuredGrid {
            nx: 12,
            ny: 12,
            nz: 12,
            h_mm: 0.5,
            origin_mm: [0.0; 3],
        };
        let mut solid = vec![false; g.cells()];
        let idx = |i: usize, j: usize, k: usize| i + g.nx * (j + g.ny * k);
        for k in 1..11 {
            for j in 1..11 {
                for i in [2, 3, 6, 7, 8] {
                    solid[idx(i, j, k)] = true;
                }
            }
        }
        let thin = thin_cells(&g, &solid, 1.2);
        let count = |lo: usize, hi: usize| {
            (0..g.cells())
                .filter(|&e| thin[e] && (lo..hi).contains(&(e % g.nx)))
                .count()
        };
        assert_eq!(count(2, 4), 2 * 10 * 10);
        assert_eq!(count(6, 9), 0);
    }
}
