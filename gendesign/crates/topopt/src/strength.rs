//! Strength reanalysis of the written part (Stage 3 M3; SPEC.md "Strength
//! check").
//!
//! The part mesh (printer frame, before the bed z shift; the caller reads it
//! back from the written STL) is re-voxelized on a grid on the optimizer's
//! lattice (h, or h/2 when that stays at or under [`MAX_REFINED_CELLS`]),
//! cell centre inside = solid, binary. Void cells stay in the grid at
//! [`VOID_SCALE`] (not the optimizer's Emin: at 1e-6 the void skin acts as an
//! elastic foundation that carries most of the load of a slender part) and
//! their isolated nodes are pinned. Every support set (the case supports, then
//! each variant) gets its own solver setup; every case is solved at its true
//! load to [`RTOL`]. Centroid stress `C B u` is averaged over solid cells
//! within a sphere whose radius follows the local wall thickness, cells near
//! load and support patches form the contact zone (reported, not governing),
//! and the in-plane, interlayer and bolt-bearing criteria give the achieved
//! safety factor. A result whose load does not reach the supports (a piece not
//! connected to them, load leaking into the pinned void, an unconverged solve)
//! never passes.
use crate::bc::sym3_eigen;
use crate::boundary::{BoundaryGeometry, BoundaryModel};
use crate::classify::Aabb;
use crate::classify_mesh::{Lattice, inside_mask};
use crate::grid::{CellClass, StructuredGrid};
use crate::ke::{self, Ke0};
use crate::material::MaterialPreset;
use crate::par;
use crate::reactions::{self, ReactionReport};
use crate::solver::{SolverBackend, SolverKind};
use crate::spec::Region;
use gendesign_meshops::TriMesh;
use gendesign_meshops::spatial::TriBvh;
use rayon::prelude::*;
use serde::Serialize;
use std::time::Instant;

/// The analysis grid uses h/2 only up to this many cells.
pub const MAX_REFINED_CELLS: usize = 1_500_000;
/// Relative residual of the reanalysis solves.
pub const RTOL: f64 = 1e-8;
/// `REANALYSIS_COMPLIANCE_MISMATCH` above this relative difference.
pub const COMPLIANCE_MISMATCH: f64 = 0.30;
/// Contact zone radius in voxels of the optimizer grid.
pub const CONTACT_VOXELS: f64 = 2.0;
/// Stiffness scale of void cells in the reanalysis. Every node of a solid
/// cell is free, so the solid alone keeps K SPD on a supported part; the void
/// only grounds mechanisms, which the leak share then exposes.
pub const VOID_SCALE: f64 = 1e-12;
/// The averaging radius is at most the local wall thickness over this.
pub const WALL_TO_RADIUS: f64 = 8.0;
/// Share of the load carried by pinned void nodes that blocks a pass.
pub const LEAK_FAIL: f64 = 0.05;
/// ... and that is warned about.
pub const LEAK_WARN: f64 = 0.01;
/// An unconverged solve blocks a pass above this relative residual (below
/// it, between [`RTOL`] and this, the stresses are accurate and it warns).
pub const RESIDUAL_BLOCK: f64 = 1e-6;

/// What the screen does not model (always reported).
pub const NOT_MODELLED: &[&str] = &[
    "SERVICE_TEMPERATURE: temperature dependence and thermal softening are not modelled; \
     the numbers assume room temperature",
    "CREEP: long-term or permanent loads make printed polymers creep; the check is for short-term loads",
    "BOLT_PRELOAD: bolt preload can crush printed material under the head; use washers and do not overtighten",
    "BUCKLING: slender members in compression can buckle below the stress limit; not checked",
    "LAYER_ADHESION: interlayer strength varies a lot with print temperature, cooling and moisture",
];
pub const NOT_MODELLED_LIFT_OFF: &str = "CLAMP_LIFT_OFF: a bolt-clamp support variant is linear: \
the clamped underside holds in tension too, so lift-off at the clamp is not modelled";

