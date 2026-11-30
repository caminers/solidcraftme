//! Spec intake, validation, orientation, grid, classification and boundary
//! conditions (plan data-flow steps 1-5). This file holds the shared parts and
//! the M1 box path; [`crate::exact`] is the mesh path.
use crate::bc::{self, LoadReport, SupportReport};
use crate::boundary::{BoundaryGeometry, BoundaryModel, SupportSet, VariantReport};
use crate::classify::{self, Aabb, ClassCounts, Domain};
use crate::grid::{CellClass, StructuredGrid};
use crate::ke::{self, Ke0};
use crate::material::{self, MaterialPreset};
use crate::spec::{NamedBox, OptimizerParams, Printer, Spec};
use serde::Serialize;
use std::path::Path;

/// Hard cap on grid size for the in-process CLI (memory guard).
pub const MAX_CELLS: usize = 4_000_000;

pub type Mat3 = [[f64; 3]; 3];

/// p_printer = R p_part + t (mm).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Transform {
    pub rotation: Mat3,
    pub translation_mm: [f64; 3],
}

impl Transform {
    pub fn vector(&self, v: [f64; 3]) -> [f64; 3] {
        let r = &self.rotation;
        [0, 1, 2].map(|i| r[i][0] * v[0] + r[i][1] * v[1] + r[i][2] * v[2])
    }
    pub fn point(&self, p: [f64; 3]) -> [f64; 3] {
        let v = self.vector(p);
        [0, 1, 2].map(|i| v[i] + self.translation_mm[i])
    }
    /// Inverse rotation (R^T v).
    pub fn vector_to_part(&self, v: [f64; 3]) -> [f64; 3] {
        let r = &self.rotation;
        [0, 1, 2].map(|i| r[0][i] * v[0] + r[1][i] * v[1] + r[2][i] * v[2])
    }
    pub fn point_to_part(&self, p: [f64; 3]) -> [f64; 3] {
        self.vector_to_part([0, 1, 2].map(|i| p[i] - self.translation_mm[i]))
    }
    pub fn aabb(&self, min: [f64; 3], max: [f64; 3]) -> Aabb {
        let a = self.point(min);
        let b = self.point(max);
        Aabb {
            min: [0, 1, 2].map(|i| a[i].min(b[i])),
            max: [0, 1, 2].map(|i| a[i].max(b[i])),
        }
    }
}

