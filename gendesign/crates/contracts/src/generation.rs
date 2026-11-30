//! Stage 3 generation request (M4): what a host study submits to the service
//! to run density-based topology optimization on its captured bodies.
//!
//! The request mirrors the `generate` spec of `crates/topopt` (see
//! `crates/topopt/SPEC.md`): `gendesign_topopt::generation` maps it to and from
//! a spec, so a host request and a CLI `spec.json` give the same run. Bodies
//! name objects of the revision's captured surface 3MF (or boxes); regions are
//! the spec's geometric selectors. Settings this contract does not model are
//! carried through `settings` under their spec keys.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub const GENERATION_SCHEMA_VERSION: u32 = 1;
/// The backend recorded in submissions and candidates.
pub const GENERATION_BACKEND: &str = "gendesign-topopt-v1";
/// The captured surface as the worker writes it next to the spec.
pub const CAPTURED_SURFACE_FILE: &str = "capture.3mf";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationRequest {
    pub schema_version: u32,
    /// Part name (STL header, report).
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Design space, preserved and obstacle bodies, in spec order per role.
    pub bodies: Vec<GenerationBody>,
    /// Named geometric selectors (`plane`, `cylinder` or box form), exactly as
    /// in the spec's `regions`.
    pub regions: BTreeMap<String, Value>,
    /// Grouped load cases: each case has its own loads and supports.
    pub load_cases: Vec<GenerationLoadCase>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interfaces: Vec<String>,
    pub orientation: GenerationOrientation,
    pub material: GenerationMaterial,
    /// Target safety factor; default the material's (4 for `pla-nominal-v1`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_sf: Option<f64>,
    /// Re-run at a higher volume fraction when the part is below target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_strengthen: Option<bool>,
    pub voxel_mm: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_feature_mm: Option<f64>,
    pub volume_fraction: f64,
    /// Other spec keys, passed through unchanged (for example `optimizer`,
    /// `filter_radius_mm`, `support_variants`, `smooth_passes`).
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    #[schemars(with = "BTreeMap<String, Value>")]
    pub settings: Map<String, Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BodyRole {
    DesignSpace,
    Preserve,
    Obstacle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationBody {
    pub name: String,
    pub role: BodyRole,
    pub source: BodySource,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum BodySource {
    /// An object of the revision's captured surface 3MF (the `object_id` of
    /// the body's face-map bindings).
    Captured { object_id: u64 },
    /// An axis-aligned box in the part frame, mm.
    Box { min: [f64; 3], max: [f64; 3] },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationLoadCase {
    pub name: String,
    #[serde(default = "one")]
    pub weight: f64,
    pub loads: Vec<GenerationLoad>,
    pub supports: Vec<GenerationSupport>,
}
fn one() -> f64 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationLoad {
    pub region: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force_n: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moment_nm: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_mm: Option<[f64; 3]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationSupport {
    pub region: String,
    /// Subset of "xyz" in the part frame.
    pub dofs: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationOrientation {
    /// Part axis along printer +Z: "+X", "-X", "+Y", "-Y", "+Z" or "-Z".
    pub up: String,
    #[serde(default)]
    pub rotate_z_deg: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rationale: Option<String>,
}

/// Exactly one of `preset` or `datasheet`, plus an optional safety factor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationMaterial {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub datasheet: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety_factor: Option<f64>,
}

/// Spec keys the request models itself; `settings` must not repeat them.
pub const MODELLED_SPEC_KEYS: &[&str] = &[
    "name",
    "description",
    "design_space",
    "preserve",
    "obstacles",
    "mesh_design_space",
    "mesh_preserve",
    "mesh_obstacles",
    "regions",
    "load_cases",
    "interfaces",
    "orientation",
    "material",
    "voxel_mm",
    "min_feature_mm",
    "volume_fraction",
];

impl GenerationRequest {
    /// Shape checks; the spec mapping and the run do the full validation.
    pub fn validate(&self) -> Result<(), String> {
        let bad = |m: &str| Err(format!("GENERATION_REQUEST_INVALID: {m}"));
        if self.schema_version != GENERATION_SCHEMA_VERSION {
            return Err("GENERATION_SCHEMA_UNSUPPORTED".into());
        }
        if self.name.trim().is_empty() || self.name.len() > 128 || self.name.contains(['/', '\\']) {
            return bad("name");
        }
        if self.bodies.is_empty() || self.bodies.len() > 256 {
            return bad("bodies");
        }
        let mut names = std::collections::BTreeSet::new();
        for b in &self.bodies {
            if b.name.is_empty() || b.name.len() > 128 || !names.insert(&b.name) {
                return bad("body names must be unique and non-empty");
            }
            if let BodySource::Box { min, max } = &b.source
                && (0..3).any(|a| !(min[a].is_finite() && max[a].is_finite() && min[a] < max[a]))
            {
                return bad("box body");
            }
        }
        if !self.bodies.iter().any(|b| b.role == BodyRole::DesignSpace) {
            return bad("no design space body");
        }
        if self.regions.len() > 512 || self.load_cases.is_empty() || self.load_cases.len() > 64 {
            return bad("regions or load cases");
        }
        let mut cases = std::collections::BTreeSet::new();
        for c in &self.load_cases {
            if c.name.is_empty()
                || !cases.insert(&c.name)
                || !c.weight.is_finite()
                || c.weight < 0.0
            {
                return bad("load case names must be unique, weights finite");
            }
            if c.loads.is_empty() || c.supports.is_empty() {
                return bad("each load case needs loads and supports");
            }
            for r in c
                .loads
                .iter()
                .map(|l| &l.region)
                .chain(c.supports.iter().map(|s| &s.region))
            {
                if !self.regions.contains_key(r) {
                    return bad("load or support region not defined");
                }
            }
        }
        if !(self.voxel_mm.is_finite() && self.voxel_mm > 0.0)
            || !(self.volume_fraction > 0.0 && self.volume_fraction <= 1.0)
        {
            return bad("voxel_mm or volume_fraction");
        }
        if let Some(k) = self
            .settings
            .keys()
            .find(|k| MODELLED_SPEC_KEYS.contains(&k.as_str()))
        {
            return bad(&format!("settings repeats modelled key {k}"));
        }
        if crate::canonical(self)?.len() > 4 * 1024 * 1024 {
            return Err("INPUT_LIMIT".into());
        }
        Ok(())
    }
}

/// Generation resource limits. Unlike the Stage 2 analysis defaults (120
/// CPU-s, 300 s wall), a generation run takes minutes on several threads, so
/// the CPU budget is threads x wall budget.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationLimits {
    /// Solver threads (results do not depend on it).
    pub threads: u32,
    /// Wall-clock budget of one worker run (s). A resume is a new worker run and
    /// gets the full budget again; it is not a budget for the whole job.
    pub wall_s: u64,
    pub virtual_bytes: u64,
    pub file_bytes: u64,
}
impl Default for GenerationLimits {
    fn default() -> Self {
        Self {
            threads: 8,
            wall_s: 2 * 3600,
            virtual_bytes: 16 * 1024 * 1024 * 1024,
            file_bytes: 1024 * 1024 * 1024,
        }
    }
}
impl GenerationLimits {
    /// CPU-seconds = threads x wall budget (plus nothing for the parent).
    pub fn cpu_seconds(&self) -> u64 {
        u64::from(self.threads).saturating_mul(self.wall_s)
    }
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=64).contains(&self.threads)
            || !(10..=7 * 86400).contains(&self.wall_s)
            || !(256 * 1024 * 1024..=256 * 1024 * 1024 * 1024).contains(&self.virtual_bytes)
            || !(16 * 1024 * 1024..=64 * 1024 * 1024 * 1024).contains(&self.file_bytes)
        {
            return Err("GENERATION_LIMIT_INVALID".into());
        }
        Ok(())
    }
}

/// What a generation candidate records besides its 3MF geometry.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationOutcome {
    pub backend: String,
    /// SHA-256 of the canonical request the run used.
    pub request_sha256: String,
    pub stl: crate::Artifact,
    pub report: crate::Artifact,
    /// "pass", "fail", "report_only" or "not_run".
    pub strength_verdict: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sf_achieved: Option<f64>,
    pub target_sf: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass_g: Option<f64>,
    /// Per load case, optimizer's final design, mm.
    pub max_displacement_mm: Vec<f64>,
    pub volume_fraction: f64,
    pub iterations: u64,
    /// "F0/F1-nominal": a rough screen on nominal material data.
    pub qualification: String,
    pub summary: String,
    /// Where the lowest safety factor was found (strength check), when it ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub governing: Option<GenerationGoverning>,
    /// The strength check's one-line message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength_message: Option<String>,
    /// Report warnings (printability, strength, optimizer), as written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// Load case names, in the order of `max_displacement_mm`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub case_names: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub print_time_h: Option<f64>,
}

/// Where the strength check found the lowest safety factor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationGoverning {
    pub case: String,
    /// Support set ("primary" or a support variant name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports: Option<String>,
    /// Stress measure that governs (for example `in_plane_principal`).
    pub mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sf: Option<f64>,
    /// Part frame, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_mm: Option<[f64; 3]>,
}

