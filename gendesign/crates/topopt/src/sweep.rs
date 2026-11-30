//! M5: `gendesign orient-sweep` (rank print orientations by a cheap screen)
//! and `gendesign variants` (a volume-fraction / overhang-filter gallery).
//! Both drive ordinary `generate` runs on derived specs, one after another,
//! so every candidate is reproducible on its own from the `spec.json` written
//! next to it, and results are bit-identical for any thread count (timing
//! fields aside). See crates/topopt/SPEC.md.
use crate::problem;
use crate::render::{self, View};
use crate::report::Report;
use crate::run::{self, REJECTED_STL, RunOptions};
use crate::solver::SolverKind;
use crate::spec::{Region, Spec};
use gendesign_meshops::TriMesh;
use gendesign_meshops::spatial::TriBvh;
use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Support is printed sparse; this fraction of the free column under each
/// overhang is plastic (a typical slicer default is 15%).
pub const SUPPORT_DENSITY: f64 = 0.15;
/// Deposition rate of the crude print-time estimate, mm^3/s (as in report.json).
pub const DEPOSITION_MM3_S: f64 = 9.0;
/// Score weights (points; lower is better). One point is about one hour of
/// print time.
pub const W_TIME_PER_H: f64 = 1.0;
/// Supported surface: support scars and clean-up, per cm^2 of overhang.
pub const W_SUPPORT_PER_CM2: f64 = 0.1;
/// Interlayer use: target SF / interlayer SF (1 = the Z allowable is used up).
pub const W_INTERLAYER: f64 = 1.0;
/// Strength shortfall: per unit of (1 - SF / target) when below target.
pub const W_SHORTFALL: f64 = 10.0;
/// Bed contact under this area gets `W_SMALL_BED`.
pub const SMALL_BED_MM2: f64 = 150.0;
pub const W_SMALL_BED: f64 = 1.0;
/// Per horizontal hole over 8 mm: it needs bridging or support inside the
/// bore, which spoils a precise fit.
pub const W_BRIDGING_HOLE: f64 = 1.0;

/// Measurements of one generated (or screened) part.
#[derive(Clone, Debug, Serialize)]
pub struct PartMetrics {
    /// Strength verdict: pass, fail, report_only or not_run.
    pub verdict: String,
    /// The STL measured, relative to the run directory (part.stl, or
    /// part.rejected.stl for a part below the strength target); None if the
    /// part failed its mesh checks.
    pub part_file: Option<String>,
    pub written: bool,
    pub volume_fraction_target: f64,
    pub volume_fraction: f64,
    pub iterations: usize,
    pub volume_cm3: f64,
    pub mass_g: f64,
    pub target_sf: Option<f64>,
    pub sf_achieved: Option<f64>,
    /// Minimum over cases and support sets.
    pub sf_in_plane: Option<f64>,
    /// Minimum over cases and support sets (Z weakness).
    pub sf_interlayer: Option<f64>,
    pub governing: Option<String>,
    /// Strength reanalysis of the part as written, max over cases and support sets.
    pub max_displacement_mm: Option<f64>,
    pub bed_contact_mm2: Option<f64>,
    /// Downward area steeper than 45 degrees from vertical, off the bed.
    pub overhang_mm2: Option<f64>,
    pub flat_down_mm2: Option<f64>,
    /// Sum over overhang triangles of projected area x free drop to the bed or
    /// to the part below (cm^3); the support envelope, not its plastic.
    pub support_column_cm3: Option<f64>,
    /// (part volume + SUPPORT_DENSITY x support column) / DEPOSITION_MM3_S.
    pub print_time_h: f64,
    /// Horizontal holes over 8 mm (they need bridging or a teardrop).
    pub holes_needing_bridging: Vec<String>,
    pub extent_mm: [f64; 3],
    pub fits_build_volume: bool,
    pub warnings: Vec<String>,
}

fn min_opt(it: impl Iterator<Item = f64>) -> Option<f64> {
    it.filter(|v| !v.is_nan()).reduce(f64::min)
}

/// Free column under every overhang triangle (printer frame, on the bed).
pub fn support_column_mm3(mesh: &TriMesh) -> f64 {
    let bvh = TriBvh::new(mesh);
    let mut total = 0.0;
    for tri in &mesh.triangles {
        let c = tri.map(|v| mesh.positions[v as usize]);
        if !render::is_overhang(&c) {
            continue;
        }
        let e1 = [0, 1, 2].map(|i| c[1][i] - c[0][i]);
        let e2 = [0, 1, 2].map(|i| c[2][i] - c[0][i]);
        let projected = 0.5 * (e1[0] * e2[1] - e1[1] * e2[0]).abs();
        let g = [0, 1, 2].map(|i| (c[0][i] + c[1][i] + c[2][i]) / 3.0);
        let start = [g[0], g[1], g[2] - 1e-4];
        let drop = bvh
            .first_hit(start, [0.0, 0.0, -1.0], start[2].max(0.0))
            .map_or(start[2].max(0.0), |(d, _)| d);
        total += projected * drop;
    }
    total
}

/// Metrics of a finished run in `dir` (its report and the STL on disk).
pub fn metrics(report: &Report, dir: &Path) -> PartMetrics {
    let file = [REJECTED_STL, "part.stl"]
        .into_iter()
        .rev()
        .find(|f| dir.join(f).exists());
    let mesh = file.and_then(|f| {
        let mut m = gendesign_meshops::stl::read_any_file(&dir.join(f)).ok()?;
        m.weld_exact();
        Some(m)
    });
    let st = report.strength.as_ref();
    let analysis = st.and_then(|s| s.analysis.as_ref());
    let p = report.printability.as_ref();
    let column_mm3 = mesh.as_ref().map(support_column_mm3);
    let volume_mm3 = mesh
        .as_ref()
        .map_or(report.part.volume_cm3 * 1000.0, TriMesh::signed_volume);
    PartMetrics {
        verdict: st.map_or("not_run", |s| s.verdict).to_string(),
        part_file: mesh.as_ref().and(file.map(str::to_string)),
        written: report.part.written,
        volume_fraction_target: report.volume_fraction_target,
        volume_fraction: report.volume_fraction,
        iterations: report.iterations,
        volume_cm3: volume_mm3 / 1000.0,
        mass_g: volume_mm3 / 1000.0 * report.material.density_kg_m3 / 1000.0,
        target_sf: st.map(|s| s.target_sf),
        sf_achieved: analysis.map(|a| a.sf_achieved),
        sf_in_plane: analysis.and_then(|a| min_opt(a.results.iter().map(|r| r.sf_in_plane))),
        sf_interlayer: analysis.and_then(|a| min_opt(a.results.iter().map(|r| r.sf_interlayer))),
        governing: analysis
            .and_then(|a| a.governing.as_ref())
            .map(|g| governing_words(g.mode, &g.case, &g.supports)),
        max_displacement_mm: analysis.and_then(|a| {
            a.results
                .iter()
                .map(|r| r.max_displacement_mm)
                .reduce(f64::max)
        }),
        bed_contact_mm2: p.map(|p| p.bed_contact_mm2),
        overhang_mm2: p.map(|p| p.overhangs.area_mm2),
        flat_down_mm2: p.map(|p| p.overhangs.flat_down_area_mm2),
        support_column_cm3: column_mm3.map(|v| v / 1000.0),
        print_time_h: (volume_mm3 + SUPPORT_DENSITY * column_mm3.unwrap_or(0.0))
            / DEPOSITION_MM3_S
            / 3600.0,
        holes_needing_bridging: p
            .map(|p| {
                p.holes
                    .iter()
                    .filter(|h| h.needs_bridging)
                    .map(|h| h.region.clone())
                    .collect()
            })
            .unwrap_or_default(),
        extent_mm: p.map_or(report.part.extent_mm, |p| p.extent_mm),
        fits_build_volume: p.map_or(report.part.fits_build_volume, |p| {
            p.fits_build_volume && p.within_bed_margins
        }),
        warnings: report.warnings.clone(),
    }
}