pub struct StrengthInput<'a> {
    pub boundary: &'a BoundaryModel,
    /// The optimizer grid (the analysis grid lies on its lattice).
    pub base_grid: &'a StructuredGrid,
    pub filter_radius_mm: f64,
    pub material: &'a MaterialPreset,
    pub target_sf: f64,
    /// Closed part mesh, printer frame, before the bed z shift.
    pub part: &'a TriMesh,
    pub solver: SolverKind,
    pub max_pcg_iterations: usize,
    /// Optimizer final compliance per case (case supports), for the sanity flag.
    pub optimizer_compliance_j: Option<&'a [f64]>,
    /// Added to printer z to give positions as written on the bed.
    pub z_shift_mm: f64,
    /// Force the refinement (1 = h, 2 = h/2); `None` picks h/2 when it fits.
    pub refinement: Option<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Allowables {
    pub s_xy_pa: f64,
    pub s_z_pa: f64,
    pub s_zshear_pa: f64,
    pub target_sf: f64,
    /// S / SF.
    pub in_plane_allowable_pa: f64,
    pub interlayer_allowable_pa: f64,
    pub interlayer_shear_allowable_pa: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct AnalysisGrid {
    pub grid: StructuredGrid,
    /// Optimizer h / analysis h (1 or 2).
    pub refinement: usize,
    pub cells: usize,
    pub solid_cells: usize,
    pub solid_volume_mm3: f64,
    /// Volume of the part mesh, for comparison.
    pub mesh_volume_mm3: f64,
    pub inactive_nodes: usize,
    /// The largest averaging radius, max(r_filter, 2 h_opt).
    pub averaging_radius_mm: f64,
    /// Cell counts per averaging radius actually used (local wall thickness /
    /// [`WALL_TO_RADIUS`], capped at `averaging_radius_mm`; 0 = the cell alone).
    pub averaging_levels: Vec<AveragingLevel>,
    pub contact_radius_mm: f64,
    pub void_scale: f64,
    /// Face-connected pieces of the solid cells.
    pub pieces: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct AveragingLevel {
    pub radius_mm: f64,
    /// Walls at least this thick get this radius.
    pub wall_mm: f64,
    pub cells: usize,
}

/// Where a criterion governs.
#[derive(Clone, Debug, Serialize)]
pub struct Location {
    /// Analysis cell index.
    pub cell: usize,
    pub part_mm: [f64; 3],
    /// Printer frame as written (on the bed).
    pub printer_mm: [f64; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct ContactZone {
    pub cells: usize,
    pub max_von_mises_pa: f64,
    pub max_principal_pa: f64,
    pub max_interlayer_index: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct BearingCheck {
    pub region: String,
    pub diameter_mm: f64,
    pub length_mm: f64,
    pub inplane_force_n: f64,
    pub stress_pa: f64,
    pub allowable_pa: f64,
    /// S_xy / stress.
    pub sf: f64,
}

/// One case on one support set.
#[derive(Clone, Debug, Serialize)]
pub struct CaseStrength {
    pub case: String,
    pub supports: String,
    pub compliance_j: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optimizer_compliance_j: Option<f64>,
    pub max_displacement_mm: f64,
    pub pcg_iterations: usize,
    pub relative_residual: f64,
    pub converged: bool,
    /// Sphere-averaged, outside the contact zone.
    pub max_von_mises_pa: f64,
    pub max_principal_pa: f64,
    /// sqrt((<s_zz>+ / S_z)^2 + (tau_z / S_zshear)^2); the criterion is <= 1/SF.
    pub max_interlayer_index: f64,
    /// S_xy / max(von Mises, principal tension); infinite if unstressed.
    pub sf_in_plane: f64,
    /// Which of the two governs in-plane: "von_mises" or "principal".
    pub in_plane_measure: &'static str,
    /// 1 / interlayer index.
    pub sf_interlayer: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sf_bearing: Option<f64>,
    pub sf: f64,
    pub mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    pub in_plane_location: Option<Location>,
    pub interlayer_location: Option<Location>,
    pub contact: ContactZone,
    pub bearing: Vec<BearingCheck>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Governing {
    pub case: String,
    pub supports: String,
    pub mode: &'static str,
    pub sf: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<Location>,
    /// The bearing region when the mode is bolt bearing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct StrengthTiming {
    pub voxelize_s: f64,
    pub boundary_s: f64,
    pub setup_s: f64,
    pub solve_s: f64,
    pub stress_s: f64,
    pub total_s: f64,
}

/// The reanalysis of one part.
#[derive(Clone, Debug, Serialize)]
pub struct StrengthReport {
    pub allowables: Allowables,
    pub analysis_grid: AnalysisGrid,
    pub solver: String,
    pub rtol: f64,
    /// Minimum over cells, cases, support sets and bearing checks.
    pub sf_achieved: f64,
    /// `blocked` is empty and SF_achieved >= target.
    pub passes: bool,
    /// Why the SF cannot be trusted; any entry blocks a pass.
    pub blocked: Vec<String>,
    /// "fail" when the load path is broken (a loaded piece not connected to
    /// a support, load leaking into the pinned void), "not_run" when only a
    /// solve did not converge; absent when nothing blocks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked_verdict: Option<&'static str>,
    pub governing: Option<Governing>,
    pub support_sets: Vec<String>,
    pub results: Vec<CaseStrength>,
    pub reactions: Vec<ReactionReport>,
    pub warnings: Vec<String>,
    pub not_modelled: Vec<&'static str>,
    pub timing: StrengthTiming,
}

/// Per-cell fields over every case and support set (for `stress.vti`).
pub struct StressFields {
    pub grid: StructuredGrid,
    pub solid: Vec<u8>,
    /// In the contact zone of some support set.
    pub contact: Vec<u8>,
    pub von_mises_pa: Vec<f64>,
    pub max_principal_pa: Vec<f64>,
    pub interlayer_index: Vec<f64>,
    /// Minimum cell SF (in-plane and interlayer); 0 on void cells, capped at 1e3.
    pub sf: Vec<f64>,
}

pub struct StrengthOutcome {
    pub report: StrengthReport,
    pub fields: StressFields,
}

/// The analysis grid: the optimizer lattice (refined by `r`) over the part's
/// box plus one cell, each axis padded to an even count.
pub fn analysis_grid(
    base: &StructuredGrid,
    lo: [f64; 3],
    hi: [f64; 3],
    r: usize,
) -> StructuredGrid {
    let h = base.h_mm / r as f64;
    let mut origin = [0.0; 3];
    let mut dims = [0usize; 3];
    for a in 0..3 {
        let i0 = ((lo[a] - base.origin_mm[a]) / h).floor() as i64 - 1;
        let i1 = ((hi[a] - base.origin_mm[a]) / h).ceil() as i64 + 1;
        let n = ((i1 - i0).max(1) as usize).div_ceil(2) * 2;
        origin[a] = base.origin_mm[a] + i0 as f64 * h;
        dims[a] = n;
    }
    StructuredGrid {
        nx: dims[0],
        ny: dims[1],
        nz: dims[2],
        h_mm: h,
        origin_mm: origin,
    }
}

fn von_mises(s: &[f64; 6]) -> f64 {
    let (a, b, c) = (s[0] - s[1], s[1] - s[2], s[2] - s[0]);
    (0.5 * (a * a + b * b + c * c) + 3.0 * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5])).sqrt()
}

fn max_principal(s: &[f64; 6]) -> f64 {
    // Voigt [xx, yy, zz, xy, yz, zx].
    let m = [[s[0], s[3], s[5]], [s[3], s[1], s[4]], [s[5], s[4], s[2]]];
    sym3_eigen(m).0[2]
}

/// Per-cell criterion values from an averaged stress.
#[derive(Clone, Copy, Default)]
struct CellMetrics {
    vm: f64,
    p1: f64,
    /// Interlayer index.
    il: f64,
}

fn metrics(s: &[f64; 6], m: &MaterialPreset) -> CellMetrics {
    let tz = (s[4] * s[4] + s[5] * s[5]).sqrt();
    let n = s[2].max(0.0) / m.s_z_pa;
    let t = tz / m.s_zshear_pa;
    CellMetrics {
        vm: von_mises(s),
        p1: max_principal(s),
        il: (n * n + t * t).sqrt(),
    }
}

/// Centroid stress `C B u` (Pa) of every solid cell; zero on void cells.
fn centroid_stress(grid: &StructuredGrid, ke0: &Ke0, solid: &[bool], u: &[f64]) -> Vec<[f64; 6]> {
    let b = &ke0.b_centroid;
    let c = &ke0.c;
    (0..grid.cells())
        .into_par_iter()
        .map(|e| {
            if !solid[e] {
                return [0.0; 6];
            }
            let nodes = grid.cell_nodes(e);
            let mut ue = [0.0; 24];
            for (a, &n) in nodes.iter().enumerate() {
                ue[3 * a..3 * a + 3].copy_from_slice(&u[3 * n..3 * n + 3]);
            }
            let mut eps = [0.0; 6];
            for (q, row) in b.iter().enumerate() {
                eps[q] = row.iter().zip(&ue).map(|(x, y)| x * y).sum();
            }
            let mut s = [0.0; 6];
            for (i, si) in s.iter_mut().enumerate() {
                *si = (0..6).map(|q| c[i][q] * eps[q]).sum();
            }
            s
        })
        .collect()
}

/// Half-widths along x for each (dy, dz) of a ball of radius `rc` cells.
fn disc(rc: f64) -> Vec<(isize, isize, isize)> {
    let reach = rc.floor() as isize;
    let mut disc = Vec::new();
    for dz in -reach..=reach {
        for dy in -reach..=reach {
            let r2 = rc * rc - (dy * dy + dz * dz) as f64;
            if r2 >= -1e-9 {
                let w = (r2.max(0.0) + 1e-9).sqrt().floor() as isize;
                disc.push((dy, dz, w));
            }
        }
    }
    disc
}

/// Averaging radii (mm): the cell alone (0), then h, 1.5 h, 2 h, ... up to
/// `r_max`, which is always the last.
fn averaging_radii(h: f64, r_max: f64) -> Vec<f64> {
    let mut v = vec![0.0];
    let mut k = 2;
    while 0.5 * k as f64 * h < r_max - 1e-9 {
        v.push(0.5 * k as f64 * h);
        k += 1;
    }
    if r_max >= h - 1e-9 {
        v.push(r_max);
    }
    v
}

/// Per solid cell, the index into `radii` of the largest radius r with the
/// cell inside a wall at least `WALL_TO_RADIUS r` thick. "Inside a wall at
/// least T thick" is a ball opening: the cell lies within T/2 (centre
/// distances) of a cell at least T/2 from every void cell centre. A plate of
/// n cells is exactly n h thick; corners of thick blocks read thinner, which
/// only shrinks the radius there.
fn averaging_level(grid: &StructuredGrid, solid: &[bool], radii: &[f64]) -> Vec<u8> {
    let h = grid.h_mm;
    let void: Vec<bool> = solid.iter().map(|s| !s).collect();
    let to_void = crate::printability::squared_edt(grid, &void);
    let mut level = vec![0u8; solid.len()];
    for (k, &r) in radii.iter().enumerate().skip(1) {
        let rc = 0.5 * WALL_TO_RADIUS * r / h;
        let core: Vec<bool> = (0..solid.len())
            .map(|e| solid[e] && to_void[e] >= rc * rc - 1e-9)
            .collect();
        if !core.iter().any(|c| *c) {
            break;
        }
        let to_core = crate::printability::squared_edt(grid, &core);
        level
            .par_iter_mut()
            .zip(to_core.par_iter())
            .zip(solid.par_iter())
            .for_each(|((l, d), s)| {
                if *s && *d <= rc * rc + 1e-9 {
                    *l = k as u8;
                }
            });
    }
    level
}

/// Mean of `sigma` over solid cells whose centres lie within the cell's
/// radius `radii[level[e]]` of each solid cell's centre. Row prefix sums
/// along x make each cell cost one term per (dy, dz) in the disc instead of
/// one per cell in the ball.
fn sphere_average(
    grid: &StructuredGrid,
    solid: &[bool],
    sigma: &[[f64; 6]],
    radii: &[f64],
    level: &[u8],
) -> Vec<[f64; 6]> {
    let (nx, ny, nz) = (grid.nx, grid.ny, grid.nz);
    // Prefix sums per row: 7 values (6 stresses + count) at nx + 1 positions.
    let stride = nx + 1;
    let mut prefix = vec![[0.0f64; 7]; stride * ny * nz];
    prefix
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(row, out)| {
            let mut acc = [0.0; 7];
            for i in 0..nx {
                let e = i + nx * row;
                if solid[e] {
                    for q in 0..6 {
                        acc[q] += sigma[e][q];
                    }
                    acc[6] += 1.0;
                }
                out[i + 1] = acc;
            }
        });
    let discs: Vec<Vec<(isize, isize, isize)>> =
        radii.iter().map(|r| disc(r / grid.h_mm)).collect();
    (0..grid.cells())
        .into_par_iter()
        .map(|e| {
            if !solid[e] {
                return [0.0; 6];
            }
            let [i, j, k] = grid.cell_ijk(e).map(|v| v as isize);
            let mut acc = [0.0; 7];
            for &(dy, dz, w) in &discs[level[e] as usize] {
                let (jj, kk) = (j + dy, k + dz);
                if jj < 0 || kk < 0 || jj >= ny as isize || kk >= nz as isize {
                    continue;
                }
                let row = (jj as usize + ny * kk as usize) * stride;
                let a = (i - w).max(0) as usize;
                let b = ((i + w + 1).min(nx as isize)) as usize;
                let (p, q) = (&prefix[row + b], &prefix[row + a]);
                for t in 0..7 {
                    acc[t] += p[t] - q[t];
                }
            }
            let n = acc[6].max(1.0);
            [0, 1, 2, 3, 4, 5].map(|t| acc[t] / n)
        })
        .collect()
}

fn aabb_distance(b: &Aabb, p: [f64; 3]) -> f64 {
    let d = [0, 1, 2].map(|a| (b.min[a] - p[a]).max(p[a] - b.max[a]).max(0.0));
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// Solid cells whose centre lies within `radius_mm` of the region.
fn region_zone(
    boundary: &BoundaryModel,
    region: &str,
    grid: &StructuredGrid,
    solid: &[bool],
    radius_mm: f64,
) -> Vec<bool> {
    let patch = match &boundary.geometry {
        BoundaryGeometry::Patches(p) => p.get(region).map(|p| TriBvh::new(&p.mesh)),
        BoundaryGeometry::Boxes { .. } => None,
    };
    let aabb = match boundary.regions.get(region) {
        Some(Region::Box(b)) => Some(boundary.transform.aabb(b.min, b.max)),
        _ => None,
    };
    (0..grid.cells())
        .into_par_iter()
        .map(|e| {
            if !solid[e] {
                return false;
            }
            let c = grid.cell_center_mm(e);
            if let Some(bvh) = &patch {
                return bvh.closest_within(c, radius_mm).is_some();
            }
            aabb.is_some_and(|b| aabb_distance(&b, c) <= radius_mm)
        })
        .collect()
}

fn location(grid: &StructuredGrid, boundary: &BoundaryModel, e: usize, z_shift: f64) -> Location {
    let c = grid.cell_center_mm(e);
    Location {
        cell: e,
        part_mm: boundary.transform.point_to_part(c),
        printer_mm: [c[0], c[1], c[2] + z_shift],
    }
}

fn sf_of(limit: f64, value: f64) -> f64 {
    if value > 0.0 {
        limit / value
    } else {
        f64::INFINITY
    }
}

/// Run the reanalysis. `Err` for inputs that cannot be analysed (an open
/// mesh, a load or support that finds nothing on the part).
pub fn analyse(input: &StrengthInput<'_>) -> Result<StrengthOutcome, String> {
    let t0 = Instant::now();
    let m = input.material;
    let base = input.base_grid;
    let h0 = base.h_mm;
    let (lo, hi) = input.part.bbox().ok_or("STRENGTH_PART_EMPTY")?;
    let refinement = match input.refinement {
        Some(r) if r == 1 || r == 2 => r,
        Some(r) => return Err(format!("STRENGTH_REFINEMENT_INVALID: {r}")),
        None => {
            if analysis_grid(base, lo, hi, 2).cells() <= MAX_REFINED_CELLS {
                2
            } else {
                1
            }
        }
    };
    let grid = analysis_grid(base, lo, hi, refinement);
    if grid.cells() > crate::problem::MAX_CELLS {
        return Err(format!(
            "STRENGTH_GRID_TOO_LARGE: {} cells > {}",
            grid.cells(),
            crate::problem::MAX_CELLS
        ));
    }
    let h = grid.h_mm;
    let solid = inside_mask(&grid, input.part, Lattice::Centres)?;
    let solid_cells = solid.iter().filter(|s| **s).count();
    if solid_cells == 0 {
        return Err("STRENGTH_PART_EMPTY: no cell centre inside the part".into());
    }
    let classes: Vec<CellClass> = solid
        .iter()
        .map(|s| {
            if *s {
                CellClass::Preserve
            } else {
                CellClass::Outside
            }
        })
        .collect();
    let voxelize_s = t0.elapsed().as_secs_f64();

    let t = Instant::now();
    let resolved = input.boundary.resolve(&grid, &classes)?;
    let averaging_radius_mm = input.filter_radius_mm.max(2.0 * h0);
    let radii = averaging_radii(h, averaging_radius_mm);
    let level = averaging_level(&grid, &solid, &radii);
    let averaging_levels: Vec<AveragingLevel> = radii
        .iter()
        .enumerate()
        .map(|(k, &r)| AveragingLevel {
            radius_mm: r,
            wall_mm: WALL_TO_RADIUS * r,
            cells: (0..grid.cells())
                .filter(|&e| solid[e] && level[e] as usize == k)
                .count(),
        })
        .collect();
    let (piece, pieces) = solid_pieces(&grid, &solid);
    let contact_radius_mm = CONTACT_VOXELS * h0;
    // Contact zone per region, then per set.
    let mut zone_cache: std::collections::BTreeMap<String, Vec<bool>> = Default::default();
    let mut zone = |name: &str| -> Vec<bool> {
        zone_cache
            .entry(name.to_string())
            .or_insert_with(|| region_zone(input.boundary, name, &grid, &solid, contact_radius_mm))
            .clone()
    };
    let load_regions: Vec<String> = {
        let mut v: Vec<String> = input
            .boundary
            .load_cases
            .iter()
            .flat_map(|c| c.loads.iter().map(|l| l.region.clone()))
            .collect();
        v.sort();
        v.dedup();
        v
    };
    let mut load_zone = vec![false; grid.cells()];
    for r in &load_regions {
        for (z, v) in load_zone.iter_mut().zip(zone(r)) {
            *z |= v;
        }
    }
    let set_zones: Vec<Vec<bool>> = resolved
        .sets
        .iter()
        .map(|set| {
            let mut z = load_zone.clone();
            for p in &set.supports.patches {
                for (a, v) in z.iter_mut().zip(zone(&p.region)) {
                    *a |= v;
                }
            }
            z
        })
        .collect();
    let boundary_s = t.elapsed().as_secs_f64();

    let c = m.stiffness()?;
    let ke0 = ke::hex8_cube(h * 1e-3, &c);
    let scale: Vec<f64> = solid
        .iter()
        .map(|s| if *s { 1.0 } else { VOID_SCALE })
        .collect();
    let frozen: Vec<bool> = solid.iter().map(|s| !s).collect();
    let allow = Allowables {
        s_xy_pa: m.s_xy_pa,
        s_z_pa: m.s_z_pa,
        s_zshear_pa: m.s_zshear_pa,
        target_sf: input.target_sf,
        in_plane_allowable_pa: m.s_xy_pa / input.target_sf,
        interlayer_allowable_pa: m.s_z_pa / input.target_sf,
        interlayer_shear_allowable_pa: m.s_zshear_pa / input.target_sf,
    };

    let n = grid.cells();
    let mut f_vm = vec![0.0; n];
    let mut f_p1 = vec![f64::NEG_INFINITY; n];
    let mut f_il = vec![0.0; n];
    let mut f_sf = vec![f64::INFINITY; n];
    let mut f_contact = vec![0u8; n];
    let mut results = Vec::new();
    let mut all_reactions = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut blocked: Vec<String> = Vec::new();
    let mut broken = false;
    let mut solver_name = String::new();
    let (mut setup_s, mut solve_s, mut stress_s) = (0.0, 0.0, 0.0);
    for (si, set) in resolved.sets.iter().enumerate() {
        for w in &set.warnings {
            warnings.push(format!("[{}] {w}", set.supports.name));
        }
        // A loaded piece off the supports: its consequences (no convergence,
        // load into the void) are not repeated.
        let mut set_broken = false;
        for msg in unsupported_pieces(&grid, input.boundary, &solid, &piece, pieces, set, h) {
            match msg {
                Ok(b) => {
                    set_broken = true;
                    blocked.push(b);
                }
                Err(w) => warnings.push(w),
            }
        }
        broken |= set_broken;
        let t = Instant::now();
        let mut backend = input.solver.backend(n);
        backend.setup(&grid, &frozen, &set.fixed, &ke0)?;
        backend.update(&scale)?;
        setup_s += t.elapsed().as_secs_f64();
        solver_name = backend.description();
        let t = Instant::now();
        let mut us = Vec::new();
        let mut stats = Vec::new();
        for case in &set.cases {
            let mut u = vec![0.0; grid.dofs()];
            let st = backend.solve(&case.rhs, &mut u, RTOL, input.max_pcg_iterations)?;
            if !st.converged && !set_broken {
                let msg = format!(
                    "REANALYSIS_NOT_CONVERGED [{}/{}]: relative residual {:.2e} after {} \
                     iterations (target {RTOL:.0e})",
                    set.supports.name, case.name, st.relative_residual, st.iterations
                );
                if st.relative_residual.is_finite() && st.relative_residual <= RESIDUAL_BLOCK {
                    warnings.push(format!("{msg}; close enough for the stresses"));
                } else {
                    blocked.push(format!("{msg}; the stresses cannot be trusted"));
                }
            }
            us.push(u);
            stats.push(st);
        }
        for w in backend.warnings() {
            warnings.push(format!("[{}] {w}", set.supports.name));
        }
        solve_s += t.elapsed().as_secs_f64();
        let reps = reactions::case_reports(
            &grid,
            &input.boundary.transform,
            &ke0.k,
            &scale,
            &set.supports,
            &set.fixed,
            &set.cases,
            &us,
        )?;
        for r in reps.iter().filter(|_| !set_broken) {
            let share = r.inactive_share;
            let msg = format!(
                "[{}/{}]: reactions on the pinned void around the part add up to {:.1}% of \
                 the applied load (net {:.3} N of {:.3} N applied); the supports carry {:.3} N",
                set.supports.name,
                r.case,
                100.0 * share,
                norm3(r.inactive_force_n),
                norm3(r.applied_force_n),
                norm3(r.support_force_n)
            );
            if share > LEAK_FAIL {
                broken = true;
                blocked.push(format!(
                    "REANALYSIS_VOID_CARRIES_LOAD {msg}: part of the load path is not \
                     connected to the supports, or hangs on a voxel edge or corner"
                ));
            } else if share > LEAK_WARN {
                warnings.push(format!("REANALYSIS_VOID_CARRIES_LOAD {msg}"));
            }
        }
        let t = Instant::now();
        let contact = &set_zones[si];
        for (e, z) in contact.iter().enumerate() {
            if *z {
                f_contact[e] = 1;
            }
        }
        for (ci, case) in set.cases.iter().enumerate() {
            let u = &us[ci];
            let raw = centroid_stress(&grid, &ke0, &solid, u);
            let avg = sphere_average(&grid, &solid, &raw, &radii, &level);
            let cm: Vec<CellMetrics> = avg
                .par_iter()
                .zip(solid.par_iter())
                .map(|(s, so)| {
                    if *so {
                        metrics(s, m)
                    } else {
                        CellMetrics::default()
                    }
                })
                .collect();
            // Maxima, lowest cell index on ties.
            let (mut vm, mut p1, mut il, mut ip) = (0.0, f64::NEG_INFINITY, 0.0, 0.0);
            let (mut ip_cell, mut il_cell) = (None, None);
            let mut ip_measure = "von_mises";
            let mut cz = ContactZone {
                cells: 0,
                max_von_mises_pa: 0.0,
                max_principal_pa: 0.0,
                max_interlayer_index: 0.0,
            };
            for e in 0..n {
                if !solid[e] {
                    continue;
                }
                let q = cm[e];
                let qip = q.vm.max(q.p1.max(0.0));
                let cell_sf = sf_of(m.s_xy_pa, qip).min(sf_of(1.0, q.il));
                f_vm[e] = f64::max(f_vm[e], q.vm);
                f_p1[e] = f64::max(f_p1[e], q.p1);
                f_il[e] = f64::max(f_il[e], q.il);
                f_sf[e] = f64::min(f_sf[e], cell_sf);
                if contact[e] {
                    cz.cells += 1;
                    cz.max_von_mises_pa = cz.max_von_mises_pa.max(q.vm);
                    cz.max_principal_pa = cz.max_principal_pa.max(q.p1);
                    cz.max_interlayer_index = cz.max_interlayer_index.max(q.il);
                    continue;
                }
                vm = f64::max(vm, q.vm);
                p1 = f64::max(p1, q.p1);
                if qip > ip {
                    ip = qip;
                    ip_cell = Some(e);
                    ip_measure = if q.p1 > q.vm {
                        "principal"
                    } else {
                        "von_mises"
                    };
                }
                if q.il > il {
                    il = q.il;
                    il_cell = Some(e);
                }
            }
            let rep = &reps[ci];
            let bearing: Vec<BearingCheck> = rep
                .patches
                .iter()
                .filter_map(|p| {
                    p.bearing.as_ref().map(|b| BearingCheck {
                        region: p.region.clone(),
                        diameter_mm: b.diameter_mm,
                        length_mm: b.length_mm,
                        inplane_force_n: b.inplane_force_n,
                        stress_pa: b.stress_pa,
                        allowable_pa: allow.in_plane_allowable_pa,
                        sf: sf_of(m.s_xy_pa, b.stress_pa),
                    })
                })
                .collect();
            let sf_ip = sf_of(m.s_xy_pa, ip);
            let sf_il = sf_of(1.0, il);
            let worst_bearing =
                bearing
                    .iter()
                    .enumerate()
                    .fold(None, |best: Option<(usize, f64)>, (k, b)| match best {
                        Some((_, s)) if s <= b.sf => best,
                        _ => Some((k, b.sf)),
                    });
            let sf_b = worst_bearing.map(|(_, s)| s);
            let (mut sf, mut mode, mut cell) = (
                sf_ip,
                if ip_measure == "principal" {
                    "in_plane_principal"
                } else {
                    "in_plane_von_mises"
                },
                ip_cell,
            );
            if sf_il < sf {
                (sf, mode, cell) = (sf_il, "interlayer", il_cell);
            }
            if let Some(b) = sf_b
                && b < sf
            {
                (sf, mode, cell) = (b, "bolt_bearing", None);
            }
            let compliance_j = par::dot(&case.rhs, u);
            let optimizer_compliance_j = if si == 0 {
                input
                    .optimizer_compliance_j
                    .and_then(|v| v.get(ci).copied())
            } else {
                None
            };
            if let Some(c0) = optimizer_compliance_j
                && c0 > 0.0
                && ((compliance_j - c0) / c0).abs() > COMPLIANCE_MISMATCH
            {
                let hint = if compliance_j > c0 {
                    "look for a disconnected or collapsed member the Emin floor hid"
                } else {
                    "the written part is stiffer than the optimizer's gray field, usually from \
                     extra material (keep-out margins, unconverged gray cells); not a weakness"
                };
                warnings.push(format!(
                    "REANALYSIS_COMPLIANCE_MISMATCH [{}]: the part's compliance {compliance_j:.4e} \
                     J differs from the optimizer's {c0:.4e} J by {:+.1}% (limit {:.0}%); {hint}",
                    case.name,
                    100.0 * (compliance_j - c0) / c0,
                    100.0 * COMPLIANCE_MISMATCH
                ));
            }
            let max_u = 1e3
                * par::max_by(u.len() / 3, |k| {
                    (u[3 * k] * u[3 * k]
                        + u[3 * k + 1] * u[3 * k + 1]
                        + u[3 * k + 2] * u[3 * k + 2])
                        .sqrt()
                });
            let loc =
                |c: Option<usize>| c.map(|e| location(&grid, input.boundary, e, input.z_shift_mm));
            results.push(CaseStrength {
                case: case.name.clone(),
                supports: set.supports.name.clone(),
                compliance_j,
                optimizer_compliance_j,
                max_displacement_mm: max_u,
                pcg_iterations: stats[ci].iterations,
                relative_residual: stats[ci].relative_residual,
                converged: stats[ci].converged,
                max_von_mises_pa: vm,
                max_principal_pa: if p1.is_finite() { p1 } else { 0.0 },
                max_interlayer_index: il,
                sf_in_plane: sf_ip,
                in_plane_measure: ip_measure,
                sf_interlayer: sf_il,
                sf_bearing: sf_b,
                sf,
                mode,
                location: loc(cell),
                in_plane_location: loc(ip_cell),
                interlayer_location: loc(il_cell),
                contact: cz,
                bearing,
            });
            if ip_cell.is_none() && il_cell.is_none() {
                warnings.push(format!(
                    "STRENGTH_ALL_IN_CONTACT_ZONE [{}/{}]: every solid cell lies within {} mm of a \
                     load or support patch, so only bearing is checked",
                    set.supports.name, case.name, contact_radius_mm
                ));
            }
        }
        stress_s += t.elapsed().as_secs_f64();
        all_reactions.extend(reps);
    }
    // Overall governing result: lowest SF, first in (set, case) order on ties.
    let mut governing: Option<Governing> = None;
    for r in &results {
        if governing.as_ref().is_none_or(|g| r.sf < g.sf) {
            let region = (r.mode == "bolt_bearing")
                .then(|| {
                    r.bearing
                        .iter()
                        .fold(None, |best: Option<&BearingCheck>, b| match best {
                            Some(x) if x.sf <= b.sf => best,
                            _ => Some(b),
                        })
                        .map(|b| b.region.clone())
                })
                .flatten();
            governing = Some(Governing {
                case: r.case.clone(),
                supports: r.supports.clone(),
                mode: r.mode,
                sf: r.sf,
                location: r.location.clone(),
                region,
            });
        }
    }
    let sf_achieved = governing.as_ref().map_or(f64::INFINITY, |g| g.sf);
    warnings.dedup();
    let mut not_modelled = NOT_MODELLED.to_vec();
    if !input.boundary.variants.is_empty() {
        not_modelled.push(NOT_MODELLED_LIFT_OFF);
    }
    for p in &mut f_p1 {
        if !p.is_finite() {
            *p = 0.0;
        }
    }
    for (s, so) in f_sf.iter_mut().zip(&solid) {
        *s = if *so { s.min(1e3) } else { 0.0 };
    }
    let report = StrengthReport {
        allowables: allow,
        analysis_grid: AnalysisGrid {
            grid: grid.clone(),
            refinement,
            cells: n,
            solid_cells,
            solid_volume_mm3: solid_cells as f64 * h * h * h,
            mesh_volume_mm3: input.part.signed_volume(),
            inactive_nodes: resolved.inactive_nodes,
            averaging_radius_mm,
            averaging_levels,
            contact_radius_mm,
            void_scale: VOID_SCALE,
            pieces,
        },
        solver: solver_name,
        rtol: RTOL,
        sf_achieved,
        passes: blocked.is_empty() && sf_achieved >= input.target_sf,
        blocked_verdict: if blocked.is_empty() {
            None
        } else if broken {
            Some("fail")
        } else {
            Some("not_run")
        },
        blocked,
        governing,
        support_sets: resolved
            .sets
            .iter()
            .map(|s| s.supports.name.clone())
            .collect(),
        results,
        reactions: all_reactions,
        warnings,
        not_modelled,
        timing: StrengthTiming {
            voxelize_s,
            boundary_s,
            setup_s,
            solve_s,
            stress_s,
            total_s: t0.elapsed().as_secs_f64(),
        },
    };
    Ok(StrengthOutcome {
        report,
        fields: StressFields {
            grid,
            solid: solid.iter().map(|s| u8::from(*s)).collect(),
            contact: f_contact,
            von_mises_pa: f_vm,
            max_principal_pa: f_p1,
            interlayer_index: f_il,
            sf: f_sf,
        },
    })
}

fn norm3(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// Face-connected pieces of the solid cells: a label per cell (`usize::MAX`
/// on void), numbered in cell order, and the count.
fn solid_pieces(grid: &StructuredGrid, solid: &[bool]) -> (Vec<usize>, usize) {
    let n = grid.cells();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut i: usize) -> usize {
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let strides = [1, grid.nx, grid.nx * grid.ny];
    for e in 0..n {
        if !solid[e] {
            continue;
        }
        let ijk = grid.cell_ijk(e);
        for a in 0..3 {
            if ijk[a] > 0 && solid[e - strides[a]] {
                let (x, y) = (find(&mut parent, e), find(&mut parent, e - strides[a]));
                if x != y {
                    parent[x.max(y)] = x.min(y);
                }
            }
        }
    }
    let mut label = vec![usize::MAX; n];
    let mut root_label = vec![usize::MAX; n];
    let mut count = 0;
    for e in 0..n {
        if solid[e] {
            let r = find(&mut parent, e);
            if root_label[r] == usize::MAX {
                root_label[r] = count;
                count += 1;
            }
            label[e] = root_label[r];
        }
    }
    (label, count)
}

/// Pieces that no support of `set` touches. A loaded one breaks the load
/// path (`Ok`, blocks a pass); an unloaded one is a loose piece (`Err`, a
/// warning).
fn unsupported_pieces(
    grid: &StructuredGrid,
    boundary: &BoundaryModel,
    solid: &[bool],
    piece: &[usize],
    pieces: usize,
    set: &crate::boundary::ResolvedSet,
    h: f64,
) -> Vec<Result<String, String>> {
    if pieces == 0 {
        return Vec::new();
    }
    let mut support_node = vec![false; grid.nodes()];
    for p in &set.supports.patches {
        if !p.axes.is_empty() {
            for &n in &p.nodes {
                support_node[n] = true;
            }
        }
    }
    let mut load_node = vec![false; grid.nodes()];
    for c in &set.cases {
        for (n, f) in c.rhs.chunks(3).enumerate() {
            if f.iter().any(|v| *v != 0.0) {
                load_node[n] = true;
            }
        }
        for &(d, f) in &c.absorbed {
            if f != 0.0 {
                load_node[d / 3] = true;
            }
        }
    }
    let mut supported = vec![false; pieces];
    let mut loaded = vec![false; pieces];
    let mut cells = vec![0usize; pieces];
    let mut first = vec![usize::MAX; pieces];
    for e in 0..grid.cells() {
        if !solid[e] {
            continue;
        }
        let p = piece[e];
        cells[p] += 1;
        if first[p] == usize::MAX {
            first[p] = e;
        }
        for n in grid.cell_nodes(e) {
            supported[p] |= support_node[n];
            loaded[p] |= load_node[n];
        }
    }
    (0..pieces)
        .filter(|&p| !supported[p])
        .map(|p| {
            let at = boundary
                .transform
                .point_to_part(grid.cell_center_mm(first[p]));
            let what = format!(
                "[{}] a piece of {} cells ({:.1} mm3) starting at part ({:.1}, {:.1}, {:.1}) mm \
                 is not connected (through cell faces) to any support",
                set.supports.name,
                cells[p],
                cells[p] as f64 * h * h * h,
                at[0],
                at[1],
                at[2]
            );
            if loaded[p] {
                Ok(format!(
                    "STRENGTH_PART_DISCONNECTED {what}, and it carries load: nothing holds it"
                ))
            } else {
                Err(format!("STRENGTH_LOOSE_PIECE {what}; it carries no load"))
            }
        })
        .collect()
}

/// The auto-strengthen step: `min(vf (target / achieved)^0.7, 1.5 vf, 1)`.
pub fn bumped_volume_fraction(vf: f64, target_sf: f64, achieved_sf: f64) -> f64 {
    let ratio = if achieved_sf > 0.0 {
        target_sf / achieved_sf
    } else {
        f64::INFINITY
    };
    (vf * ratio.powf(0.7)).min(1.5 * vf).min(1.0)
}

/// What to do when the load path is broken.
pub const BROKEN_HINT: &str = "the load does not reach the supports: look for a member that was \
cut through or a piece that touches the rest only along an edge or at a corner, and join it with \
material (a few mm of wall), then check again";

/// What to try when the part cannot reach the target.
pub fn hint(mode: &str) -> String {
    let first = match mode {
        "interlayer" => {
            "the weak spot is interlayer (Z) stress: re-orient the part so the primary tension \
             lies in the XY plane"
        }
        "bolt_bearing" => {
            "the weak spot is bolt bearing on a hole wall: use a longer hole wall (thicker boss), \
             a larger bolt or more bolts"
        }
        _ => "the weak spot is in-plane stress: enlarge the design space around it",
    };
    format!(
        "{first}; otherwise enlarge the design space, re-orient so primary tension lies in XY, or \
         lower the target safety factor"
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn criteria_of_simple_states() {
        let m = crate::material::preset(crate::material::PLA_NOMINAL_V1).unwrap();
        let q = metrics(&[10e6, 0.0, 0.0, 0.0, 0.0, 0.0], &m);
        assert!((q.vm - 10e6).abs() < 1e-6 && (q.p1 - 10e6).abs() < 1e-6 && q.il == 0.0);
        let q = metrics(&[0.0, 0.0, 10e6, 0.0, 0.0, 0.0], &m);
        assert!((q.il - 0.5).abs() < 1e-12);
        // Compression along Z does not open layers.
        assert_eq!(metrics(&[0.0, 0.0, -10e6, 0.0, 0.0, 0.0], &m).il, 0.0);
        // Pure shear tau_yz = tau_zx = 3 MPa: tau_z = 3 sqrt 2 MPa.
        let q = metrics(&[0.0, 0.0, 0.0, 0.0, 3e6, 3e6], &m);
        assert!((q.il - 3e6 * 2f64.sqrt() / 20e6).abs() < 1e-12);
        assert!((q.vm - 3e6 * 6f64.sqrt()).abs() < 1e-3);
        // vf bump.
        assert!((bumped_volume_fraction(0.2, 4.0, 2.0) - 0.3).abs() < 1e-12);
        let v = bumped_volume_fraction(0.2, 4.0, 3.5);
        assert!((v - 0.2 * (4.0f64 / 3.5).powf(0.7)).abs() < 1e-12);
        assert_eq!(bumped_volume_fraction(0.9, 4.0, 1.0), 1.0);
    }

    #[test]
    fn sphere_average_matches_brute_force() {
        let g = StructuredGrid {
            nx: 9,
            ny: 7,
            nz: 6,
            h_mm: 0.5,
            origin_mm: [0.0; 3],
        };
        let solid: Vec<bool> = (0..g.cells()).map(|e| (e * 7919) % 5 != 0).collect();
        let sigma: Vec<[f64; 6]> = (0..g.cells())
            .map(|e| [0, 1, 2, 3, 4, 5].map(|q| ((e * 31 + q * 17) % 23) as f64 - 11.0))
            .collect();
        let radii = [0.0, 0.5, 0.75, 1.3];
        let level: Vec<u8> = (0..g.cells()).map(|e| ((e * 13) % 4) as u8).collect();
        let fast = sphere_average(&g, &solid, &sigma, &radii, &level);
        for e in 0..g.cells() {
            if !solid[e] {
                continue;
            }
            let r = radii[level[e] as usize];
            let c = g.cell_center_mm(e);
            let (mut s, mut cnt) = ([0.0; 6], 0.0);
            for f in 0..g.cells() {
                let d = g.cell_center_mm(f);
                let r2: f64 = (0..3).map(|a| (c[a] - d[a]).powi(2)).sum();
                if solid[f] && r2 <= r * r + 1e-9 {
                    for q in 0..6 {
                        s[q] += sigma[f][q];
                    }
                    cnt += 1.0;
                }
            }
            for q in 0..6 {
                assert!((fast[e][q] - s[q] / cnt).abs() < 1e-12, "{e} {q}");
            }
        }
    }

    #[test]
    fn averaging_radius_follows_wall_thickness() {
        // A 4-cell plate (2 mm at h = 0.5) next to a 12-cell block (6 mm).
        let g = StructuredGrid {
            nx: 30,
            ny: 20,
            nz: 16,
            h_mm: 0.5,
            origin_mm: [0.0; 3],
        };
        let solid: Vec<bool> = (0..g.cells())
            .map(|e| {
                let [i, j, k] = g.cell_ijk(e);
                (1..19).contains(&j)
                    && ((1..13).contains(&i) && (2..6).contains(&k)
                        || (13..25).contains(&i) && (2..14).contains(&k))
            })
            .collect();
        let radii = averaging_radii(0.5, 2.5);
        assert_eq!(
            radii,
            vec![0.0, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5]
        );
        let level = averaging_level(&g, &solid, &radii);
        // Mid-plate cell, away from the block: T = 2 mm < 8 h, the cell alone.
        assert_eq!(radii[level[g.cell(4, 10, 3)] as usize], 0.0);
        // Block surface cell in the middle of a face: T = 6 mm, r = 0.75 mm.
        assert_eq!(radii[level[g.cell(19, 10, 13)] as usize], 0.75);
        assert_eq!(radii[level[g.cell(19, 10, 8)] as usize], 0.75);
        assert!(level.iter().zip(&solid).all(|(l, s)| *s || *l == 0));
    }

    #[test]
    fn pieces_are_face_connected() {
        let g = StructuredGrid {
            nx: 6,
            ny: 3,
            nz: 3,
            h_mm: 1.0,
            origin_mm: [0.0; 3],
        };
        // Two cells joined by a face, one more touching only along an edge.
        let mut solid = vec![false; g.cells()];
        solid[g.cell(1, 1, 1)] = true;
        solid[g.cell(2, 1, 1)] = true;
        solid[g.cell(3, 2, 2)] = true;
        let (label, n) = solid_pieces(&g, &solid);
        assert_eq!(n, 2);
        assert_eq!(label[g.cell(1, 1, 1)], label[g.cell(2, 1, 1)]);
        assert_ne!(label[g.cell(1, 1, 1)], label[g.cell(3, 2, 2)]);
    }
}
