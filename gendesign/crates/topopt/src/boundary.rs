//! Supports and loads resolved on a grid, for both geometry paths (M3).
//!
//! [`BoundaryModel`] keeps what is needed to apply a spec's boundary
//! conditions to any grid in the printer frame: the optimizer grid at setup,
//! and the re-voxelized part of the strength reanalysis (which may use h/2 and
//! its own classes). Supports resolve to [`SupportSet`]s, one for the case
//! supports and one per `support_variants` entry; each case's loads then
//! deposit with that set's fixed mask, so a load reaching a fixed DOF is
//! absorbed (and recorded in [`CaseRhs::absorbed`]) per set.
use crate::bc::{self, LoadReport, NodeMasks, PatchLoad, SupportReport};
use crate::classify::Aabb;
use crate::grid::{CellClass, StructuredGrid};
use crate::problem::{self, CaseRhs, Transform};
use crate::selector::{PatchGeometry, SurfacePatch};
use crate::spec::{LoadCase, Region, Spec, Support, SupportVariant};
use serde::Serialize;
use std::collections::BTreeMap;

/// Name of the support set made of the load cases' own supports.
pub const CASE_SUPPORTS: &str = "case";

/// The geometry the selectors resolve against, printer frame.
#[derive(Clone, Debug)]
pub enum BoundaryGeometry {
    /// M1 box path: loads are sampled on plane boxes and dropped inside an
    /// obstacle or off every preserve box.
    Boxes {
        obstacles: Vec<Aabb>,
        preserve: Vec<Aabb>,
    },
    /// Mesh path: every surface region's patch (volumetric boxes have none).
    Patches(BTreeMap<String, SurfacePatch>),
}

#[derive(Clone, Debug)]
pub struct BoundaryModel {
    pub transform: Transform,
    pub regions: BTreeMap<String, Region>,
    pub load_cases: Vec<LoadCase>,
    pub variants: Vec<SupportVariant>,
    pub geometry: BoundaryGeometry,
}

/// A hole wall (or boss) support: what bolt bearing needs.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct CylinderSupport {
    /// Printer frame.
    pub point_mm: [f64; 3],
    pub axis: [f64; 3],
    pub radius_mm: f64,
    /// Extent of the patch along the axis (the bearing length t).
    pub length_mm: f64,
}

/// One support entry resolved on a grid.
#[derive(Clone, Debug)]
pub struct SupportPatch {
    pub region: String,
    /// Fixed printer axes, in the order given.
    pub axes: Vec<usize>,
    /// Fixed nodes, ascending.
    pub nodes: Vec<usize>,
    /// Set when the region is a cylinder selector.
    pub cylinder: Option<CylinderSupport>,
}

/// A support set resolved on a grid. `dofs` is the union of the patches'
/// fixed DOFs, sorted and deduplicated; inactive nodes are not included.
#[derive(Clone, Debug)]
pub struct SupportSet {
    /// [`CASE_SUPPORTS`] or the variant name.
    pub name: String,
    pub patches: Vec<SupportPatch>,
    pub dofs: Vec<usize>,
}

impl SupportSet {
    /// `base` (the inactive-node mask) with this set's DOFs fixed.
    pub fn fixed_mask(&self, base: &[bool]) -> Vec<bool> {
        let mut fixed = base.to_vec();
        for &d in &self.dofs {
            fixed[d] = true;
        }
        fixed
    }
}

/// A variant's support reports for `spec.resolved.json`.
#[derive(Clone, Debug, Serialize)]
pub struct VariantReport {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub fixed_dofs: usize,
    pub supports: Vec<SupportReport>,
}

/// One support set with its fixed mask and load cases, on one grid.
#[derive(Clone, Debug)]
pub struct ResolvedSet {
    pub supports: SupportSet,
    /// Inactive nodes and this set's supports.
    pub fixed: Vec<bool>,
    pub cases: Vec<CaseRhs>,
    pub loads: Vec<LoadReport>,
    pub warnings: Vec<String>,
}

/// Everything the strength reanalysis needs on its own grid.
pub struct Resolved {
    pub masks: NodeMasks,
    /// DOFs of inactive nodes (no Design or Preserve cell).
    pub inactive: Vec<bool>,
    pub inactive_nodes: usize,
    /// The case supports first, then each variant in spec order.
    pub sets: Vec<ResolvedSet>,
}