/// The score of a screened orientation (lower is better) and its terms.
#[derive(Clone, Debug, Serialize)]
pub struct Score {
    pub total: f64,
    pub print_time: f64,
    pub supported_surface: f64,
    pub interlayer: f64,
    pub strength_shortfall: f64,
    pub small_bed: f64,
    pub bridging_holes: f64,
}

pub const SCORE_FORMULA: &str = "points (lower is better) = 1.0 x print hours (part + 15% of \
the support column at 9 mm3/s) + 0.1 x overhang cm2 (support scars and clean-up) + 1.0 x target \
SF / interlayer SF (how much of the Z allowable is used) + 10 x max(0, 1 - SF / target) (strength \
shortfall at the screened volume fraction) + 1 if bed contact < 150 mm2 + 1 per horizontal hole \
over 8 mm (bridging or support inside the bore)";

/// Full-run scores closer than this (points) are a tie: the sweep names no
/// winner and leaves the choice to the terms that differ.
pub const TIE_POINTS: f64 = 0.5;
/// Screen margins under this (points) are not trusted on their own: on the
/// NEMA 17 mount the screen and the full runs differed by about 1.3 points.
pub const SCREEN_CONFIRM_POINTS: f64 = 1.5;

/// Score a candidate; None when it has no strength result to rank by.
pub fn score(m: &PartMetrics) -> Option<Score> {
    let target = m.target_sf?;
    let sf = m.sf_achieved?;
    let z = m.sf_interlayer?;
    let print_time = W_TIME_PER_H * m.print_time_h;
    let supported_surface = W_SUPPORT_PER_CM2 * m.overhang_mm2? / 100.0;
    let interlayer = W_INTERLAYER * target / z.max(1e-9);
    let strength_shortfall = W_SHORTFALL * (1.0 - sf / target).max(0.0);
    let small_bed = if m.bed_contact_mm2? < SMALL_BED_MM2 {
        W_SMALL_BED
    } else {
        0.0
    };
    let bridging_holes = W_BRIDGING_HOLE * m.holes_needing_bridging.len() as f64;
    Some(Score {
        total: print_time
            + supported_surface
            + interlayer
            + strength_shortfall
            + small_bed
            + bridging_holes,
        print_time,
        supported_surface,
        interlayer,
        strength_shortfall,
        small_bed,
        bridging_holes,
    })
}

/// Parsed `--flag value` pairs and bare `--switch`es.
struct Args {
    pairs: Vec<(String, Option<String>)>,
}

impl Args {
    fn parse(args: &[String], switches: &[&str], usage: &str) -> Result<Self, String> {
        let mut pairs = Vec::new();
        let mut i = 0;
        while i < args.len() {
            let a = &args[i];
            if !a.starts_with("--") {
                return Err(usage.into());
            }
            if switches.contains(&a.as_str()) {
                pairs.push((a.clone(), None));
                i += 1;
            } else {
                let v = args.get(i + 1).ok_or_else(|| usage.to_string())?;
                pairs.push((a.clone(), Some(v.clone())));
                i += 2;
            }
        }
        Ok(Self { pairs })
    }
    fn get(&self, k: &str) -> Option<&str> {
        self.pairs
            .iter()
            .rev()
            .find(|(a, _)| a == k)
            .and_then(|(_, v)| v.as_deref())
    }
    fn has(&self, k: &str) -> bool {
        self.pairs.iter().any(|(a, _)| a == k)
    }
    fn check(&self, known: &[&str], usage: &str) -> Result<(), String> {
        match self
            .pairs
            .iter()
            .find(|(a, _)| !known.contains(&a.as_str()))
        {
            Some((a, _)) => Err(format!("unknown option {a}; {usage}")),
            None => Ok(()),
        }
    }
    fn number<T: std::str::FromStr>(&self, k: &str, code: &str) -> Result<Option<T>, String> {
        self.get(k)
            .map(|v| v.parse::<T>().map_err(|_| format!("{code}: {k} {v}")))
            .transpose()
    }
}

/// The spec file as text, its directory, and its JSON.
fn read_spec(path: &Path) -> Result<(PathBuf, Value), String> {
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("SPEC_READ {}: {e}", path.display()))?;
    let base = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("SPEC_PARSE: {e}"))?;
    if !v.is_object() {
        return Err("SPEC_PARSE: not an object".into());
    }
    Ok((base, v))
}

fn object(v: &mut Value, key: &str) -> Result<(), String> {
    if !v.get(key).is_some_and(Value::is_object) {
        if v.get(key).is_some_and(|x| !x.is_null()) {
            return Err(format!("SPEC_PARSE: {key} is not an object"));
        }
        v[key] = json!({});
    }
    Ok(())
}

/// Overhang filter override.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub enum Overhang {
    /// As in the spec.
    Spec,
    Off,
    /// On at this angle.
    On(f64),
}

impl Overhang {
    fn parse(s: &str) -> Result<Self, String> {
        match s {
            "spec" => Ok(Self::Spec),
            "off" => Ok(Self::Off),
            "on" => Ok(Self::On(45.0)),
            _ => s
                .strip_prefix("on")
                .and_then(|a| a.trim_start_matches([':', '@']).parse().ok())
                .map(Self::On)
                .ok_or_else(|| format!("OVERHANG_OPTION_INVALID: {s} (spec, off, on or on:ANGLE)")),
        }
    }
    fn apply(self, v: &mut Value) -> Result<(), String> {
        match self {
            Self::Spec => return Ok(()),
            Self::Off => {
                object(v, "optimizer")?;
                if let Some(o) = v["optimizer"].as_object_mut() {
                    o.remove("overhang_filter");
                }
            }
            Self::On(a) => {
                object(v, "optimizer")?;
                v["optimizer"]["overhang_filter"] = json!({"enabled": true, "angle_deg": a});
            }
        }
        Ok(())
    }
    fn suffix(self) -> String {
        match self {
            Self::Spec => String::new(),
            Self::Off => "-nooh".into(),
            Self::On(a) => format!("-oh{a}"),
        }
    }
}

fn spec_overhang_on(v: &Value) -> bool {
    v["optimizer"]["overhang_filter"]["enabled"].as_bool() == Some(true)
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(path, text + "\n").map_err(|e| format!("WRITE {}: {e}", path.display()))
}

/// Run one derived spec into `dir` (writes `dir/spec.json` first). Mesh paths
/// stay relative to the original spec's directory `base`.
fn run_derived(spec: &Value, base: &Path, dir: &Path, opts: &RunOptions) -> Result<Report, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("OUT_DIR {}: {e}", dir.display()))?;
    write_json(&dir.join("spec.json"), spec)?;
    let text = serde_json::to_string(spec).map_err(|e| e.to_string())?;
    run::generate_text(&text, base, dir, opts)
}

/// Renders of `part` in `views` into `dir/renders`; returns the file names.
fn renders(
    mesh: &TriMesh,
    views: &[View],
    frames: Option<&[Option<[f64; 4]>]>,
    dir: &Path,
) -> Result<Vec<String>, String> {
    let rd = dir.join("renders");
    std::fs::create_dir_all(&rd).map_err(|e| format!("OUT_DIR {}: {e}", rd.display()))?;
    let mut names = Vec::new();
    for (i, v) in views.iter().enumerate() {
        let name = format!("renders/{}.png", v.name);
        let f = frames.and_then(|f| f.get(i).copied().flatten());
        render::render_png(mesh, v, 560, 480, f, &dir.join(&name))?;
        names.push(name);
    }
    Ok(names)
}

