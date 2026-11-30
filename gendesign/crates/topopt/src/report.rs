//! report.json structure.
use crate::bc::{LoadReport, SupportReport};
use crate::classify::ClassCounts;
use crate::extract::ExtractReport;
use crate::grid::StructuredGrid;
use gendesign_meshops::MeshCheck;
use serde::Serialize;

pub const FIDELITY: &str = "F0/F1-nominal (not calibrated)";
pub const SOLID_PRINT_ASSUMPTION: &str = crate::material::SOLID_PRINT_ASSUMPTION;

#[derive(Clone, Debug, Serialize)]
pub struct CaseResult {
    pub name: String,
    pub weight: f64,
    pub compliance_j: f64,
    pub max_displacement_mm: f64,
    pub final_pcg_iterations: usize,
    pub final_relative_residual: f64,
    pub mean_pcg_iterations: f64,
    pub max_pcg_iterations: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Timing {
    pub threads: usize,
    pub setup_s: f64,
    pub optimize_s: f64,
    pub extract_s: f64,
    /// Backend updates and solves (sum over iterations and the final solve).
    pub update_s: f64,
    pub solve_s: f64,
    pub total_s: f64,
    pub seconds_per_iteration: f64,
    /// Strength reanalysis, summed over attempts.
    pub strength_s: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct PartReport {
    pub file: String,
    pub written: bool,
    pub mesh: MeshCheck,
    pub fits_build_volume: bool,
    pub within_bed: bool,
    pub on_bed: bool,
    pub extent_mm: [f64; 3],
    pub usable_extent_mm: [f64; 3],
    pub volume_cm3: f64,
    pub mass_g: f64,
    /// Volume / 9 mm^3/s; a crude estimate, slicing is manual.
    pub print_time_estimate_h: f64,
    /// Solid design cells in members thinner than min_feature_mm along some
    /// axis (a screen; min_feature_mm is not enforced).
    pub thin_design_cells: usize,
    pub extraction: ExtractReport,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub name: String,
    pub stage: &'static str,
    pub fidelity: &'static str,
    pub summary: String,
    pub assumptions: Vec<String>,
    pub material: crate::material::MaterialPreset,
    /// The print the material numbers assume (also first in `assumptions`).
    pub material_assumption: &'static str,
    pub orientation_up: String,
    pub orientation_rotate_z_deg: i32,
    pub orientation_rationale: Option<String>,
    /// Backend description (the backend name leads, e.g. "gmg-pcg (...)").
    pub solver: String,
    /// Backend name, e.g. "gmg-pcg".
    pub solver_name: String,
    /// Structured backend details after the run (GMG: levels, Chebyshev
    /// bounds, coarsest shift, recoveries, fallbacks, config; null for
    /// Jacobi-PCG).
    pub solver_info: serde_json::Value,
    /// How the backend was chosen, e.g. "auto (default): 96000 cells >= 6000 -> gmg".
    pub solver_selection: String,
    pub grid: StructuredGrid,
    pub cells: usize,
    pub dofs: usize,
    pub class_counts: ClassCounts,
    pub filter_radius_mm: f64,
    pub obstacle_dilation_mm: f64,
    pub volume_fraction_target: f64,
    pub volume_fraction: f64,
    pub gray_fraction: f64,
    pub nondiscreteness: f64,
    pub objective: f64,
    pub iterations: usize,
    pub converged: bool,
    pub final_beta: f64,
    pub unconverged_solves: usize,
    pub oc_volume_misses: usize,
    pub cases: Vec<CaseResult>,
    pub loads: Vec<LoadReport>,
    pub supports: Vec<SupportReport>,
    /// Reactions K u of the optimizer's final design (SIMP field) on the case
    /// supports, with the equilibrium balance per case.
    pub reactions: Vec<crate::reactions::ReactionReport>,
    pub part: PartReport,
    pub timing: Timing,
    pub warnings: Vec<String>,
    pub not_modelled: Vec<&'static str>,
    /// The exact output stage: steps, checks (a)-(e), and why a part was refused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exact_output: Option<crate::exact_output::ExactOutputReport>,
    /// The strength check (M3): verdict, attempts and the final reanalysis.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strength: Option<StrengthBlock>,
    /// Printability of the last part checked (M3); absent when no part passed
    /// its mesh checks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub printability: Option<crate::printability::PrintabilityReport>,
}

/// One optimization and strength check (attempt 0 is the first run; each
/// later one is an auto-strengthen rerun).
#[derive(Clone, Debug, Serialize)]
pub struct AttemptSummary {
    pub attempt: usize,
    pub volume_fraction_target: f64,
    pub volume_fraction: f64,
    pub iterations: usize,
    pub converged: bool,
    /// The part passed its mesh checks (exact (a)-(e), or the voxel checks).
    pub part_checks_passed: bool,
    pub part_volume_cm3: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sf_achieved: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub governing: Option<crate::strength::Governing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub seconds: f64,
    pub strength_s: f64,
}

/// `report.json` field `strength`.
#[derive(Clone, Debug, Serialize)]
pub struct StrengthBlock {
    /// "pass", "fail", "report_only" or "not_run" (the part failed its mesh
    /// checks, so there was nothing to analyse).
    pub verdict: &'static str,
    /// A failing check stops the part from being written (exact output, or
    /// voxel output with auto_strengthen set true).
    pub gating: bool,
    pub target_sf: f64,
    pub sf_achieved: Option<f64>,
    pub auto_strengthen: bool,
    pub max_attempts: usize,
    pub attempts: Vec<AttemptSummary>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The reanalysis of the last part analysed.
    pub analysis: Option<crate::strength::StrengthReport>,
}

/// `NOT_MODELLED` for a part with exact interfaces.
pub const NOT_MODELLED_EXACT: &[&str] = &[
    "strength check (M3); no safety factor has been verified for this part",
    "service temperature above 40 C (PLA Tg about 55-60 C), creep, bolt preload crushing, buckling",
];

pub const NOT_MODELLED: &[&str] = &[
    "strength check (M3); no safety factor has been verified for this part",
    "exact interfaces: holes and faces are voxel-accurate only (M2 restores CAD geometry by boolean)",
    "service temperature above 40 C (PLA Tg about 55-60 C), creep, bolt preload crushing, buckling",
];
