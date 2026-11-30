//! `generate` spec (JSON). The format is documented in crates/topopt/SPEC.md.
//! All lengths are millimetres in the part (service) frame; forces in N,
//! moments in N*m.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Union of these boxes is the design space. May be empty when
    /// `mesh_design_space` provides one.
    #[serde(default)]
    pub design_space: Vec<NamedBox>,
    /// Preserved bodies: solid in the output, carry every load and support.
    #[serde(default)]
    pub preserve: Vec<NamedBox>,
    /// Keep-out bodies: void in the output. In box-domain specs an obstacle
    /// also cuts preserve boxes (a hole through a preserved pad).
    #[serde(default)]
    pub obstacles: Vec<NamedBox>,
    /// Named selectors (boxes; a zero-thickness box is a plane patch).
    pub regions: BTreeMap<String, Region>,
    pub load_cases: Vec<LoadCase>,
    #[serde(default)]
    pub material: MaterialSpec,
    #[serde(default)]
    pub orientation: Orientation,
    pub voxel_mm: f64,
    /// Smallest intended member size; drives the default filter radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_feature_mm: Option<f64>,
    /// Overrides the default max(1.5 h, 0.8 mm, min_feature_mm / 2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter_radius_mm: Option<f64>,
    /// Target mean physical density over Design cells.
    pub volume_fraction: f64,
    /// Obstacle growth for the Obstacle class; default h + filter radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obstacle_dilation_mm: Option<f64>,
    /// Pad each grid axis to a multiple of this (multigrid readiness); default 4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_multiple: Option<usize>,
    #[serde(default)]
    pub optimizer: OptimizerParams,
    /// Linear solver: "jacobi", "gmg" or "auto" (default; GMG from
    /// `solver::AUTO_GMG_MIN_CELLS` cells). The CLI `--solver` overrides it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solver: Option<crate::solver::SolverKind>,
    #[serde(default)]
    pub printer: Printer,
    /// Mesh bodies (STL or 3MF), part frame, mm, paths relative to the spec.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mesh_design_space: Vec<MeshBody>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mesh_preserve: Vec<MeshBody>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mesh_obstacles: Vec<MeshBody>,
    /// Default: `exact` if any mesh body exists, else `voxel`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<OutputMode>,
    /// Interface deviation limit; default [`DEFAULT_CHORD_MM`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chord_mm: Option<f64>,
    /// Regions whose faces must survive exposed. Every load and support
    /// region is one automatically.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interfaces: Vec<String>,
    /// Output triangle budget; default [`DEFAULT_MAX_TRIANGLES`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_triangles: Option<usize>,
    /// Taubin passes on the extracted surface; default [`DEFAULT_SMOOTH_PASSES`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smooth_passes: Option<usize>,
    /// Gaussian sigma (mm) applied to the density field before the surface is
    /// extracted; default [`DEFAULT_FIELD_SMOOTH_VOXELS`] times `voxel_mm`. Removes the 1-voxel
    /// terraces on gently sloped walls, which mesh smoothing cannot reach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field_smooth_mm: Option<f64>,
    /// How far past each open end of a hole wall the bore stays clear of
    /// optimized material; default [`DEFAULT_HOLE_ACCESS_MM`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_access_mm: Option<f64>,
    /// Alternative support sets for the strength reanalysis (M3), for example
    /// a bolt clamp next to the bonded face the optimizer uses. The optimizer
    /// ignores them; the strength check runs every case on the case supports
    /// and on each variant, and the worst result governs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub support_variants: Vec<SupportVariant>,
    /// Strength check and auto-strengthen settings (M3); see SPEC.md.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength: Option<StrengthSpec>,
}

/// `strength`: target safety factor (default the material's), whether a part
/// below it is strengthened and rerun (default true for exact output, false
/// for voxel output), and how many reruns at most (default 3).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrengthSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_sf: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_strengthen: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_attempts: Option<usize>,
}

/// A named support set used only by the strength reanalysis.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupportVariant {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub supports: Vec<Support>,
}

pub const DEFAULT_CHORD_MM: f64 = 0.005;
pub const DEFAULT_HOLE_ACCESS_MM: f64 = 10.0;
pub const DEFAULT_MAX_TRIANGLES: usize = 300_000;
pub const DEFAULT_SMOOTH_PASSES: usize = 10;
/// Default field smoothing in voxels: 1.5 voxels removes 1-voxel terraces on
/// walls sloped down to about 1 in 5 (tested on the NEMA 17 mount); it also
/// removes skins under about 2 voxels thick.
pub const DEFAULT_FIELD_SMOOTH_VOXELS: f64 = 1.5;