fn read_part(dir: &Path, m: &PartMetrics) -> Option<TriMesh> {
    let f = m.part_file.as_ref()?;
    gendesign_meshops::stl::read_any_file(&dir.join(f)).ok()
}

/// The weakest spot in plain words, as the host panel says it.
fn governing_words(mode: &str, case: &str, supports: &str) -> String {
    let what = match mode {
        "interlayer" => "layers pulled apart (interlayer)",
        "bolt_bearing" => "bolt pressing on a hole wall",
        "in_plane_von_mises" | "in_plane_principal" => "stress along the layers (in-plane)",
        other => other,
    };
    if supports == crate::boundary::CASE_SUPPORTS {
        format!("{what}; load case {case}, held by its own supports")
    } else {
        format!("{what}; load case {case}, held by {supports}")
    }
}

fn fmt(v: Option<f64>, digits: usize) -> String {
    v.map_or("-".into(), |v| format!("{v:.digits$}"))
}

// ---------------------------------------------------------------- orient-sweep

pub fn orient_usage() -> &'static str {
    "usage: gendesign orient-sweep --spec SPEC_JSON --out DIR [--candidates +X,-X,+Y,-Y,+Z,-Z] \
     [--bed-face REGION] [--screen-voxel-mm H] [--screen-iterations N] \
     [--overhang spec|off|on|on:ANGLE] [--run-top N | --run-winner] [--threads N] [--solver jacobi|gmg|auto|cuda] \
     [--progress] [--quiet]  (screens each print orientation with a coarse, short generate run at \
     the spec's volume fraction, ranks them by print time, overhang area, interlayer SF, strength \
     shortfall and bed contact, and writes orient-sweep.json and orient-sweep.md; a candidate may \
     carry a turn about Z as +Y@90; --bed-face keeps only orientations that put that plane region \
     face-down on the bed; --run-top N runs the full spec in the N best screened orientations into \
     DIR/full/ and recommends the best full-run score, or reports no clear winner when the best \
     two are within 0.5 points (--run-winner = --run-top 1); \
     see crates/topopt/SPEC.md)"
}

