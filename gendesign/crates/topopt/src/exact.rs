//! The mesh-pipeline build: bodies from files or boxes, surface patches, the
//! printer-frame placement, scanline classification and patch boundary
//! conditions. [`ExactGeometry`] on the `Problem` is what the output stage
//! (marching tetrahedra, booleans, checks) starts from.
use crate::bc;
use crate::boundary::{BoundaryGeometry, BoundaryModel};
use crate::classify::{self, Aabb};
use crate::classify_mesh::{self, ClassifyTiming, MeshDomain};
use crate::grid::CellClass;
use crate::intake::{self, BodyIntake, BodyRole, OverlapRecord};
use crate::ke;
use crate::problem::{self, PrimitiveReport, Problem, Setup, Transform};
use crate::selector::{self, PatchGeometry, SurfacePatch};
use crate::spec::{self, OutputMode, Spec};
use gendesign_meshops::TriMesh;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

/// One body in the printer frame.
#[derive(Clone, Debug)]
pub struct ExactBody {
    pub name: String,
    pub role: BodyRole,
    pub mesh: TriMesh,
}

/// A face that must survive exposed: a selected patch in the printer frame,
/// with why it is one.
#[derive(Clone, Debug)]
pub struct InterfacePatch {
    pub patch: SurfacePatch,
    pub is_load: bool,
    pub is_support: bool,
    /// Named in the spec's `interfaces`.
    pub is_listed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ExactTiming {
    pub intake_s: f64,
    pub overlap_s: f64,
    pub selectors_s: f64,
    pub classify: ClassifyTiming,
    pub bc_s: f64,
}

/// What the output stage needs. Meshes and patches are in the printer frame
/// before any z shift of the extracted part. The transforms are signed axis
/// permutations plus one translation per axis, so faces that were bit-identical
/// on an axis plane in the part frame still are.
#[derive(Clone, Debug)]
pub struct ExactGeometry {
    pub output: OutputMode,
    pub chord_mm: f64,
    pub max_triangles: usize,
    pub smooth_passes: usize,
    pub field_smooth_mm: f64,
    /// How far the density field is carried into Obstacle and Outside cells
    /// before extraction (obstacle dilation plus two voxels), so the exact
    /// booleans, not the voxel boundary, shape the faces there.
    pub void_extension_mm: f64,
    pub hole_access_mm: f64,
    pub transform: Transform,
    pub design: Vec<ExactBody>,
    pub preserve: Vec<ExactBody>,
    pub obstacles: Vec<ExactBody>,
    /// Ascending region name.
    pub interfaces: Vec<InterfacePatch>,
    /// Not deterministic, so it is not in `spec.resolved.json`.
    pub timing: ExactTiming,
}

#[derive(Clone, Debug, Serialize)]
pub struct PatchReport {
    pub region: String,
    pub geometry: PatchGeometry,
    pub area_mm2: f64,
    pub centroid_mm: [f64; 3],
    pub triangles: usize,
    pub clipped: bool,
    pub bodies: Vec<String>,
    pub is_load: bool,
    pub is_support: bool,
    pub is_listed: bool,
}

/// The mesh-pipeline record in `spec.resolved.json`.
#[derive(Clone, Debug, Serialize)]
pub struct ExactReport {
    pub output: OutputMode,
    pub chord_mm: f64,
    pub max_triangles: usize,
    pub smooth_passes: usize,
    pub field_smooth_mm: f64,
    pub hole_access_mm: f64,
    pub bodies: Vec<BodyIntake>,
    pub preserve_obstacle_overlaps: Vec<OverlapRecord>,
    /// Printer frame.
    pub interfaces: Vec<PatchReport>,
}

pub fn build(spec: &Spec, base_dir: &Path) -> Result<(Problem, Setup), String> {
    let mut warnings = Vec::new();
    let material = problem::validate_common(spec, base_dir, &mut warnings)?;
    let h = spec.voxel_mm;
    let chord_mm = spec.chord_mm.unwrap_or(spec::DEFAULT_CHORD_MM);
    if !(chord_mm.is_finite() && chord_mm > 0.0) {
        return Err(format!("SPEC_CHORD_INVALID: {chord_mm}"));
    }
    let hole_access_mm = spec.hole_access_mm.unwrap_or(spec::DEFAULT_HOLE_ACCESS_MM);
    if !(hole_access_mm.is_finite() && hole_access_mm >= 0.0) {
        return Err(format!("SPEC_HOLE_ACCESS_INVALID: {hole_access_mm}"));
    }
    let max_triangles = spec.max_triangles.unwrap_or(spec::DEFAULT_MAX_TRIANGLES);
    if max_triangles == 0 {
        return Err("SPEC_MAX_TRIANGLES_INVALID: 0".into());
    }
    let smooth_passes = spec.smooth_passes.unwrap_or(spec::DEFAULT_SMOOTH_PASSES);
    let field_smooth_mm = spec
        .field_smooth_mm
        .unwrap_or(spec::DEFAULT_FIELD_SMOOTH_VOXELS * h);
    if !(field_smooth_mm.is_finite() && field_smooth_mm >= 0.0) {
        return Err(format!("SPEC_FIELD_SMOOTH_INVALID: {field_smooth_mm}"));
    }
    let output = spec.output_mode();

    // Intake, part frame.
    let t = Instant::now();
    let bodies = intake::load_bodies(spec, base_dir, &mut warnings)?;
    let intake_s = t.elapsed().as_secs_f64();
    let t = Instant::now();
    let overlaps = intake::check_preserve_obstacle(&bodies)?;
    let overlap_s = t.elapsed().as_secs_f64();

    // Selectors, part frame. Every surface region must match, used or not.
    let t = Instant::now();
    let mut part_patches: BTreeMap<&str, SurfacePatch> = BTreeMap::new();
    for (name, region) in &spec.regions {
        if let Some(p) = selector::resolve(name, region, &bodies, chord_mm)? {
            part_patches.insert(name, p);
        }
    }
    for name in &spec.interfaces {
        if !spec.regions.contains_key(name) {
            return Err(format!("SPEC_REGION_UNKNOWN: {name} (in interfaces)"));
        }
        if !part_patches.contains_key(name.as_str()) {
            return Err(format!(
                "INTERFACE_NOT_A_SURFACE [{name}]: a volumetric box selects no faces"
            ));
        }
    }
    let selectors_s = t.elapsed().as_secs_f64();

    // Orientation and placement, from the real vertices.
    let rotation =
        problem::orientation_rotation(&spec.orientation.up, spec.orientation.rotate_z_deg)?;
    let rot_only = Transform {
        rotation,
        translation_mm: [0.0; 3],
    };
    let mut hull: Option<Aabb> = None;
    for b in bodies.iter().filter(|b| b.role != BodyRole::Obstacle) {
        for p in &b.mesh.positions {
            let q = rot_only.point(*p);
            let r = Aabb { min: q, max: q };
            hull = Some(hull.map_or(r, |hh| hh.union(&r)));
        }
    }
    let hull = hull.ok_or("SPEC_NO_DESIGN_SPACE")?;
    let (transform, oriented_extent_mm) = problem::place_on_bed(rotation, &hull, &spec.printer)?;
    let usable = spec.printer.usable_extent_mm();
    let rotated = |role: BodyRole| -> Vec<ExactBody> {
        bodies
            .iter()
            .filter(|b| b.role == role)
            .map(|b| {
                let mut mesh = b.mesh.clone();
                for p in &mut mesh.positions {
                    *p = transform.point(*p);
                }
                ExactBody {
                    name: b.name.clone(),
                    role,
                    mesh,
                }
            })
            .collect()
    };
    let design = rotated(BodyRole::Design);
    let preserve = rotated(BodyRole::Preserve);
    let obstacles = rotated(BodyRole::Obstacle);
    if design.is_empty() {
        return Err("SPEC_NO_DESIGN_SPACE".into());
    }

    let (min_feature_mm, filter_radius_mm, obstacle_dilation_mm) =
        problem::resolve_radii(spec, &mut warnings)?;
    let grid_multiple = spec.grid_multiple.unwrap_or(4).max(1);
    let grid = problem::hull_grid(&hull, &transform, oriented_extent_mm, h, grid_multiple)?;

    // Classification.
    let design_refs: Vec<&TriMesh> = design.iter().map(|b| &b.mesh).collect();
    let preserve_refs: Vec<&TriMesh> = preserve.iter().map(|b| &b.mesh).collect();
    let obstacle_refs: Vec<&TriMesh> = obstacles.iter().map(|b| &b.mesh).collect();
    let classified = classify_mesh::classify(
        &grid,
        &MeshDomain {
            design: &design_refs,
            preserve: &preserve_refs,
            obstacles: &obstacle_refs,
            dilation_mm: obstacle_dilation_mm,
        },
    )?;
    let classes = classified.classes;
    let dilation_removed_cells = classified.dilation_removed_cells;
    let counts = classify::counts(&classes);
    problem::dilation_warning(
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
    for (list, class) in [
        (&design, CellClass::Design),
        (&preserve, CellClass::Preserve),
        (&obstacles, CellClass::Obstacle),
    ] {
        for b in list {
            let (lo, hi) = b.mesh.bbox().unwrap_or(([0.0; 3], [0.0; 3]));
            let box_mm = Aabb { min: lo, max: hi };
            primitives.push(PrimitiveReport {
                role: b.role.as_str(),
                name: b.name.clone(),
                box_mm,
                voxelized_mm: classify::voxelized_extent(&grid, &classes, &box_mm, class),
            });
        }
    }

    // Boundary conditions, printer frame.
    let t = Instant::now();
    let printer_patches: BTreeMap<&str, SurfacePatch> = part_patches
        .iter()
        .map(|(k, p)| (*k, p.transformed(&transform)))
        .collect();
    let masks = bc::node_masks(&grid, &classes);
    let (inactive, inactive_nodes) = problem::inactive_dofs(&grid, &masks);
    let boundary = BoundaryModel::new(
        spec,
        &transform,
        BoundaryGeometry::Patches(
            printer_patches
                .iter()
                .map(|(k, p)| ((*k).to_string(), p.clone()))
                .collect(),
        ),
    );
    let (supports, support_reports) = boundary.case_supports(&grid, &masks, &mut warnings)?;
    let variants = boundary.variant_supports(&grid, &masks, &mut warnings)?;
    let fixed = supports.fixed_mask(&inactive);
    let fixed_dofs = fixed.iter().filter(|f| **f).count();
    let (cases, load_reports) = boundary.cases(&grid, &masks, &fixed, &mut warnings)?;
    let bc_s = t.elapsed().as_secs_f64();

    // Interfaces: loads, supports and the listed regions.
    let is_load = |n: &str| {
        spec.load_cases
            .iter()
            .any(|c| c.loads.iter().any(|l| l.region == n))
    };
    let is_support = |n: &str| {
        spec.load_cases
            .iter()
            .any(|c| c.supports.iter().any(|s| s.region == n))
            || spec
                .support_variants
                .iter()
                .any(|v| v.supports.iter().any(|s| s.region == n))
    };
    let interfaces: Vec<InterfacePatch> = printer_patches
        .iter()
        .filter_map(|(name, p)| {
            let (load, support, listed) = (
                is_load(name),
                is_support(name),
                spec.interfaces.iter().any(|i| i == name),
            );
            (load || support || listed).then(|| InterfacePatch {
                patch: p.clone(),
                is_load: load,
                is_support: support,
                is_listed: listed,
            })
        })
        .collect();

    let (initial_x, collar_cells) =
        problem::initial_design(&grid, &classes, filter_radius_mm, spec.volume_fraction);
    let c = material.stiffness()?;
    let ke0 = ke::hex8_cube(h * 1e-3, &c);
    let report = ExactReport {
        output,
        chord_mm,
        max_triangles,
        smooth_passes,
        field_smooth_mm,
        hole_access_mm,
        bodies: bodies.iter().map(|b| b.intake.clone()).collect(),
        preserve_obstacle_overlaps: overlaps,
        interfaces: interfaces
            .iter()
            .map(|i| PatchReport {
                region: i.patch.region.clone(),
                geometry: i.patch.geometry,
                area_mm2: i.patch.area_mm2,
                centroid_mm: i.patch.centroid_mm,
                triangles: i.patch.mesh.triangles.len(),
                clipped: i.patch.clipped,
                bodies: i.patch.bodies.clone(),
                is_load: i.is_load,
                is_support: i.is_support,
                is_listed: i.is_listed,
            })
            .collect(),
    };
    let geometry = ExactGeometry {
        output,
        chord_mm,
        max_triangles,
        smooth_passes,
        field_smooth_mm,
        void_extension_mm: obstacle_dilation_mm + 2.0 * h,
        hole_access_mm,
        transform: transform.clone(),
        design,
        preserve,
        obstacles,
        interfaces,
        timing: ExactTiming {
            intake_s,
            overlap_s,
            selectors_s,
            classify: classified.timing,
            bc_s,
        },
    };
    let setup = Setup {
        spec: spec.clone(),
        material,
        transform,
        grid: grid.clone(),
        filter_radius_mm,
        filter_stencil: problem::filter_stencil(h, filter_radius_mm),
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
        exact: Some(report),
    };
    let problem = Problem {
        grid,
        classes,
        ke0,
        fixed,
        cases,
        filter_radius_mm,
        volume_fraction: spec.volume_fraction,
        params: spec.optimizer.clone(),
        initial_x,
        exact: Some(geometry),
        inactive,
        boundary,
        supports,
        support_variants: variants.into_iter().map(|(s, _)| s).collect(),
    };
    Ok((problem, setup))
}