/// The generation setup a host study keeps (M4 panel), by host body and face
/// names. The host turns it into a [`GenerationRequest`] against the capture
/// it submits with: bodies become captured objects, faces become selectors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GenerationSetup {
    pub schema_version: u32,
    /// Part name (file names, report); default the study title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Host bodies with a role; bodies not listed are left out of the run.
    #[serde(default)]
    pub bodies: Vec<SetupBody>,
    /// Named faces used as supports, loads or exact interfaces.
    #[serde(default)]
    pub faces: Vec<SetupFace>,
    /// Supports, shared by every load case (the generator needs one support
    /// set; other sets go in `settings.support_variants`).
    #[serde(default)]
    pub supports: Vec<GenerationSupport>,
    #[serde(default)]
    pub load_cases: Vec<SetupLoadCase>,
    /// Face names that must stay exact and exposed (hole walls, mating faces).
    /// Load and support faces are interfaces anyway.
    #[serde(default)]
    pub interfaces: Vec<String>,
    pub orientation: GenerationOrientation,
    pub material: GenerationMaterial,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_sf: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_strengthen: Option<bool>,
    pub voxel_mm: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_feature_mm: Option<f64>,
    pub volume_fraction: f64,
    /// Capture tessellation chord, mm, for exact bodies (and the spec's
    /// `chord_mm`); mesh bodies are captured as they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture_chord_mm: Option<f64>,
    /// Other spec keys, passed through to the request unchanged.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    #[schemars(with = "BTreeMap<String, Value>")]
    pub settings: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetupBody {
    pub body: String,
    pub role: BodyRole,
    /// A box instead of a host body (part frame, mm), for example a design
    /// envelope taken from a spec.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub box_mm: Option<[[f64; 3]; 2]>,
}