#[derive(Clone, Debug, Serialize)]
pub struct OrientCandidate {
    pub label: String,
    pub up: String,
    pub rotate_z_deg: i32,
    /// Same up axis and turn as the spec.
    pub is_spec_orientation: bool,
    /// ok, infeasible, or error.
    pub status: String,
    pub reason: Option<String>,
    pub dir: String,
    pub metrics: Option<PartMetrics>,
    pub score: Option<Score>,
    pub rank: Option<usize>,
    pub renders: Vec<String>,
    pub seconds: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct OrientSweep {
    pub spec: String,
    pub name: String,
    pub screen: Value,
    pub score_formula: &'static str,
    pub bed_face: Option<String>,
    pub candidates: Vec<OrientCandidate>,
    /// Labels, best first (feasible and scored only).
    pub ranking: Vec<String>,
    /// Best screen score.
    pub winner: Option<String>,
    /// Full-resolution runs of the top screened candidates (`--run-top`).
    pub full_runs: Vec<FullRun>,
    /// Best full-run score when there are full runs, else the screen winner.
    /// None when the two best full runs are within [`TIE_POINTS`]: then
    /// `no_clear_winner` names them and the notes list how they differ.
    pub recommended: Option<String>,
    pub no_clear_winner: Vec<String>,
    pub notes: Vec<String>,
    pub seconds: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct FullRun {
    pub label: String,
    /// Rank in the screen.
    pub screen_rank: usize,
    pub dir: String,
    pub up: String,
    pub rotate_z_deg: i32,
    pub metrics: Option<PartMetrics>,
    pub score: Option<Score>,
    pub error: Option<String>,
    pub renders: Vec<String>,
    pub seconds: f64,
}

/// Does the plane region `name` point straight down onto the bed?
fn bed_face_ok(spec: &Spec, base: &Path, name: &str) -> Result<Result<(), String>, String> {
    let Some(Region::Plane(p)) = spec.regions.get(name) else {
        return Err(format!(
            "ORIENT_BED_FACE_INVALID: {name} is not a plane region of the spec"
        ));
    };
    let (_, setup) = problem::build_in(spec, base)?;
    let n = p.plane.normal;
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let np = setup.transform.vector([n[0] / l, n[1] / l, n[2] / l]);
    if np[2] > -1.0 + 1e-9 {
        return Ok(Err(format!(
            "{name} faces printer ({:.2}, {:.2}, {:.2}), not down",
            np[0], np[1], np[2]
        )));
    }
    let z = setup.transform.point(p.plane.point)[2];
    if z > 1e-3 {
        return Ok(Err(format!(
            "{name} faces down but sits {z:.1} mm above the bed"
        )));
    }
    Ok(Ok(()))
}

pub fn orient_cli(args: &[String]) -> Result<(), String> {
    let usage = orient_usage();
    let a = Args::parse(args, &["--run-winner", "--progress", "--quiet"], usage)?;
    let run_top = match a.number::<usize>("--run-top", "ORIENT_RUN_TOP_INVALID")? {
        Some(n) => n,
        None => usize::from(a.has("--run-winner")),
    };
    a.check(
        &[
            "--spec",
            "--out",
            "--candidates",
            "--bed-face",
            "--screen-voxel-mm",
            "--screen-iterations",
            "--overhang",
            "--run-winner",
            "--run-top",
            "--threads",
            "--solver",
            "--progress",
            "--quiet",
        ],
        usage,
    )?;
    let (Some(spec), Some(out)) = (a.get("--spec"), a.get("--out")) else {
        return Err(usage.into());
    };
    let candidates = a
        .get("--candidates")
        .unwrap_or("+X,-X,+Y,-Y,+Z,-Z")
        .split(',')
        .map(|c| {
            let (up, rz) = match c.split_once('@') {
                Some((u, r)) => (
                    u.to_string(),
                    Some(r.parse::<i32>().map_err(|_| {
                        format!("ORIENT_CANDIDATE_INVALID: {c} (e.g. +Y or +Y@90)")
                    })?),
                ),
                None => (c.to_string(), None),
            };
            problem::orientation_rotation(&up, rz.unwrap_or(0))?;
            Ok((up, rz))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let opts = OrientOptions {
        candidates,
        bed_face: a.get("--bed-face").map(str::to_string),
        screen_voxel_mm: a.number("--screen-voxel-mm", "ORIENT_SCREEN_VOXEL_INVALID")?,
        screen_iterations: a
            .number("--screen-iterations", "ORIENT_SCREEN_ITERATIONS_INVALID")?
            .unwrap_or(120),
        overhang: Overhang::parse(a.get("--overhang").unwrap_or("spec"))?,
        run_top,
        run: RunOptions {
            threads: a.number("--threads", "THREADS_INVALID")?.unwrap_or(0),
            progress: a.has("--progress"),
            solver: a.get("--solver").map(SolverKind::parse).transpose()?,
            keep_rejected: true,
        },
        quiet: a.has("--quiet"),
    };
    let s = orient_sweep(Path::new(spec), Path::new(out), &opts)?;
    println!(
        "{}: {} candidates screened; screen ranking {}; screen winner {}{}; recommended {}",
        s.name,
        s.candidates.len(),
        s.ranking.join(" > "),
        s.winner.as_deref().unwrap_or("none"),
        s.full_runs
            .iter()
            .map(|w| match (&w.metrics, &w.error) {
                (Some(m), _) => format!(
                    "; full run {} in {}: {}, SF {}, score {}",
                    w.label,
                    w.dir,
                    m.verdict,
                    fmt(m.sf_achieved, 2),
                    fmt(w.score.as_ref().map(|s| s.total), 2)
                ),
                (_, Some(e)) => format!("; full run {} failed: {e}", w.label),
                _ => String::new(),
            })
            .collect::<String>(),
        match (&s.recommended, s.no_clear_winner.as_slice()) {
            (Some(r), _) => r.clone(),
            (None, [a, b]) =>
                format!("none (no clear winner: {a} and {b} within {TIE_POINTS} points)"),
            _ => "none".into(),
        }
    );
    Ok(())
}

#[derive(Clone, Debug)]
pub struct OrientOptions {
    /// (up, explicit rotate_z_deg); without a turn, 0 is tried and then 90
    /// if the part does not fit.
    pub candidates: Vec<(String, Option<i32>)>,
    pub bed_face: Option<String>,
    /// Default: 1.5 x the spec's voxel.
    pub screen_voxel_mm: Option<f64>,
    pub screen_iterations: usize,
    pub overhang: Overhang,
    /// Full runs of the best N screened candidates (0: none).
    pub run_top: usize,
    pub run: RunOptions,
    pub quiet: bool,
}

/// The screen spec of one orientation.
fn screen_spec(
    base: &Value,
    up: &str,
    rz: i32,
    voxel_mm: f64,
    iterations: usize,
    overhang: Overhang,
) -> Result<Value, String> {
    let mut v = base.clone();
    let name = v["name"].as_str().unwrap_or("part").to_string();
    v["name"] = json!(format!("{name}-screen-{up}@{rz}"));
    v["orientation"] = json!({"up": up, "rotate_z_deg": rz,
        "rationale": "orient-sweep screen candidate"});
    v["voxel_mm"] = json!(voxel_mm);
    if let Some(r) = v["filter_radius_mm"].as_f64() {
        v["filter_radius_mm"] = json!(r.max(1.5 * voxel_mm));
    }
    object(&mut v, "optimizer")?;
    v["optimizer"]["max_iterations"] = json!(iterations);
    v["optimizer"]["beta_interval"] = json!((iterations / 6).max(5));
    v["optimizer"]["checkpoint_every"] = json!(0);
    object(&mut v, "strength")?;
    v["strength"]["auto_strengthen"] = json!(false);
    overhang.apply(&mut v)?;
    Ok(v)
}

pub fn orient_sweep(
    spec_path: &Path,
    out: &Path,
    o: &OrientOptions,
) -> Result<OrientSweep, String> {
    let t0 = Instant::now();
    let (base, spec_v) = read_spec(spec_path)?;
    let spec = Spec::from_json(&spec_v.to_string())?;
    if !spec.uses_mesh_pipeline() {
        return Err(
            "ORIENT_SWEEP_NEEDS_EXACT_OUTPUT: the sweep ranks exact-output (mesh) specs; \
                    set \"output\": \"exact\""
                .into(),
        );
    }
    let voxel = o.screen_voxel_mm.unwrap_or(1.5 * spec.voxel_mm);
    if !(voxel.is_finite() && voxel > 0.0) {
        return Err(format!("ORIENT_SCREEN_VOXEL_INVALID: {voxel}"));
    }
    if o.screen_iterations < 10 {
        return Err("ORIENT_SCREEN_ITERATIONS_INVALID: at least 10".into());
    }
    std::fs::create_dir_all(out).map_err(|e| format!("OUT_DIR {}: {e}", out.display()))?;
    let views = [render::ISO_FRONT, render::BELOW];
    let mut cands = Vec::new();
    for (up, explicit_rz) in &o.candidates {
        let t = Instant::now();
        let tries: Vec<i32> = match explicit_rz {
            Some(r) => vec![*r],
            None => vec![0, 90],
        };
        let mut chosen = None;
        let mut reason = None;
        for rz in tries {
            let v = screen_spec(&spec_v, up, rz, voxel, o.screen_iterations, o.overhang)?;
            let s = Spec::from_json(&v.to_string())?;
            match &o.bed_face {
                Some(face) => match bed_face_ok(&s, &base, face) {
                    Ok(Ok(())) => {}
                    Ok(Err(why)) => {
                        reason = Some(format!("bed face: {why}"));
                        continue;
                    }
                    Err(e) if e.starts_with("SPEC_EXCEEDS_BUILD_VOLUME") => {
                        reason = Some(e);
                        continue;
                    }
                    Err(e) => return Err(e),
                },
                None => {
                    if let Err(e) = problem::build_in(&s, &base) {
                        if e.starts_with("SPEC_EXCEEDS_BUILD_VOLUME") {
                            reason = Some(e);
                            continue;
                        }
                        return Err(e);
                    }
                }
            }
            chosen = Some((rz, v));
            break;
        }
        let spec_rz = spec.orientation.rotate_z_deg.rem_euclid(360);
        let same_up = |a: &str, b: &str| a.trim_start_matches('+') == b.trim_start_matches('+');
        let mut c = OrientCandidate {
            label: String::new(),
            up: up.clone(),
            rotate_z_deg: 0,
            is_spec_orientation: false,
            status: "infeasible".into(),
            reason: reason.clone(),
            dir: String::new(),
            metrics: None,
            score: None,
            rank: None,
            renders: Vec::new(),
            seconds: 0.0,
        };
        let Some((rz, v)) = chosen else {
            c.label = up.clone();
            c.is_spec_orientation = same_up(up, &spec.orientation.up);
            if !o.quiet {
                eprintln!(
                    "orient-sweep {up}: infeasible ({})",
                    reason.as_deref().unwrap_or("-")
                );
            }
            cands.push(c);
            continue;
        };
        c.label = format!("{up}@{rz}");
        c.rotate_z_deg = rz;
        c.is_spec_orientation = same_up(up, &spec.orientation.up) && rz.rem_euclid(360) == spec_rz;
        c.reason = None;
        let rel = format!("candidates/{}", dir_name(up, rz));
        c.dir = rel.clone();
        let dir = out.join(&rel);
        if !o.quiet {
            eprintln!("orient-sweep {}: screening into {}", c.label, dir.display());
        }
        match run_derived(&v, &base, &dir, &o.run) {
            Ok(report) => {
                let m = metrics(&report, &dir);
                c.score = score(&m);
                c.status = if c.score.is_some() {
                    "ok".into()
                } else {
                    c.reason = Some(format!(
                        "no strength result (verdict {}); the screened part failed its checks",
                        m.verdict
                    ));
                    "error".into()
                };
                if let Some(mesh) = read_part(&dir, &m) {
                    c.renders = renders(&mesh, &views, None, &dir)?
                        .into_iter()
                        .map(|r| format!("{rel}/{r}"))
                        .collect();
                }
                c.metrics = Some(m);
            }
            Err(e) => {
                c.status = "error".into();
                c.reason = Some(e);
            }
        }
        c.seconds = t.elapsed().as_secs_f64();
        if !o.quiet {
            eprintln!(
                "orient-sweep {}: {} score {} ({:.0} s)",
                c.label,
                c.status,
                fmt(c.score.as_ref().map(|s| s.total), 2),
                c.seconds
            );
        }
        cands.push(c);
    }
    let mut order: Vec<usize> = (0..cands.len())
        .filter(|&i| cands[i].score.is_some())
        .collect();
    order.sort_by(|&a, &b| {
        let (sa, sb) = (
            cands[a].score.as_ref().map_or(f64::INFINITY, |s| s.total),
            cands[b].score.as_ref().map_or(f64::INFINITY, |s| s.total),
        );
        sa.total_cmp(&sb).then(a.cmp(&b))
    });
    for (r, &i) in order.iter().enumerate() {
        cands[i].rank = Some(r + 1);
    }
    let ranking: Vec<String> = order.iter().map(|&i| cands[i].label.clone()).collect();
    let winner = order.first().map(|&i| cands[i].clone());
    let mut notes = vec![
        format!(
            "Screen: voxel {voxel} mm (spec {}), at most {} iterations, volume fraction {} as in \
             the spec, auto-strengthen off, overhang filter {}. Screen parts are coarse and \
             short-run: compare them with each other, not with a full run.",
            spec.voxel_mm,
            o.screen_iterations,
            spec.volume_fraction,
            match o.overhang {
                Overhang::Spec if spec_overhang_on(&spec_v) => "on (spec)".to_string(),
                Overhang::Spec => "off (spec)".to_string(),
                Overhang::Off => "off".to_string(),
                Overhang::On(a) => format!("on at {a} deg"),
            }
        ),
        "A turn about printer Z changes only the bed fit (the material is the same in every \
         in-plane direction), so each up axis is screened once, at 0 deg, or at 90 deg if 0 does \
         not fit."
            .into(),
    ];
    if let (Some(w), Some(second)) = (&winner, order.get(1).map(|&i| &cands[i])) {
        notes.push(explain(w, second));
    }
    let mut full_runs = Vec::new();
    for (rank0, &i) in order.iter().take(o.run_top).enumerate() {
        let w = &cands[i];
        let t = Instant::now();
        let mut v = spec_v.clone();
        v["orientation"] = json!({"up": w.up, "rotate_z_deg": w.rotate_z_deg,
            "rationale": format!("orient-sweep candidate, screen rank {} of {}", rank0 + 1,
                ranking.len())});
        // The full run is judged with the same overhang setting as its screen.
        o.overhang.apply(&mut v)?;
        let rel = format!("full/{}", dir_name(&w.up, w.rotate_z_deg));
        let dir = out.join(&rel);
        let full = RunOptions {
            keep_rejected: false,
            ..o.run
        };
        if !o.quiet {
            eprintln!(
                "orient-sweep: full run of {} into {}",
                w.label,
                dir.display()
            );
        }
        let (metrics_w, error, rend) = match run_derived(&v, &base, &dir, &full) {
            Ok(report) => {
                let m = metrics(&report, &dir);
                let r = match read_part(&dir, &m) {
                    Some(mesh) => renders(&mesh, &views, None, &dir)?
                        .into_iter()
                        .map(|r| format!("{rel}/{r}"))
                        .collect(),
                    None => Vec::new(),
                };
                (Some(m), None, r)
            }
            Err(e) => (None, Some(e), Vec::new()),
        };
        // A full run that wrote no part cannot be recommended.
        let sc = metrics_w.as_ref().filter(|m| m.written).and_then(score);
        if !o.quiet {
            eprintln!(
                "orient-sweep: full run of {}: score {}",
                w.label,
                fmt(sc.as_ref().map(|s| s.total), 2)
            );
        }
        full_runs.push(FullRun {
            label: w.label.clone(),
            screen_rank: rank0 + 1,
            dir: rel,
            up: w.up.clone(),
            rotate_z_deg: w.rotate_z_deg,
            metrics: metrics_w,
            score: sc,
            error,
            renders: rend,
            seconds: t.elapsed().as_secs_f64(),
        });
    }
    let (recommended, no_clear_winner) = decide(&full_runs, winner.as_ref().map(|w| &w.label));
    if let (Some(r), Some(w)) = (&recommended, &winner)
        && r != &w.label
    {
        notes.push(format!(
            "The full runs reorder the top: {r} scores best at full resolution although {} led \
             the screen. The screen could not separate them; prefer the full-run result.",
            w.label
        ));
    }
    if let [a, b] = no_clear_winner.as_slice()
        && let (Some(x), Some(y)) = (
            full_runs.iter().find(|f| &f.label == a),
            full_runs.iter().find(|f| &f.label == b),
        )
    {
        notes.push(tie_note(x, y));
    }
    if full_runs.is_empty()
        && let (Some(w), Some(second)) = (&winner, order.get(1).map(|&i| &cands[i]))
        && let (Some(a), Some(b)) = (&w.score, &second.score)
        && b.total - a.total < SCREEN_CONFIRM_POINTS
    {
        notes.push(format!(
            "Screen only: {} leads {} by {:.2} points, and coarse screen scores can move by about \
             a point at full resolution. Not confirmed; run with --run-top 2 before relying on it.",
            w.label,
            second.label,
            b.total - a.total
        ));
    }
    let sweep = OrientSweep {
        spec: spec_path.display().to_string(),
        name: spec.name.clone(),
        screen: json!({"voxel_mm": voxel, "max_iterations": o.screen_iterations,
            "volume_fraction": spec.volume_fraction, "auto_strengthen": false,
            "overhang": o.overhang}),
        score_formula: SCORE_FORMULA,
        bed_face: o.bed_face.clone(),
        candidates: cands,
        winner: winner.map(|w| w.label),
        ranking,
        full_runs,
        recommended,
        no_clear_winner,
        notes,
        seconds: t0.elapsed().as_secs_f64(),
    };
    write_json(&out.join("orient-sweep.json"), &sweep)?;
    std::fs::write(out.join("orient-sweep.md"), orient_markdown(&sweep))
        .map_err(|e| format!("WRITE orient-sweep.md: {e}"))?;
    Ok(sweep)
}

/// The recommendation: the best full-run score, or none when the best two full
/// runs are within [`TIE_POINTS`] (they are returned instead). With no full
/// runs, the screen winner.
fn decide(full_runs: &[FullRun], screen_winner: Option<&String>) -> (Option<String>, Vec<String>) {
    let mut scored: Vec<&FullRun> = full_runs.iter().filter(|f| f.score.is_some()).collect();
    let total = |f: &FullRun| f.score.as_ref().map_or(f64::INFINITY, |s| s.total);
    scored.sort_by(|a, b| {
        total(a)
            .total_cmp(&total(b))
            .then(a.screen_rank.cmp(&b.screen_rank))
    });
    match scored.as_slice() {
        [] if full_runs.is_empty() => (screen_winner.cloned(), Vec::new()),
        [] => (None, Vec::new()),
        [a, b, ..] if total(b) - total(a) < TIE_POINTS => {
            (None, vec![a.label.clone(), b.label.clone()])
        }
        [a, ..] => (Some(a.label.clone()), Vec::new()),
    }
}

/// Plain words for a tie: what differs between the two parts, so the owner can
/// pick by what matters for this part.
fn tie_note(a: &FullRun, b: &FullRun) -> String {
    let (Some(ma), Some(mb)) = (&a.metrics, &b.metrics) else {
        return String::new();
    };
    let mut d = Vec::new();
    let pair = |n: &str, x: Option<f64>, y: Option<f64>, digits: usize, unit: &str| {
        format!(
            "{n} {} {}{unit} vs {} {}{unit}",
            a.label,
            fmt(x, digits),
            b.label,
            fmt(y, digits)
        )
    };
    d.push(pair(
        "overhang area",
        ma.overhang_mm2,
        mb.overhang_mm2,
        0,
        " mm2",
    ));
    d.push(pair(
        "support column",
        ma.support_column_cm3,
        mb.support_column_cm3,
        1,
        " cm3",
    ));
    d.push(pair(
        "interlayer SF",
        ma.sf_interlayer,
        mb.sf_interlayer,
        1,
        "",
    ));
    d.push(pair(
        "print time with supports",
        Some(ma.print_time_h),
        Some(mb.print_time_h),
        2,
        " h",
    ));
    for (r, m) in [(a, ma), (b, mb)] {
        if !m.holes_needing_bridging.is_empty() {
            d.push(format!(
                "{} prints {} horizontal (bridging or support inside the bore)",
                r.label,
                m.holes_needing_bridging.join(", ")
            ));
        }
    }
    format!(
        "No clear winner: {} and {} are within {TIE_POINTS} points at full resolution ({} vs {}). \
         They differ on: {}. Pick by what matters for this part.",
        a.label,
        b.label,
        fmt(a.score.as_ref().map(|s| s.total), 2),
        fmt(b.score.as_ref().map(|s| s.total), 2),
        d.join("; ")
    )
}

fn dir_name(up: &str, rz: i32) -> String {
    format!(
        "up{}{}-rz{rz}",
        if up.starts_with('-') { "m" } else { "p" },
        up.trim_start_matches(['+', '-'])
    )
}

/// Plain words: why the winner beat the runner-up.
fn explain(w: &OrientCandidate, second: &OrientCandidate) -> String {
    let (Some(a), Some(b)) = (&w.score, &second.score) else {
        return String::new();
    };
    let terms = [
        ("print time", a.print_time, b.print_time),
        (
            "supported (overhang) surface",
            a.supported_surface,
            b.supported_surface,
        ),
        ("interlayer use", a.interlayer, b.interlayer),
        (
            "strength shortfall",
            a.strength_shortfall,
            b.strength_shortfall,
        ),
        ("small bed contact", a.small_bed, b.small_bed),
        (
            "horizontal holes over 8 mm",
            a.bridging_holes,
            b.bridging_holes,
        ),
    ];
    let mut gains: Vec<_> = terms.iter().map(|(n, x, y)| (*n, y - x)).collect();
    gains.sort_by(|p, q| q.1.total_cmp(&p.1));
    let lead: Vec<String> = gains
        .iter()
        .filter(|g| g.1 > 0.005)
        .map(|g| format!("{} ({:+.2} points)", g.0, -g.1))
        .collect();
    let lose: Vec<String> = gains
        .iter()
        .filter(|g| g.1 < -0.005)
        .map(|g| format!("{} ({:+.2})", g.0, -g.1))
        .collect();
    format!(
        "{} beats {} by {:.2} points{}{}.",
        w.label,
        second.label,
        b.total - a.total,
        if lead.is_empty() {
            String::new()
        } else {
            format!(", mainly on {}", lead.join(", "))
        },
        if lose.is_empty() {
            String::new()
        } else {
            format!("; it is worse on {}", lose.join(", "))
        }
    )
}

fn score_terms(s: &Score) -> String {
    format!(
        "{:.2} / {:.2} / {:.2} / {:.2} / {:.0} / {:.0}",
        s.print_time,
        s.supported_surface,
        s.interlayer,
        s.strength_shortfall,
        s.small_bed,
        s.bridging_holes
    )
}

fn recommendation_line(s: &OrientSweep) -> String {
    match (&s.recommended, s.no_clear_winner.as_slice()) {
        (Some(r), _) => format!("Recommended: **{r}**."),
        (None, [a, b]) => format!(
            "No clear winner: **{a}** and **{b}** are within {TIE_POINTS} points; the notes above \
             list how they differ."
        ),
        _ => "No recommendation: no full run produced a scored part.".into(),
    }
}

fn orient_markdown(s: &OrientSweep) -> String {
    let mut md = format!(
        "# Orientation sweep: {}\n\nSpec: `{}`. Generated by `gendesign orient-sweep`.\n\n",
        s.name, s.spec
    );
    md += &format!("Score: {}.\n\n", s.score_formula);
    if let Some(f) = &s.bed_face {
        md += &format!("Only orientations with `{f}` face-down on the bed are allowed.\n\n");
    }
    md += "| Rank | Orientation | Score | Time / overhang / Z / shortfall / bed / holes | SF (in-plane, Z) | \
           Overhang mm2 | Support column cm3 | Bed mm2 | Print h (with supports) | Mass g | Notes |\n\
           |---|---|---|---|---|---|---|---|---|---|---|\n";
    let mut rows: Vec<&OrientCandidate> = s.candidates.iter().collect();
    rows.sort_by_key(|c| c.rank.unwrap_or(usize::MAX));
    for c in rows {
        let m = c.metrics.as_ref();
        let mut notes = Vec::new();
        if c.is_spec_orientation {
            notes.push("spec orientation".to_string());
        }
        if let Some(r) = &c.reason {
            notes.push(r.clone());
        }
        if let Some(m) = m {
            if !m.holes_needing_bridging.is_empty() {
                notes.push(format!("bridging: {}", m.holes_needing_bridging.join(", ")));
            }
            if let Some(g) = &m.governing {
                notes.push(format!("governing {g}"));
            }
        }
        md += &format!(
            "| {} | {} | {} | {} | {} ({}, {}) | {} | {} | {} | {} | {} | {} |\n",
            c.rank.map_or("-".into(), |r| r.to_string()),
            c.label,
            fmt(c.score.as_ref().map(|s| s.total), 2),
            c.score.as_ref().map_or("-".into(), score_terms),
            fmt(m.and_then(|m| m.sf_achieved), 2),
            fmt(m.and_then(|m| m.sf_in_plane), 2),
            fmt(m.and_then(|m| m.sf_interlayer), 2),
            fmt(m.and_then(|m| m.overhang_mm2), 0),
            fmt(m.and_then(|m| m.support_column_cm3), 1),
            fmt(m.and_then(|m| m.bed_contact_mm2), 0),
            fmt(m.map(|m| m.print_time_h), 2),
            fmt(m.map(|m| m.mass_g), 1),
            notes.join("; ")
        );
    }
    md += "\n";
    for n in &s.notes {
        md += &format!("- {n}\n");
    }
    md += "\n## Screen renders (orange: overhang steeper than 45 degrees)\n\n";
    for c in s.candidates.iter().filter(|c| !c.renders.is_empty()) {
        md += &format!(
            "**{}** (rank {})\n\n{}\n\n",
            c.label,
            c.rank.map_or("-".into(), |r| r.to_string()),
            c.renders
                .iter()
                .map(|r| format!("![{} {r}]({r})", c.label))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    if !s.full_runs.is_empty() {
        md += &format!(
            "## Full-resolution runs of the top {}\n\n{}\n\n| Orientation | \
             Screen rank | Score | Time / overhang / Z / shortfall / bed / holes | Verdict | SF \
             (in-plane, Z) | Overhang mm2 | Support column cm3 | Bed mm2 | Print h (with supports) | \
             Mass g |\n|---|---|---|---|---|---|---|---|---|---|---|\n",
            s.full_runs.len(),
            recommendation_line(s)
        );
        for w in &s.full_runs {
            let m = w.metrics.as_ref();
            md += &format!(
                "| {} | {} | {} | {} | {} | {} ({}, {}) | {} | {} | {} | {} | {} |\n",
                w.label,
                w.screen_rank,
                fmt(w.score.as_ref().map(|s| s.total), 2),
                w.score.as_ref().map_or("-".into(), score_terms),
                m.map_or_else(
                    || format!("error: {}", w.error.as_deref().unwrap_or("-")),
                    |m| m.verdict.clone()
                ),
                fmt(m.and_then(|m| m.sf_achieved), 2),
                fmt(m.and_then(|m| m.sf_in_plane), 2),
                fmt(m.and_then(|m| m.sf_interlayer), 2),
                fmt(m.and_then(|m| m.overhang_mm2), 0),
                fmt(m.and_then(|m| m.support_column_cm3), 1),
                fmt(m.and_then(|m| m.bed_contact_mm2), 0),
                fmt(m.map(|m| m.print_time_h), 2),
                fmt(m.map(|m| m.mass_g), 1),
            );
        }
        md += "\n";
        for w in &s.full_runs {
            md += &format!(
                "**{}** (full run, `{}/`)\n\n{}\n\n",
                w.label,
                w.dir,
                w.renders
                    .iter()
                    .map(|r| format!("![{} full {r}]({r})", w.label))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
    }
    md
}

// -------------------------------------------------------------------- variants

pub fn variants_usage() -> &'static str {
    "usage: gendesign variants --spec SPEC_JSON --out DIR --vf 0.10,0.15,0.20,0.25 \
     [--overhang spec|off|on|on:ANGLE|both] [--strengthen] [--threads N] \
     [--solver jacobi|gmg|auto|cuda] [--progress] [--quiet]  (one full generate per volume fraction \
     and overhang setting, at the spec's resolution, then a gallery: index.html, index.md and \
     variants.json with mass, SF achieved, max displacement, overhang area, print time and \
     renders; auto-strengthen is off unless --strengthen, so each variant keeps its volume \
     fraction and one below the SF target is shown as part.rejected.stl, not written as \
     part.stl; see crates/topopt/SPEC.md)"
}

#[derive(Clone, Debug, Serialize)]
pub struct Variant {
    pub label: String,
    pub volume_fraction: f64,
    pub overhang: Overhang,
    pub overhang_filter_on: bool,
    pub dir: String,
    pub metrics: Option<PartMetrics>,
    pub error: Option<String>,
    pub renders: Vec<String>,
    pub seconds: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Gallery {
    pub spec: String,
    pub name: String,
    pub strengthen: bool,
    pub variants: Vec<Variant>,
    /// The lightest variant that passes its strength target.
    pub lightest_passing: Option<String>,
    pub notes: Vec<String>,
    pub seconds: f64,
}

#[derive(Clone, Debug)]
pub struct VariantOptions {
    pub volume_fractions: Vec<f64>,
    pub overhang: Vec<Overhang>,
    pub strengthen: bool,
    pub run: RunOptions,
    pub quiet: bool,
}

pub fn variants_cli(args: &[String]) -> Result<(), String> {
    let usage = variants_usage();
    let a = Args::parse(args, &["--strengthen", "--progress", "--quiet"], usage)?;
    a.check(
        &[
            "--spec",
            "--out",
            "--vf",
            "--overhang",
            "--strengthen",
            "--threads",
            "--solver",
            "--progress",
            "--quiet",
        ],
        usage,
    )?;
    let (Some(spec), Some(out), Some(vf)) = (a.get("--spec"), a.get("--out"), a.get("--vf")) else {
        return Err(usage.into());
    };
    let volume_fractions = vf
        .split(',')
        .map(|v| {
            v.trim()
                .parse::<f64>()
                .ok()
                .filter(|x| *x > 0.0 && *x <= 1.0)
                .ok_or_else(|| format!("VARIANTS_VF_INVALID: {v} (0 < vf <= 1)"))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let overhang = match a.get("--overhang").unwrap_or("spec") {
        "both" => vec![Overhang::Off, Overhang::On(45.0)],
        s => vec![Overhang::parse(s)?],
    };
    let opts = VariantOptions {
        volume_fractions,
        overhang,
        strengthen: a.has("--strengthen"),
        run: RunOptions {
            threads: a.number("--threads", "THREADS_INVALID")?.unwrap_or(0),
            progress: a.has("--progress"),
            solver: a.get("--solver").map(SolverKind::parse).transpose()?,
            keep_rejected: true,
        },
        quiet: a.has("--quiet"),
    };
    let g = variants(Path::new(spec), Path::new(out), &opts)?;
    println!(
        "{}: {} variants; lightest passing: {}; gallery {}",
        g.name,
        g.variants.len(),
        g.lightest_passing.as_deref().unwrap_or("none"),
        Path::new(out).join("index.html").display()
    );
    Ok(())
}

pub fn variants(spec_path: &Path, out: &Path, o: &VariantOptions) -> Result<Gallery, String> {
    let t0 = Instant::now();
    let (base, spec_v) = read_spec(spec_path)?;
    let spec = Spec::from_json(&spec_v.to_string())?;
    if o.volume_fractions.is_empty() || o.overhang.is_empty() {
        return Err("VARIANTS_EMPTY: give at least one volume fraction".into());
    }
    std::fs::create_dir_all(out).map_err(|e| format!("OUT_DIR {}: {e}", out.display()))?;
    let mut list = Vec::new();
    for &oh in &o.overhang {
        for &vf in &o.volume_fractions {
            let t = Instant::now();
            let label = format!("vf{vf:.2}{}", oh.suffix());
            let mut v = spec_v.clone();
            v["name"] = json!(format!("{}-{label}", spec.name));
            v["volume_fraction"] = json!(vf);
            if !o.strengthen {
                object(&mut v, "strength")?;
                v["strength"]["auto_strengthen"] = json!(false);
            }
            oh.apply(&mut v)?;
            let dir = out.join(&label);
            if !o.quiet {
                eprintln!("variants {label}: generating into {}", dir.display());
            }
            let (metrics_v, error) = match run_derived(&v, &base, &dir, &o.run) {
                Ok(report) => (Some(metrics(&report, &dir)), None),
                Err(e) => (None, Some(e)),
            };
            let seconds = t.elapsed().as_secs_f64();
            if !o.quiet {
                eprintln!(
                    "variants {label}: {} ({:.0} s)",
                    match (&metrics_v, &error) {
                        (Some(m), _) => format!(
                            "{}, SF {}, {:.1} g, overhang {} mm2",
                            m.verdict,
                            fmt(m.sf_achieved, 2),
                            m.mass_g,
                            fmt(m.overhang_mm2, 0)
                        ),
                        (None, Some(e)) => format!("error: {e}"),
                        _ => String::new(),
                    },
                    seconds
                );
            }
            list.push(Variant {
                label: label.clone(),
                volume_fraction: vf,
                overhang: oh,
                overhang_filter_on: spec_overhang_on(&v),
                dir: label,
                metrics: metrics_v,
                error,
                renders: Vec::new(),
                seconds,
            });
        }
    }
    // Renders on one scale per view, so sizes compare by eye.
    let views = [render::ISO_FRONT, render::ISO_BACK, render::BELOW];
    let meshes: Vec<Option<TriMesh>> = list
        .iter()
        .map(|v| {
            v.metrics
                .as_ref()
                .and_then(|m| read_part(&out.join(&v.dir), m))
        })
        .collect();
    let present: Vec<&TriMesh> = meshes.iter().flatten().collect();
    let frames: Vec<Option<[f64; 4]>> = views.iter().map(|v| render::frame(&present, v)).collect();
    for (v, m) in list.iter_mut().zip(&meshes) {
        if let Some(mesh) = m {
            v.renders = renders(mesh, &views, Some(&frames), &out.join(&v.dir))?
                .into_iter()
                .map(|r| format!("{}/{r}", v.dir))
                .collect();
        }
    }
    let lightest_passing = list
        .iter()
        .filter(|v| v.metrics.as_ref().is_some_and(|m| m.verdict == "pass"))
        .min_by(|a, b| {
            let (ma, mb) = (
                a.metrics.as_ref().map_or(f64::INFINITY, |m| m.mass_g),
                b.metrics.as_ref().map_or(f64::INFINITY, |m| m.mass_g),
            );
            ma.total_cmp(&mb)
        })
        .map(|v| v.label.clone());
    let notes = vec![
        format!(
            "Each variant is an ordinary generate run of the spec with only the volume fraction \
             (and the overhang filter) changed; its spec.json reproduces it. Auto-strengthen is {}.",
            if o.strengthen {
                "as in the spec, so a light variant may end heavier than its volume fraction"
            } else {
                "off, so each variant keeps its volume fraction; one below the SF target is kept \
                 as part.rejected.stl and is not a printable result"
            }
        ),
        "Max displacement is the strength reanalysis of the part as written (binary voxels), \
         max over load cases and support sets; the per-case max |u| in report.json's summary \
         is the optimizer's figure for its final gray-field design, so it differs. Print \
         time is volume plus 15% of the support column under 45-degree overhangs, at 9 mm3/s; \
         report.json's print_time_estimate_h leaves the supports out. Slice to know."
            .into(),
        "Weakest spot names the load case and the support set (the faces that hold the part \
         in that check) where the safety factor is lowest."
            .into(),
        "Renders: flat-shaded triangles, one scale per view across variants; orange faces are \
         overhangs steeper than 45 degrees from vertical."
            .into(),
    ];
    let g = Gallery {
        spec: spec_path.display().to_string(),
        name: spec.name.clone(),
        strengthen: o.strengthen,
        variants: list,
        lightest_passing,
        notes,
        seconds: t0.elapsed().as_secs_f64(),
    };
    write_json(&out.join("variants.json"), &g)?;
    std::fs::write(out.join("index.md"), gallery_markdown(&g))
        .map_err(|e| format!("WRITE index.md: {e}"))?;
    std::fs::write(out.join("index.html"), gallery_html(&g))
        .map_err(|e| format!("WRITE index.html: {e}"))?;
    Ok(g)
}

fn variant_cells(v: &Variant) -> [String; 10] {
    let m = v.metrics.as_ref();
    [
        v.label.clone(),
        if v.overhang_filter_on { "on" } else { "off" }.into(),
        m.map_or(
            v.error
                .clone()
                .map_or("-".into(), |e| format!("error: {e}")),
            |m| {
                if m.verdict == "fail" {
                    "below target (not written)".into()
                } else {
                    m.verdict.clone()
                }
            },
        ),
        fmt(m.map(|m| m.mass_g), 1),
        match m {
            Some(m) => format!(
                "{} (in-plane {}, Z {})",
                fmt(m.sf_achieved, 2),
                fmt(m.sf_in_plane, 2),
                fmt(m.sf_interlayer, 2)
            ),
            None => "-".into(),
        },
        fmt(m.and_then(|m| m.max_displacement_mm), 3),
        fmt(m.and_then(|m| m.overhang_mm2), 0),
        fmt(m.and_then(|m| m.support_column_cm3), 1),
        fmt(m.map(|m| m.print_time_h), 2),
        m.and_then(|m| m.governing.clone()).unwrap_or_default(),
    ]
}

const GALLERY_HEAD: [&str; 10] = [
    "Variant",
    "Overhang filter",
    "Verdict",
    "Mass g",
    "SF achieved",
    "Max displacement mm (worst case)",
    "Overhang mm2",
    "Support column cm3",
    "Print h (with supports)",
    "Weakest spot",
];

fn gallery_markdown(g: &Gallery) -> String {
    let mut md = format!(
        "# Variants: {}\n\nSpec: `{}`. Generated by `gendesign variants`. Lightest passing: {}.\n\n",
        g.name,
        g.spec,
        g.lightest_passing.as_deref().unwrap_or("none")
    );
    md += &format!("| {} |\n|{}\n", GALLERY_HEAD.join(" | "), "---|".repeat(10));
    for v in &g.variants {
        md += &format!("| {} |\n", variant_cells(v).join(" | "));
    }
    md += "\n";
    for n in &g.notes {
        md += &format!("- {n}\n");
    }
    md += "\n";
    for v in &g.variants {
        md += &format!(
            "**{}**\n\n{}\n\n",
            v.label,
            v.renders
                .iter()
                .map(|r| format!("![{} {r}]({r})", v.label))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }
    md
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn gallery_html(g: &Gallery) -> String {
    let mut h = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>Variants: {name}</title><style>\
         body{{font-family:system-ui,sans-serif;margin:16px;background:#fff;color:#222}}\
         table{{border-collapse:collapse;font-size:14px}}td,th{{border:1px solid #ccc;padding:4px 8px;text-align:left}}\
         .grid{{display:flex;flex-wrap:wrap;gap:16px}}.card{{border:1px solid #ddd;padding:8px;max-width:100%}}\
         .card img{{width:280px;max-width:100%;height:auto}}.fail{{color:#a40}}</style></head><body>\n\
         <h1>Variants: {name}</h1><p>Spec <code>{spec}</code>. Lightest passing: <b>{best}</b>.</p>\n<table><tr>",
        name = esc(&g.name),
        spec = esc(&g.spec),
        best = esc(g.lightest_passing.as_deref().unwrap_or("none"))
    );
    for c in GALLERY_HEAD {
        h += &format!("<th>{}</th>", esc(c));
    }
    h += "</tr>\n";
    for v in &g.variants {
        h += "<tr>";
        for c in variant_cells(v) {
            h += &format!("<td>{}</td>", esc(&c));
        }
        h += "</tr>\n";
    }
    h += "</table>\n<ul>";
    for n in &g.notes {
        h += &format!("<li>{}</li>", esc(n));
    }
    h += "</ul>\n<div class=\"grid\">\n";
    for v in &g.variants {
        let m = v.metrics.as_ref();
        let fail = m.is_some_and(|m| m.verdict != "pass");
        h += &format!(
            "<div class=\"card\"><h3{}>{} — {}</h3>",
            if fail { " class=\"fail\"" } else { "" },
            esc(&v.label),
            esc(&m.map_or("no part".into(), |m| format!(
                "{:.1} g, SF {}, {}",
                m.mass_g,
                fmt(m.sf_achieved, 2),
                if m.verdict == "pass" {
                    "pass"
                } else {
                    "below target"
                }
            )))
        );
        for r in &v.renders {
            h += &format!(
                "<img src=\"{}\" alt=\"{} {}\">",
                esc(r),
                esc(&v.label),
                esc(r)
            );
        }
        h += "</div>\n";
    }
    h += "</div></body></html>\n";
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overhang_option_parses() {
        assert_eq!(Overhang::parse("on").ok(), Some(Overhang::On(45.0)));
        assert_eq!(Overhang::parse("on:40").ok(), Some(Overhang::On(40.0)));
        assert_eq!(Overhang::parse("off").ok(), Some(Overhang::Off));
        assert!(Overhang::parse("maybe").is_err());
        let mut v = json!({"optimizer": {"overhang_filter": {"enabled": true}}});
        Overhang::Off.apply(&mut v).ok();
        assert!(!spec_overhang_on(&v));
        Overhang::On(45.0).apply(&mut v).ok();
        assert!(spec_overhang_on(&v));
    }

    fn full(label: &str, rank: usize, total: Option<f64>) -> FullRun {
        FullRun {
            label: label.into(),
            screen_rank: rank,
            dir: String::new(),
            up: "+Z".into(),
            rotate_z_deg: 0,
            metrics: None,
            score: total.map(|t| Score {
                total: t,
                print_time: 0.0,
                supported_surface: 0.0,
                interlayer: 0.0,
                strength_shortfall: 0.0,
                small_bed: 0.0,
                bridging_holes: 0.0,
            }),
            error: None,
            renders: Vec::new(),
            seconds: 0.0,
        }
    }

    #[test]
    fn close_full_runs_are_a_tie() {
        let w = "+Y@0".to_string();
        // Clear winner, whichever led the screen.
        let r = decide(
            &[full("+Y@0", 1, Some(3.0)), full("+Z@0", 2, Some(2.0))],
            Some(&w),
        );
        assert_eq!(r, (Some("+Z@0".into()), vec![]));
        // Within the band: no winner, both named, best first.
        let r = decide(
            &[full("+Y@0", 1, Some(2.85)), full("+Z@0", 2, Some(2.45))],
            Some(&w),
        );
        assert_eq!(r, (None, vec!["+Z@0".into(), "+Y@0".into()]));
        // A run without a score drops out; one scored run is the answer.
        let r = decide(
            &[full("+Y@0", 1, None), full("+Z@0", 2, Some(2.45))],
            Some(&w),
        );
        assert_eq!(r, (Some("+Z@0".into()), vec![]));
        // No full runs: the screen winner.
        assert_eq!(decide(&[], Some(&w)), (Some(w.clone()), vec![]));
        assert_eq!(decide(&[full("+Y@0", 1, None)], Some(&w)), (None, vec![]));
    }

    #[test]
    fn dir_names_are_plain() {
        assert_eq!(dir_name("+Y", 0), "uppY-rz0");
        assert_eq!(dir_name("-Z", 90), "upmZ-rz90");
    }
}