/// `file` is STL (binary or ASCII) or 3MF, relative to the spec file's
/// directory. `object_id` selects a 3MF object and is required when it holds
/// several.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshBody {
    pub name: String,
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_id: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputMode {
    Voxel,
    Exact,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedBox {
    pub name: String,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

/// A named selector. The variant is decided by the keys: `plane`, `cylinder`,
/// otherwise the M1 box form `{min, max, tolerance_mm?}`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Region {
    Box(BoxRegion),
    Plane(PlaneRegion),
    Cylinder(CylinderRegion),
}

impl<'de> Deserialize<'de> for Region {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let v = serde_json::Value::deserialize(d)?;
        let key = |k: &str| v.get(k).is_some();
        let parsed = if key("plane") {
            serde_json::from_value(v).map(Region::Plane)
        } else if key("cylinder") {
            serde_json::from_value(v).map(Region::Cylinder)
        } else {
            serde_json::from_value(v).map(Region::Box)
        };
        parsed.map_err(D::Error::custom)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoxRegion {
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// Node capture tolerance for supports; default h/2 (h in exact mode on a
    /// plane patch).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance_mm: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaneDef {
    pub point: [f64; 3],
    pub normal: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaneRegion {
    pub plane: PlaneDef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<Bounds>,
    /// Limit the match to this preserve body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// Support node capture distance; default h.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance_mm: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CylinderDef {
    pub point: [f64; 3],
    pub axis: [f64; 3],
    pub radius_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CylinderRegion {
    pub cylinder: CylinderDef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<Bounds>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance_mm: Option<f64>,
}

impl Region {
    pub fn tolerance_mm(&self) -> Option<f64> {
        match self {
            Region::Box(r) => r.tolerance_mm,
            Region::Plane(r) => r.tolerance_mm,
            Region::Cylinder(r) => r.tolerance_mm,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoadCase {
    pub name: String,
    #[serde(default = "one")]
    pub weight: f64,
    pub loads: Vec<Load>,
    pub supports: Vec<Support>,
}

fn one() -> f64 {
    1.0
}

/// Box path: exactly one of `force_n` (uniform traction with this resultant)
/// or `moment_nm` (pure twist about the patch normal through its centroid).
/// Mesh path: `force_n`, `moment_nm` or both, and `at_mm` with a force: the
/// patch carries the force plus the moment `(at - centroid) x F` (and any
/// `moment_nm`) through a rigid-patch distribution (see `bc::rigid_patch_forces`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Load {
    pub region: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force_n: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moment_nm: Option<[f64; 3]>,
    /// Point the force acts through (part frame, mm); mesh path only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_mm: Option<[f64; 3]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Support {
    pub region: String,
    /// Subset of "xyz" in the part frame (rotated with the part).
    #[serde(default = "xyz")]
    pub dofs: String,
}

fn xyz() -> String {
    "xyz".into()
}

/// `material`: exactly one of `preset` (a built-in id), `datasheet` (values
/// from a filament datasheet, see [`crate::material::from_datasheet`]) or
/// `file` (a preset JSON such as `material-tune-beam` writes, relative to the
/// spec), plus an optional safety factor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub datasheet: Option<crate::material::Datasheet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety_factor: Option<f64>,
}

impl Default for MaterialSpec {
    fn default() -> Self {
        Self {
            preset: Some(crate::material::PLA_NOMINAL_V1.into()),
            datasheet: None,
            file: None,
            safety_factor: None,
        }
    }
}

/// `up` names the part axis that points along printer +Z ("+X", "-X", "+Y",
/// "-Y", "+Z", "-Z"); the part is then turned `rotate_z_deg` (0, 90, 180, 270)
/// about printer Z.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Orientation {
    pub up: String,
    #[serde(default)]
    pub rotate_z_deg: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rationale: Option<String>,
}

impl Default for Orientation {
    fn default() -> Self {
        Self {
            up: "+Z".into(),
            rotate_z_deg: 0,
            rationale: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Printer {
    pub name: String,
    pub bed_mm: [f64; 2],
    pub height_mm: f64,
    pub margin_mm: f64,
    pub nozzle_mm: f64,
}

impl Default for Printer {
    fn default() -> Self {
        Self {
            name: "Creality Ender-3 S1".into(),
            bed_mm: [220.0, 220.0],
            height_mm: 270.0,
            margin_mm: 5.0,
            nozzle_mm: 0.4,
        }
    }
}

impl Printer {
    /// Usable extent: bed minus the margin on each side, height minus margin.
    pub fn usable_extent_mm(&self) -> [f64; 3] {
        [
            self.bed_mm[0] - 2.0 * self.margin_mm,
            self.bed_mm[1] - 2.0 * self.margin_mm,
            self.height_mm - 2.0 * self.margin_mm,
        ]
    }
    pub fn bed_center_mm(&self) -> [f64; 2] {
        [0.5 * self.bed_mm[0], 0.5 * self.bed_mm[1]]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct OptimizerParams {
    pub penal: f64,
    /// Emin / E0.
    pub emin: f64,
    pub move_limit: f64,
    /// Per-cell adaptive move limits: shrink x0.7 when a cell's step reverses
    /// direction, grow x1.2 (up to move_limit) otherwise; reset when beta
    /// changes. Suppresses the period-2 OC oscillation under projection.
    pub adaptive_move: bool,
    pub min_move: f64,
    pub eta: f64,
    pub beta_start: f64,
    pub beta_max: f64,
    /// Double beta after this many iterations at one beta (or earlier when
    /// the design has settled, see `change_tol`).
    pub beta_interval: usize,
    pub max_iterations: usize,
    /// The design has settled when max |dx| < change_tol, or when, over each
    /// of the last `objective_window` iterations at the current beta, max
    /// |d rho_phys| < change_tol and the objective range is within
    /// `objective_tol` (relative).
    pub change_tol: f64,
    pub objective_tol: f64,
    /// 0 disables the stagnation test.
    pub objective_window: usize,
    /// OC bisection stops when |volume - target| <= this.
    pub oc_volume_tol: f64,
    /// Minimum iterations at beta_max before convergence is accepted.
    pub min_iterations_at_beta_max: usize,
    /// PCG relative tolerance while beta < 8.
    pub rtol_early: f64,
    /// PCG relative tolerance once beta >= 8.
    pub rtol_late: f64,
    /// Tolerance of the final evaluation solve.
    pub rtol_final: f64,
    pub max_pcg_iterations: usize,
    /// Divide each case compliance by its value on the initial design.
    pub normalize_cases: bool,
    pub checkpoint_every: usize,
    /// Physical density threshold for the extracted voxel part.
    pub threshold: f64,
    /// Langelaar layer-wise overhang filter (M5). Absent or disabled: off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overhang_filter: Option<OverhangFilter>,
}

/// `optimizer.overhang_filter`: print only material that is supported from
/// below within `angle_deg` of horizontal (see `am_filter`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct OverhangFilter {
    pub enabled: bool,
    /// Shallowest self-supporting wall, degrees from horizontal, in (0, 45].
    pub angle_deg: f64,
}

impl Default for OverhangFilter {
    fn default() -> Self {
        Self {
            enabled: false,
            angle_deg: 45.0,
        }
    }
}

impl OptimizerParams {
    /// The overhang angle when the filter is on.
    pub fn overhang_angle(&self) -> Option<f64> {
        self.overhang_filter
            .as_ref()
            .filter(|f| f.enabled)
            .map(|f| f.angle_deg)
    }
}

impl Default for OptimizerParams {
    fn default() -> Self {
        Self {
            penal: 3.0,
            emin: 1e-6,
            move_limit: 0.2,
            adaptive_move: true,
            min_move: 0.001,
            eta: 0.5,
            beta_start: 1.0,
            beta_max: 16.0,
            beta_interval: 40,
            max_iterations: 300,
            change_tol: 0.01,
            objective_tol: 1e-5,
            objective_window: 10,
            oc_volume_tol: 1e-6,
            min_iterations_at_beta_max: 5,
            rtol_early: 1e-2,
            rtol_late: 1e-3,
            rtol_final: 1e-5,
            max_pcg_iterations: 20_000,
            normalize_cases: true,
            checkpoint_every: 10,
            threshold: 0.5,
            overhang_filter: None,
        }
    }
}

impl Spec {
    pub fn from_json(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|e| format!("SPEC_PARSE: {e}"))
    }

    pub fn has_mesh_bodies(&self) -> bool {
        !(self.mesh_design_space.is_empty()
            && self.mesh_preserve.is_empty()
            && self.mesh_obstacles.is_empty())
    }

    pub fn output_mode(&self) -> OutputMode {
        self.output.unwrap_or(if self.has_mesh_bodies() {
            OutputMode::Exact
        } else {
            OutputMode::Voxel
        })
    }

    /// Bodies go through the mesh pipeline (intake, scanline classification,
    /// surface patches) rather than the M1 box path.
    pub fn uses_mesh_pipeline(&self) -> bool {
        self.has_mesh_bodies() || self.output_mode() == OutputMode::Exact
    }
}