/// A named face. Picked faces keep their host reference (`face` name, and the
/// picked `point` on a mesh body, whose facets are grouped from it) and the
/// selector derived from it; a face taken from a spec has a selector only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetupFace {
    pub name: String,
    /// The kept body the face lies on; none matches every kept body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point_mm: Option<[f64; 3]>,
    /// The spec selector (`plane` or `cylinder`, with `within`), without `body`.
    pub selector: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetupLoadCase {
    pub name: String,
    #[serde(default = "one")]
    pub weight: f64,
    #[serde(default)]
    pub loads: Vec<GenerationLoad>,
}

impl GenerationSetup {
    pub fn new(name: Option<String>) -> Self {
        Self {
            schema_version: GENERATION_SCHEMA_VERSION,
            name,
            description: None,
            bodies: Vec::new(),
            faces: Vec::new(),
            supports: Vec::new(),
            load_cases: Vec::new(),
            interfaces: Vec::new(),
            orientation: GenerationOrientation {
                up: "+Z".into(),
                rotate_z_deg: 0,
                rationale: None,
            },
            material: GenerationMaterial {
                preset: Some("pla-nominal-v1".into()),
                datasheet: None,
                safety_factor: None,
            },
            target_sf: Some(4.0),
            auto_strengthen: Some(true),
            voxel_mm: 1.0,
            min_feature_mm: None,
            volume_fraction: 0.15,
            capture_chord_mm: None,
            settings: Map::new(),
        }
    }
    pub fn role_of(&self, body: &str) -> Option<BodyRole> {
        self.bodies.iter().find(|b| b.body == body).map(|b| b.role)
    }
    /// Shape checks; [`GenerationRequest::validate`] checks the request it
    /// becomes.
    pub fn validate(&self) -> Result<(), String> {
        let bad = |m: &str| Err(format!("GENERATION_SETUP_INVALID: {m}"));
        if self.schema_version != GENERATION_SCHEMA_VERSION {
            return Err("GENERATION_SCHEMA_UNSUPPORTED".into());
        }
        if self.bodies.len() > 256
            || self.faces.len() > 512
            || self.load_cases.len() > 64
            || self.supports.len() > 512
            || self.interfaces.len() > 512
        {
            return Err("INPUT_LIMIT".into());
        }
        let name_ok =
            |n: &str| !n.trim().is_empty() && n.len() <= 128 && !n.chars().any(char::is_control);
        let mut bodies = std::collections::BTreeSet::new();
        for b in &self.bodies {
            if !name_ok(&b.body) || !bodies.insert(&b.body) {
                return bad("body names must be unique and non-empty");
            }
            if b.box_mm.is_some_and(|[lo, hi]| {
                (0..3).any(|a| !(lo[a].is_finite() && hi[a].is_finite() && lo[a] < hi[a]))
            }) {
                return bad("box body");
            }
        }
        let mut faces = std::collections::BTreeSet::new();
        for f in &self.faces {
            if !name_ok(&f.name)
                || f.body.as_deref().is_some_and(|b| !name_ok(b))
                || !faces.insert(&f.name)
            {
                return bad("face names must be unique and non-empty");
            }
            if !f.selector.is_object() || f.selector.get("body").is_some() {
                return bad("face selector");
            }
            if f.point_mm.is_some_and(|p| !p.iter().all(|v| v.is_finite())) {
                return bad("face point");
            }
        }
        let known = |r: &String| faces.contains(r);
        if self.supports.iter().any(|s| {
            !known(&s.region) || s.dofs.is_empty() || !s.dofs.chars().all(|c| "xyz".contains(c))
        }) {
            return bad("support face or directions");
        }
        if self.interfaces.iter().any(|r| !known(r)) {
            return bad("interface face");
        }
        let mut cases = std::collections::BTreeSet::new();
        for c in &self.load_cases {
            if !name_ok(&c.name)
                || !cases.insert(&c.name)
                || !c.weight.is_finite()
                || c.weight < 0.0
            {
                return bad("load case names must be unique, weights finite");
            }
            for l in &c.loads {
                let finite = |v: &Option<[f64; 3]>| {
                    v.is_none_or(|v| v.iter().all(|x| x.is_finite() && x.abs() <= 1e9))
                };
                if !known(&l.region)
                    || !finite(&l.force_n)
                    || !finite(&l.moment_nm)
                    || !finite(&l.at_mm)
                {
                    return bad("load face or values");
                }
            }
        }
        if !(self.voxel_mm.is_finite() && self.voxel_mm > 0.0)
            || !(self.volume_fraction > 0.0 && self.volume_fraction <= 1.0)
            || self
                .capture_chord_mm
                .is_some_and(|c| !(c.is_finite() && (0.00025..=1.0).contains(&c)))
            || self.target_sf.is_some_and(|v| !v.is_finite() || v <= 0.0)
        {
            return bad("voxel size, material amount, chord or safety factor");
        }
        if let Some(k) = self
            .settings
            .keys()
            .find(|k| MODELLED_SPEC_KEYS.contains(&k.as_str()))
        {
            return bad(&format!("settings repeats modelled key {k}"));
        }
        if crate::canonical(self)?.len() > 1024 * 1024 {
            return Err("INPUT_LIMIT".into());
        }
        Ok(())
    }
}