impl BoundaryModel {
    pub fn new(spec: &Spec, transform: &Transform, geometry: BoundaryGeometry) -> Self {
        Self {
            transform: transform.clone(),
            regions: spec.regions.clone(),
            load_cases: spec.load_cases.clone(),
            variants: spec.support_variants.clone(),
            geometry,
        }
    }

    fn region(&self, name: &str) -> Result<&Region, String> {
        self.regions
            .get(name)
            .ok_or_else(|| format!("SPEC_REGION_UNKNOWN: {name}"))
    }

    /// Resolve one support list. `label` names the case or variant in errors.
    fn resolve_supports(
        &self,
        grid: &StructuredGrid,
        masks: &NodeMasks,
        label: &str,
        supports: &[Support],
        warnings: &mut Vec<String>,
    ) -> Result<(Vec<SupportPatch>, Vec<SupportReport>), String> {
        let h = grid.h_mm;
        let mut patches = Vec::new();
        let mut reports = Vec::new();
        for s in supports {
            let r = self.region(&s.region)?;
            let (nodes, cylinder, surface) = match &self.geometry {
                BoundaryGeometry::Boxes { .. } => {
                    let Region::Box(b) = r else {
                        return Err(format!(
                            "SPEC_REGION_NEEDS_MESH_PIPELINE: {}: plane and cylinder selectors \
                             need mesh bodies or \"output\": \"exact\"",
                            s.region
                        ));
                    };
                    let rb = self.transform.aabb(b.min, b.max);
                    let tol = b.tolerance_mm.unwrap_or(0.5 * h);
                    (bc::select_support_nodes(grid, masks, &rb, tol), None, true)
                }
                BoundaryGeometry::Patches(patches) => {
                    let tol = support_tolerance(r, h);
                    match (patches.get(s.region.as_str()), r) {
                        (Some(p), _) => (
                            bc::select_patch_support_nodes(grid, masks, &p.mesh, tol),
                            cylinder_support(p),
                            true,
                        ),
                        (None, Region::Box(b)) => {
                            let rb = self.transform.aabb(b.min, b.max);
                            (bc::select_support_nodes(grid, masks, &rb, tol), None, false)
                        }
                        (None, _) => (Vec::new(), None, true),
                    }
                }
            };
            if nodes.is_empty() {
                return Err(format!(
                    "SUPPORT_REGION_EMPTY [{label}/{}]: no node of a preserve cell selected",
                    s.region
                ));
            }
            let axes = problem::printer_axes(&self.transform, &s.dofs)?;
            reports.push(SupportReport {
                case: label.into(),
                region: s.region.clone(),
                dofs: axes.iter().map(|&a| ['x', 'y', 'z'][a]).collect(),
                nodes: nodes.len(),
            });
            if !surface {
                warnings.push(format!(
                    "SUPPORT_NOT_A_SURFACE [{label}/{}]: a volumetric box fixes nodes but names no \
                     faces, so it is not checked as an interface",
                    s.region
                ));
            }
            patches.push(SupportPatch {
                region: s.region.clone(),
                axes,
                nodes,
                cylinder,
            });
        }
        Ok((patches, reports))
    }

    /// The case supports: every case must give the same set (one operator).
    /// Returns the set, a report per case and support, and warnings.
    pub fn case_supports(
        &self,
        grid: &StructuredGrid,
        masks: &NodeMasks,
        warnings: &mut Vec<String>,
    ) -> Result<(SupportSet, Vec<SupportReport>), String> {
        let mut reports = Vec::new();
        let mut first: Option<(Vec<SupportPatch>, Vec<usize>)> = None;
        for case in &self.load_cases {
            if case.supports.is_empty() {
                return Err(format!("SPEC_CASE_WITHOUT_SUPPORT: {}", case.name));
            }
            if !(case.weight.is_finite() && case.weight >= 0.0) {
                return Err(format!("SPEC_CASE_WEIGHT_INVALID: {}", case.name));
            }
            let (patches, r) =
                self.resolve_supports(grid, masks, &case.name, &case.supports, warnings)?;
            reports.extend(r);
            let dofs = union_dofs(&patches);
            match &first {
                None => first = Some((patches, dofs)),
                Some((_, prev)) if *prev != dofs => {
                    return Err(
                        "SPEC_SUPPORTS_DIFFER_BETWEEN_CASES: M1 needs one support set".into(),
                    );
                }
                _ => {}
            }
        }
        let (patches, dofs) = first.unwrap_or_default();
        Ok((
            SupportSet {
                name: CASE_SUPPORTS.into(),
                patches,
                dofs,
            },
            reports,
        ))
    }