fn matmul(a: &Mat3, b: &Mat3) -> Mat3 {
    let mut c = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            c[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    c
}

/// Rotation taking the part's `up` axis to printer +Z, then `rotate_z_deg`
/// about printer Z. Only 90-degree multiples, so boxes stay axis-aligned.
pub fn orientation_rotation(up: &str, rotate_z_deg: i32) -> Result<Mat3, String> {
    let base: Mat3 = match up {
        "+Z" | "Z" => [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        "-Z" => [[1., 0., 0.], [0., -1., 0.], [0., 0., -1.]],
        "+X" | "X" => [[0., 0., -1.], [0., 1., 0.], [1., 0., 0.]],
        "-X" => [[0., 0., 1.], [0., 1., 0.], [-1., 0., 0.]],
        "+Y" | "Y" => [[1., 0., 0.], [0., 0., -1.], [0., 1., 0.]],
        "-Y" => [[1., 0., 0.], [0., 0., 1.], [0., -1., 0.]],
        _ => return Err(format!("ORIENTATION_UP_INVALID: {up}")),
    };
    let rz: Mat3 = match rotate_z_deg.rem_euclid(360) {
        0 => [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        90 => [[0., -1., 0.], [1., 0., 0.], [0., 0., 1.]],
        180 => [[-1., 0., 0.], [0., -1., 0.], [0., 0., 1.]],
        270 => [[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.]],
        _ => return Err(format!("ORIENTATION_ROTATE_Z_INVALID: {rotate_z_deg}")),
    };
    Ok(matmul(&rz, &base))
}

#[derive(Clone, Debug)]
pub struct CaseRhs {
    pub name: String,
    pub weight: f64,
    /// Printer-frame nodal forces (N), zero on fixed DOFs.
    pub rhs: Vec<f64>,
    /// (DOF, force) deposited on fixed DOFs and taken out of `rhs`: the
    /// supports take it directly. Reactions subtract it (see `reactions`).
    pub absorbed: Vec<(usize, f64)>,
}

/// Everything the optimizer needs.
pub struct Problem {
    pub grid: StructuredGrid,
    pub classes: Vec<CellClass>,
    pub ke0: Ke0,
    pub fixed: Vec<bool>,
    pub cases: Vec<CaseRhs>,
    pub filter_radius_mm: f64,
    pub volume_fraction: f64,
    pub params: OptimizerParams,
    pub initial_x: Vec<f64>,
    /// Mesh-pipeline geometry for the output stage; `None` on the box path.
    pub exact: Option<crate::exact::ExactGeometry>,
    /// DOFs fixed only because their node is inactive (`fixed` is this plus
    /// `supports`). Reactions there are reported separately.
    pub inactive: Vec<bool>,
    /// The spec's boundary conditions, to re-apply on another grid.
    pub boundary: BoundaryModel,
    /// The case supports on this grid (what `fixed` holds).
    pub supports: SupportSet,
    /// `support_variants` on this grid, for the strength stage; the optimizer
    /// ignores them.
    pub support_variants: Vec<SupportSet>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PrimitiveReport {
    pub role: &'static str,
    pub name: String,
    /// Printer frame.
    pub box_mm: Aabb,
    /// Extent of the cells that represent it (class-specific), printer frame.
    pub voxelized_mm: Option<Aabb>,
}

/// Resolved, derived quantities for spec.resolved.json and the report.
#[derive(Clone, Debug, Serialize)]
pub struct Setup {
    pub spec: Spec,
    pub material: MaterialPreset,
    pub transform: Transform,
    pub grid: StructuredGrid,
    pub filter_radius_mm: f64,
    pub filter_stencil: usize,
    pub obstacle_dilation_mm: f64,
    /// Cells that would be Design without the obstacle dilation.
    pub dilation_removed_cells: usize,
    pub min_feature_mm: f64,
    pub grid_multiple: usize,
    pub counts: ClassCounts,
    pub inactive_nodes: usize,
    pub fixed_dofs: usize,
    pub collar_cells: usize,
    pub primitives: Vec<PrimitiveReport>,
    pub loads: Vec<LoadReport>,
    pub supports: Vec<SupportReport>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub support_variants: Vec<VariantReport>,
    pub oriented_extent_mm: [f64; 3],
    pub usable_extent_mm: [f64; 3],
    pub warnings: Vec<String>,
    /// Mesh-pipeline record; absent on the box path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exact: Option<crate::exact::ExactReport>,
}

fn check_box(b: &NamedBox, role: &str) -> Result<(), String> {
    if b.min.iter().chain(&b.max).any(|v| !v.is_finite()) || (0..3).any(|a| b.max[a] <= b.min[a]) {
        return Err(format!(
            "SPEC_BOX_INVALID [{role}/{}]: need min < max",
            b.name
        ));
    }
    Ok(())
}

fn axis_index(c: char) -> Option<usize> {
    match c {
        'x' | 'X' => Some(0),
        'y' | 'Y' => Some(1),
        'z' | 'Z' => Some(2),
        _ => None,
    }
}

/// Build from a spec whose relative mesh paths resolve against `.`.
pub fn build(spec: &Spec) -> Result<(Problem, Setup), String> {
    build_in(spec, Path::new("."))
}

/// Dispatch on the geometry path. `base_dir` is the spec file's directory.
pub fn build_in(spec: &Spec, base_dir: &Path) -> Result<(Problem, Setup), String> {
    if spec.uses_mesh_pipeline() {
        crate::exact::build(spec, base_dir)
    } else {
        build_box(spec, base_dir)
    }
}

/// Spec checks shared by both paths: scalars, cases, boxes, optimizer,
/// material.
pub(crate) fn validate_common(
    spec: &Spec,
    base_dir: &Path,
    warnings: &mut Vec<String>,
) -> Result<MaterialPreset, String> {
    let h = spec.voxel_mm;
    if !(h.is_finite() && h > 0.0) {
        return Err("SPEC_VOXEL_INVALID".into());
    }
    if !(spec.volume_fraction > 0.0 && spec.volume_fraction < 1.0) {
        return Err("SPEC_VOLUME_FRACTION_INVALID: need 0 < vf < 1".into());
    }
    if spec.design_space.is_empty() && spec.mesh_design_space.is_empty() {
        return Err("SPEC_NO_DESIGN_SPACE".into());
    }
    if spec.load_cases.is_empty() {
        return Err("SPEC_NO_LOAD_CASES".into());
    }
    let weight_sum: f64 = spec.load_cases.iter().map(|c| c.weight).sum();
    let weights_valid = spec
        .load_cases
        .iter()
        .all(|c| c.weight.is_finite() && c.weight >= 0.0);
    if weights_valid && weight_sum <= 0.0 {
        return Err("SPEC_CASE_WEIGHTS_ALL_ZERO: at least one load case needs weight > 0".into());
    }
    for b in &spec.design_space {
        check_box(b, "design_space")?;
    }
    for b in &spec.preserve {
        check_box(b, "preserve")?;
    }
    for b in &spec.obstacles {
        check_box(b, "obstacles")?;
    }
    let p = &spec.optimizer;
    let checks: [(&str, bool, String); 14] = [
        ("penal", p.penal >= 1.0, format!("{} < 1", p.penal)),
        (
            "emin",
            p.emin > 0.0 && p.emin < 1.0,
            format!("{} not in (0, 1)", p.emin),
        ),
        (
            "move_limit",
            p.move_limit > 0.0,
            format!("{} <= 0", p.move_limit),
        ),
        (
            "min_move",
            p.min_move > 0.0 && p.min_move <= p.move_limit,
            format!("{} not in (0, move_limit {}]", p.min_move, p.move_limit),
        ),
        (
            "beta_start",
            p.beta_start > 0.0,
            format!("{} <= 0", p.beta_start),
        ),
        (
            "beta_max",
            p.beta_max >= p.beta_start,
            format!("{} < beta_start {}", p.beta_max, p.beta_start),
        ),
        (
            "eta",
            p.eta > 0.0 && p.eta < 1.0,
            format!("{} not in (0, 1)", p.eta),
        ),
        (
            "rtol_early",
            p.rtol_early > 0.0,
            format!("{} <= 0", p.rtol_early),
        ),
        (
            "rtol_late",
            p.rtol_late > 0.0,
            format!("{} <= 0", p.rtol_late),
        ),
        (
            "rtol_final",
            p.rtol_final > 0.0,
            format!("{} <= 0", p.rtol_final),
        ),
        (
            "threshold",
            p.threshold > 0.0 && p.threshold < 1.0,
            format!("{} not in (0, 1)", p.threshold),
        ),
        (
            "change_tol",
            p.change_tol > 0.0,
            format!("{} <= 0", p.change_tol),
        ),
        (
            "objective_tol",
            p.objective_tol >= 0.0,
            format!("{} < 0", p.objective_tol),
        ),
        (
            "oc_volume_tol",
            p.oc_volume_tol > 0.0,
            format!("{} <= 0", p.oc_volume_tol),
        ),
    ];
    for (field, ok, why) in &checks {
        // `!ok` also rejects NaN, which fails every comparison above.
        if !ok {
            return Err(format!("SPEC_OPTIMIZER_INVALID: {field} ({why})"));
        }
    }
    if p.beta_max > 64.0 {
        warnings.push(format!(
            "BETA_MAX_ABOVE_64: beta_max = {}; projection sensitivities of saturated cells \
             underflow and OC freezes them",
            p.beta_max
        ));
    }
    crate::boundary::validate_variants(spec)?;
    material::resolve(&spec.material, base_dir, warnings)
}

/// Rotate the hull, centre it on the bed with its lowest point at z = 0, and
/// check the build volume. Returns the transform and the oriented extent.
pub(crate) fn place_on_bed(
    rotation: Mat3,
    hull: &Aabb,
    printer: &Printer,
) -> Result<(Transform, [f64; 3]), String> {
    let centre = printer.bed_center_mm();
    let translation_mm = [
        centre[0] - 0.5 * (hull.min[0] + hull.max[0]),
        centre[1] - 0.5 * (hull.min[1] + hull.max[1]),
        -hull.min[2],
    ];
    let transform = Transform {
        rotation,
        translation_mm,
    };
    let oriented_extent_mm = hull.extent();
    let usable = printer.usable_extent_mm();
    if (0..3).any(|a| oriented_extent_mm[a] > usable[a] + 1e-9) {
        return Err(format!(
            "SPEC_EXCEEDS_BUILD_VOLUME: oriented extent {oriented_extent_mm:?} mm > usable {usable:?} mm"
        ));
    }
    Ok((transform, oriented_extent_mm))
}

/// (min_feature, filter radius, obstacle dilation), with their warnings.
pub(crate) fn resolve_radii(
    spec: &Spec,
    warnings: &mut Vec<String>,
) -> Result<(f64, f64, f64), String> {
    let h = spec.voxel_mm;
    let min_feature_mm = spec.min_feature_mm.unwrap_or(2.0 * spec.printer.nozzle_mm);
    let filter_radius_mm = match spec.filter_radius_mm {
        Some(r) => r,
        None => (1.5 * h).max(0.8).max(0.5 * min_feature_mm),
    };
    if filter_radius_mm.is_nan() || filter_radius_mm <= 0.0 {
        return Err("SPEC_FILTER_RADIUS_INVALID".into());
    }
    if filter_radius_mm < 1.5 * h - 1e-12 {
        warnings.push(format!(
            "FILTER_RADIUS_BELOW_1.5H: r = {filter_radius_mm} mm < 1.5 h; checkerboards likely"
        ));
    }
    if min_feature_mm < 2.0 * spec.printer.nozzle_mm - 1e-12 {
        warnings.push("MIN_FEATURE_BELOW_TWO_NOZZLE_WIDTHS".into());
    }
    let obstacle_dilation_mm = spec.obstacle_dilation_mm.unwrap_or(h + filter_radius_mm);
    if obstacle_dilation_mm < 0.0 {
        return Err("SPEC_DILATION_INVALID".into());
    }
    Ok((min_feature_mm, filter_radius_mm, obstacle_dilation_mm))
}

/// The grid over the placed hull, each axis padded to the multiple.
pub(crate) fn hull_grid(
    hull: &Aabb,
    transform: &Transform,
    extent: [f64; 3],
    h: f64,
    grid_multiple: usize,
) -> Result<StructuredGrid, String> {
    let lo = [0, 1, 2].map(|a| hull.min[a] + transform.translation_mm[a]);
    let dims = [0, 1, 2].map(|a| {
        let n = ((extent[a] / h) - 1e-9).ceil().max(1.0) as usize;
        n.div_ceil(grid_multiple) * grid_multiple
    });
    let cells = dims[0]
        .checked_mul(dims[1])
        .and_then(|v| v.checked_mul(dims[2]))
        .ok_or("SPEC_GRID_TOO_LARGE")?;
    if cells > MAX_CELLS {
        return Err(format!("SPEC_GRID_TOO_LARGE: {cells} cells > {MAX_CELLS}"));
    }
    Ok(StructuredGrid {
        nx: dims[0],
        ny: dims[1],
        nz: dims[2],
        h_mm: h,
        origin_mm: lo,
    })
}

/// The warning for design space lost to the obstacle dilation.
pub(crate) fn dilation_warning(
    removed: usize,
    design: usize,
    h: f64,
    dilation: f64,
    warnings: &mut Vec<String>,
) {
    let fraction = removed as f64 / (design + removed).max(1) as f64;
    if fraction > 0.05 {
        warnings.push(format!(
            "OBSTACLE_DILATION_REMOVES_DESIGN_SPACE: {removed} cells \
             ({:.1} cm3, {:.1}% of the design space) are void only because obstacles grow by \
             {dilation} mm; set obstacle_dilation_mm lower if that is not intended",
            removed as f64 * h * h * h / 1000.0,
            100.0 * fraction
        ));
    }
}

/// Fixed DOFs of inactive nodes. Returns the mask and the inactive node count.
pub fn inactive_dofs(grid: &StructuredGrid, masks: &bc::NodeMasks) -> (Vec<bool>, usize) {
    let mut fixed = vec![false; grid.dofs()];
    let mut inactive_nodes = 0;
    for n in 0..grid.nodes() {
        if !masks.active[n] {
            inactive_nodes += 1;
            for d in 0..3 {
                fixed[3 * n + d] = true;
            }
        }
    }
    (fixed, inactive_nodes)
}

/// Printer axes for a part-frame `dofs` string, in order.
pub fn printer_axes(transform: &Transform, dofs: &str) -> Result<Vec<usize>, String> {
    dofs.chars()
        .map(|c| {
            let a = axis_index(c).ok_or_else(|| format!("SPEC_SUPPORT_DOFS_INVALID: {dofs}"))?;
            let mut e = [0.0; 3];
            e[a] = 1.0;
            let pv = transform.vector(e);
            Ok((0..3)
                .max_by(|&i, &j| pv[i].abs().total_cmp(&pv[j].abs()))
                .unwrap_or(0))
        })
        .collect()
}

/// Zero the load on fixed DOFs, warning about what the supports absorbed.
/// Returns the absorbed (DOF, force) pairs.
pub(crate) fn absorb_fixed(
    rhs: &mut [f64],
    fixed: &[bool],
    case: &str,
    warnings: &mut Vec<String>,
) -> Vec<(usize, f64)> {
    let mut lost = 0.0;
    let mut absorbed = Vec::new();
    for (i, v) in rhs.iter_mut().enumerate() {
        if fixed[i] {
            lost += v.abs();
            if *v != 0.0 {
                absorbed.push((i, *v));
            }
            *v = 0.0;
        }
    }
    if lost > 0.0 {
        warnings.push(format!(
            "LOAD_ON_FIXED_DOFS [{case}]: {lost:.3e} N absorbed by supports"
        ));
    }
    absorbed
}

/// M1 box-domain build.
fn build_box(spec: &Spec, base_dir: &Path) -> Result<(Problem, Setup), String> {
    let mut warnings = Vec::new();
    let material = validate_common(spec, base_dir, &mut warnings)?;
    let h = spec.voxel_mm;

    // Orientation and placement on the bed.
    let rotation = orientation_rotation(&spec.orientation.up, spec.orientation.rotate_z_deg)?;
    let rot_only = Transform {
        rotation,
        translation_mm: [0.0; 3],
    };
    let mut hull: Option<Aabb> = None;
    for b in spec.design_space.iter().chain(&spec.preserve) {
        let r = rot_only.aabb(b.min, b.max);
        hull = Some(hull.map_or(r, |hh| hh.union(&r)));
    }
    let hull = hull.ok_or("SPEC_NO_DESIGN_SPACE")?;
    let (transform, oriented_extent_mm) = place_on_bed(rotation, &hull, &spec.printer)?;
    let usable = spec.printer.usable_extent_mm();
    let to_printer = |b: &NamedBox| transform.aabb(b.min, b.max);
    let design: Vec<Aabb> = spec.design_space.iter().map(to_printer).collect();
    let preserve: Vec<Aabb> = spec.preserve.iter().map(to_printer).collect();
    let obstacles: Vec<Aabb> = spec.obstacles.iter().map(to_printer).collect();

    let (min_feature_mm, filter_radius_mm, obstacle_dilation_mm) =
        resolve_radii(spec, &mut warnings)?;

    // Grid over design space and preserve, padded to the multiple.
    let grid_multiple = spec.grid_multiple.unwrap_or(4).max(1);
    let grid = hull_grid(&hull, &transform, oriented_extent_mm, h, grid_multiple)?;
    let classes = classify::classify(
        &grid,
        &Domain {
            design: &design,
            preserve: &preserve,
            obstacles: &obstacles,
            dilation_mm: obstacle_dilation_mm,
        },
    );
    let counts = classify::counts(&classes);
    // Design space lost to the dilation (cells that would be Design without it).
    let dilation_removed_cells = if obstacle_dilation_mm > 0.0 && !obstacles.is_empty() {
        let undilated = classify::classify(
            &grid,
            &Domain {
                design: &design,
                preserve: &preserve,
                obstacles: &obstacles,
                dilation_mm: 0.0,
            },
        );
        undilated
            .iter()
            .zip(&classes)
            .filter(|(a, b)| **a == CellClass::Design && **b == CellClass::Obstacle)
            .count()
    } else {
        0
    };
    dilation_warning(
        dilation_removed_cells,
        counts.design,
        h,
        obstacle_dilation_mm,
        &mut warnings,
    );
    if counts.design == 0 {
        warnings.push("NO_DESIGN_CELLS: analysis only; optimization will refuse".into());
    }
    let mut primitives = Vec::new();
    for (role, list, boxes, class) in [
        (
            "design_space",
            &spec.design_space,
            &design,
            CellClass::Design,
        ),
        ("preserve", &spec.preserve, &preserve, CellClass::Preserve),
        ("obstacle", &spec.obstacles, &obstacles, CellClass::Obstacle),
    ] {
        for (nb, b) in list.iter().zip(boxes.iter()) {
            primitives.push(PrimitiveReport {
                role,
                name: nb.name.clone(),
                box_mm: *b,
                voxelized_mm: classify::voxelized_extent(&grid, &classes, b, class),
            });
        }
    }

    // Boundary conditions.
    let masks = bc::node_masks(&grid, &classes);
    let (inactive, inactive_nodes) = inactive_dofs(&grid, &masks);
    let boundary = BoundaryModel::new(
        spec,
        &transform,
        BoundaryGeometry::Boxes {
            obstacles: obstacles.clone(),
            preserve: preserve.clone(),
        },
    );
    // Supports may differ per case, but the operator has one fixed mask, so
    // every case must use the same support set (M1 restriction).
    let (supports, support_reports) = boundary.case_supports(&grid, &masks, &mut warnings)?;
    let variants = boundary.variant_supports(&grid, &masks, &mut warnings)?;
    let fixed = supports.fixed_mask(&inactive);
    let fixed_dofs = fixed.iter().filter(|f| **f).count();
    let (cases, load_reports) = boundary.cases(&grid, &masks, &fixed, &mut warnings)?;

    let (initial_x, collar_cells) =
        initial_design(&grid, &classes, filter_radius_mm, spec.volume_fraction);
    let c = material.stiffness()?;
    let ke0 = ke::hex8_cube(h * 1e-3, &c);
    let filter_stencil = filter_stencil(h, filter_radius_mm);
    let setup = Setup {
        spec: spec.clone(),
        material,
        transform,
        grid: grid.clone(),
        filter_radius_mm,
        filter_stencil,
        obstacle_dilation_mm,
        dilation_removed_cells,
        min_feature_mm,
        grid_multiple,
        counts,
        inactive_nodes,
        fixed_dofs,
        collar_cells,
        primitives,
        loads: load_reports,
        supports: support_reports,
        support_variants: variants.iter().map(|(_, r)| r.clone()).collect(),
        oriented_extent_mm,
        usable_extent_mm: usable,
        warnings,
        exact: None,
    };
    let problem = Problem {
        grid,
        classes,
        ke0,
        fixed,
        inactive,
        cases,
        filter_radius_mm,
        volume_fraction: spec.volume_fraction,
        params: spec.optimizer.clone(),
        initial_x,
        exact: None,
        boundary,
        supports,
        support_variants: variants.into_iter().map(|(s, _)| s).collect(),
    };
    Ok((problem, setup))
}

/// Initial design: vf everywhere in the design space, a collar of about one
/// filter radius around preserve cells seeded at 1. Returns (x, collar cells).
pub(crate) fn initial_design(
    grid: &StructuredGrid,
    classes: &[CellClass],
    filter_radius_mm: f64,
    volume_fraction: f64,
) -> (Vec<f64>, usize) {
    let h = grid.h_mm;
    let reach = (filter_radius_mm / h).ceil() as isize;
    let mut initial_x = vec![0.0; grid.cells()];
    let mut collar_cells = 0;
    for e in 0..grid.cells() {
        initial_x[e] = match classes[e] {
            CellClass::Preserve => 1.0,
            CellClass::Design => {
                let [i, j, k] = grid.cell_ijk(e).map(|v| v as isize);
                let mut near = false;
                'search: for dz in -reach..=reach {
                    for dy in -reach..=reach {
                        for dx in -reach..=reach {
                            let (a, b, c) = (i + dx, j + dy, k + dz);
                            if a < 0
                                || b < 0
                                || c < 0
                                || a >= grid.nx as isize
                                || b >= grid.ny as isize
                                || c >= grid.nz as isize
                            {
                                continue;
                            }
                            let d = h * ((dx * dx + dy * dy + dz * dz) as f64).sqrt();
                            if d <= filter_radius_mm
                                && classes[grid.cell(a as usize, b as usize, c as usize)]
                                    == CellClass::Preserve
                            {
                                near = true;
                                break 'search;
                            }
                        }
                    }
                }
                if near {
                    collar_cells += 1;
                    1.0
                } else {
                    volume_fraction
                }
            }
            _ => 0.0,
        };
    }
    (initial_x, collar_cells)
}

pub(crate) fn filter_stencil(h: f64, filter_radius_mm: f64) -> usize {
    let reach = (filter_radius_mm / h).ceil() as isize;
    let mut n = 0;
    for dz in -reach..=reach {
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                if h * ((dx * dx + dy * dy + dz * dz) as f64).sqrt() < filter_radius_mm {
                    n += 1;
                }
            }
        }
    }
    n
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn rotations_are_proper_and_map_up_to_z() {
        for (up, axis, sign) in [
            ("+X", 0, 1.0),
            ("-X", 0, -1.0),
            ("+Y", 1, 1.0),
            ("-Y", 1, -1.0),
            ("+Z", 2, 1.0),
            ("-Z", 2, -1.0),
        ] {
            for rz in [0, 90, 180, 270] {
                let r = orientation_rotation(up, rz).unwrap();
                let t = Transform {
                    rotation: r,
                    translation_mm: [0.0; 3],
                };
                let mut e = [0.0; 3];
                e[axis] = sign;
                let z = t.vector(e);
                assert!((z[2] - 1.0).abs() < 1e-15, "{up} {rz}: {z:?}");
                let det = r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1])
                    - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
                    + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0]);
                assert!((det - 1.0).abs() < 1e-15);
                let p = [1.0, 2.0, 3.0];
                let back = t.point_to_part(t.point(p));
                assert!((0..3).all(|i| (back[i] - p[i]).abs() < 1e-12));
            }
        }
        assert!(orientation_rotation("+W", 0).is_err());
        assert!(orientation_rotation("+Z", 45).is_err());
    }
}