    fn variant_set(
        &self,
        v: &SupportVariant,
        grid: &StructuredGrid,
        masks: &NodeMasks,
        warnings: &mut Vec<String>,
    ) -> Result<(SupportSet, VariantReport), String> {
        let (patches, supports) =
            self.resolve_supports(grid, masks, &v.name, &v.supports, warnings)?;
        let dofs = union_dofs(&patches);
        let report = VariantReport {
            name: v.name.clone(),
            description: v.description.clone(),
            fixed_dofs: dofs.len(),
            supports,
        };
        Ok((
            SupportSet {
                name: v.name.clone(),
                patches,
                dofs,
            },
            report,
        ))
    }

    /// Each support variant, in spec order.
    pub fn variant_supports(
        &self,
        grid: &StructuredGrid,
        masks: &NodeMasks,
        warnings: &mut Vec<String>,
    ) -> Result<Vec<(SupportSet, VariantReport)>, String> {
        self.variants
            .iter()
            .map(|v| self.variant_set(v, grid, masks, warnings))
            .collect()
    }

    /// Every case's right-hand side for the fixed mask `fixed`; load reaching a
    /// fixed DOF is absorbed (warned and kept in `absorbed`).
    pub fn cases(
        &self,
        grid: &StructuredGrid,
        masks: &NodeMasks,
        fixed: &[bool],
        warnings: &mut Vec<String>,
    ) -> Result<(Vec<CaseRhs>, Vec<LoadReport>), String> {
        let mut cases = Vec::new();
        let mut load_reports = Vec::new();
        for case in &self.load_cases {
            if case.loads.is_empty() {
                return Err(format!("SPEC_CASE_WITHOUT_LOAD: {}", case.name));
            }
            let mut rhs = vec![0.0; grid.dofs()];
            for l in &case.loads {
                let r = self.region(&l.region)?;
                let deposit = match &self.geometry {
                    BoundaryGeometry::Boxes {
                        obstacles,
                        preserve,
                    } => {
                        let Region::Box(r) = r else {
                            return Err(format!(
                                "SPEC_REGION_NEEDS_MESH_PIPELINE: {}: plane and cylinder \
                                 selectors need mesh bodies or \"output\": \"exact\"",
                                l.region
                            ));
                        };
                        if l.at_mm.is_some() {
                            return Err(format!(
                                "LOAD_AT_NEEDS_MESH_PIPELINE [{}/{}]: at_mm needs mesh bodies or \
                                 \"output\": \"exact\"",
                                case.name, l.region
                            ));
                        }
                        let rb = self.transform.aabb(r.min, r.max);
                        let deposit = bc::deposit_load(
                            grid,
                            masks,
                            &rb,
                            obstacles,
                            preserve,
                            l.force_n.map(|f| self.transform.vector(f)),
                            l.moment_nm.map(|m| self.transform.vector(m)),
                            &case.name,
                            &l.region,
                        )?;
                        if deposit.report.dropped_off_preserve > 0 {
                            warnings.push(format!(
                                "LOAD_PATCH_PARTLY_OFF_PRESERVE [{}/{}]: {} of {} sample points \
                                 dropped",
                                case.name,
                                l.region,
                                deposit.report.dropped_off_preserve,
                                deposit.report.dropped_off_preserve
                                    + deposit.report.dropped_in_obstacle
                                    + deposit.report.sample_points
                            ));
                        }
                        deposit
                    }
                    BoundaryGeometry::Patches(patches) => {
                        let patch = patches.get(l.region.as_str()).ok_or_else(|| {
                            format!(
                                "LOAD_REGION_NOT_A_PLANE_PATCH [{}/{}]: a volumetric box has no \
                                 faces to load",
                                case.name, l.region
                            )
                        })?;
                        let deposit = bc::deposit_patch_load(
                            grid,
                            masks,
                            &PatchLoad {
                                mesh: &patch.mesh,
                                axis: patch.geometry.axis(),
                                force_n: l.force_n.map(|f| self.transform.vector(f)),
                                moment_nm: l.moment_nm.map(|m| self.transform.vector(m)),
                                at_mm: l.at_mm.map(|p| self.transform.point(p)),
                                case: &case.name,
                                region: &l.region,
                            },
                        )?;
                        if deposit.report.relocated_points > 0 {
                            warnings.push(format!(
                                "LOAD_POINTS_RELOCATED [{}/{}]: {} of {} sample points had no \
                                 active corner and went to the nearest active cell",
                                case.name,
                                l.region,
                                deposit.report.relocated_points,
                                deposit.report.sample_points
                            ));
                        }
                        deposit
                    }
                };
                for (n, f) in &deposit.nodal {
                    for d in 0..3 {
                        rhs[3 * n + d] += f[d];
                    }
                }
                load_reports.push(deposit.report);
            }
            let absorbed = problem::absorb_fixed(&mut rhs, fixed, &case.name, warnings);
            cases.push(CaseRhs {
                name: case.name.clone(),
                weight: case.weight,
                rhs,
                absorbed,
            });
        }
        Ok((cases, load_reports))
    }

    /// Resolve every support set and its load cases on `grid` with `classes`
    /// (for the strength reanalysis on a re-voxelized part).
    pub fn resolve(
        &self,
        grid: &StructuredGrid,
        classes: &[CellClass],
    ) -> Result<Resolved, String> {
        let masks = bc::node_masks(grid, classes);
        let (inactive, inactive_nodes) = problem::inactive_dofs(grid, &masks);
        let mut warnings = Vec::new();
        let (case_set, _) = self.case_supports(grid, &masks, &mut warnings)?;
        let mut all = vec![(case_set, warnings)];
        for v in &self.variants {
            let mut warnings = Vec::new();
            let (set, _) = self.variant_set(v, grid, &masks, &mut warnings)?;
            all.push((set, warnings));
        }
        let mut sets = Vec::new();
        for (supports, mut warnings) in all {
            let fixed = supports.fixed_mask(&inactive);
            let (cases, loads) = self.cases(grid, &masks, &fixed, &mut warnings)?;
            sets.push(ResolvedSet {
                supports,
                fixed,
                cases,
                loads,
                warnings,
            });
        }
        Ok(Resolved {
            masks,
            inactive,
            inactive_nodes,
            sets,
        })
    }
}

fn union_dofs(patches: &[SupportPatch]) -> Vec<usize> {
    let mut dofs: Vec<usize> = patches
        .iter()
        .flat_map(|p| {
            p.axes
                .iter()
                .flat_map(move |&a| p.nodes.iter().map(move |&n| 3 * n + a))
        })
        .collect();
    dofs.sort_unstable();
    dofs.dedup();
    dofs
}

/// Default support capture distance on a surface patch: one voxel; a
/// volumetric box keeps the M1 default of h/2.
pub fn support_tolerance(region: &Region, h: f64) -> f64 {
    match region {
        Region::Box(r) if (0..3).all(|a| r.max[a] - r.min[a] > 1e-9) => {
            r.tolerance_mm.unwrap_or(0.5 * h)
        }
        other => other.tolerance_mm().unwrap_or(h),
    }
}

fn cylinder_support(p: &SurfacePatch) -> Option<CylinderSupport> {
    let PatchGeometry::Cylinder {
        point,
        axis,
        radius_mm,
    } = p.geometry
    else {
        return None;
    };
    let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    let a = axis.map(|x| x / len.max(f64::MIN_POSITIVE));
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for q in &p.mesh.positions {
        let t = (0..3).map(|d| (q[d] - point[d]) * a[d]).sum::<f64>();
        lo = lo.min(t);
        hi = hi.max(t);
    }
    Some(CylinderSupport {
        point_mm: point,
        axis: a,
        radius_mm,
        length_mm: if hi >= lo { hi - lo } else { 0.0 },
    })
}

/// Check the variants against the spec before any geometry is resolved.
pub fn validate_variants(spec: &Spec) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for v in &spec.support_variants {
        if v.name.trim().is_empty() {
            return Err("SPEC_SUPPORT_VARIANT_INVALID: empty name".into());
        }
        if v.name == CASE_SUPPORTS {
            return Err(format!(
                "SPEC_SUPPORT_VARIANT_INVALID: \"{CASE_SUPPORTS}\" names the load cases' own \
                 supports"
            ));
        }
        if !seen.insert(v.name.as_str()) {
            return Err(format!(
                "SPEC_SUPPORT_VARIANT_INVALID: duplicate name {}",
                v.name
            ));
        }
        if v.supports.is_empty() {
            return Err(format!(
                "SPEC_SUPPORT_VARIANT_INVALID [{}]: no supports",
                v.name
            ));
        }
        for s in &v.supports {
            if !spec.regions.contains_key(&s.region) {
                return Err(format!(
                    "SPEC_REGION_UNKNOWN: {} (in support variant {})",
                    s.region, v.name
                ));
            }
        }
    }
    Ok(())
}
