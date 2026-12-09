//! `gendesign generate --spec S --out DIR [--threads N]`.
use crate::exact_output::{self, ExactInput};
use crate::extract;
use crate::grid::CellClass;
use crate::optimize::{HistoryRow, Optimizer, ResumeState, RunState};
use crate::printability;
use crate::problem::{self, Problem, Setup};
use crate::report::{self, AttemptSummary, CaseResult, PartReport, Report, StrengthBlock, Timing};
use crate::solver::{SolverBackend, SolverKind};
use crate::spec::Spec;
use crate::strength;
use crate::vti::{self, CellField};
use std::path::Path;
use std::time::Instant;

fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(path, text + "\n").map_err(|e| format!("WRITE {}: {e}", path.display()))
}

/// Checkpoint `GDTOCKP2`, little-endian: iteration (u64), beta (f64), at_beta
/// (u64), OC lambda (f64, NaN if none), case count m (u64), case normalizers
/// (m x f64), cell count n (u64), then x, per-cell move limits and previous
/// steps (3 x n x f64). The warm-start displacements are not stored; a
/// resume starts its solves cold.
pub fn write_checkpoint(path: &Path, st: &RunState) -> Result<(), String> {
    let n = st.x.len();
    let mut b = Vec::with_capacity(64 + 8 * (st.normalizers.len() + 3 * n));
    b.extend_from_slice(b"GDTOCKP2");
    b.extend_from_slice(&(st.iteration as u64).to_le_bytes());
    b.extend_from_slice(&st.beta.to_le_bytes());
    b.extend_from_slice(&(st.at_beta as u64).to_le_bytes());
    b.extend_from_slice(&st.lambda.unwrap_or(f64::NAN).to_le_bytes());
    b.extend_from_slice(&(st.normalizers.len() as u64).to_le_bytes());
    for v in st.normalizers {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(&(n as u64).to_le_bytes());
    for field in [st.x, st.moves, st.prev_step] {
        for v in field {
            b.extend_from_slice(&v.to_le_bytes());
        }
    }
    let tmp = path.with_extension("bin.tmp");
    std::fs::write(&tmp, b).map_err(|e| format!("CHECKPOINT_WRITE {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("CHECKPOINT_RENAME {}: {e}", path.display()))
}

/// Default worker count: all cores, at most 8 (small grids gain nothing from
/// more, and the machine is often shared).
pub const DEFAULT_MAX_THREADS: usize = 8;

pub fn usage() -> &'static str {
    "usage: gendesign generate --spec SPEC_JSON --out NEW_OR_EXISTING_DIR [--threads N] \
     [--solver jacobi|gmg|auto|cuda] [--quiet]  (box or mesh-body spec, see crates/topopt/SPEC.md; \
     mesh bodies write part.stl and part.3mf at CAD accuracy, or nothing if a check or the \
     strength check fails (strength.auto_strengthen reruns at a higher volume fraction first); \
     report.json carries the strength verdict and a printability report; material: preset, \
     datasheet or a material-tune-beam file; --threads 0 = min(cores, 8); --solver overrides the \
     spec's solver, default auto)"
}

/// Parse CLI arguments after the subcommand name and run.
pub fn cli(args: &[String]) -> Result<(), String> {
    let mut spec = None;
    let mut out = None;
    let mut threads = 0usize;
    let mut quiet = false;
    let mut solver = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--spec" => {
                spec = args.get(i + 1).cloned();
                i += 2;
            }
            "--out" => {
                out = args.get(i + 1).cloned();
                i += 2;
            }
            "--threads" => {
                threads = args
                    .get(i + 1)
                    .and_then(|v| v.parse().ok())
                    .ok_or("GENERATE_THREADS_INVALID")?;
                i += 2;
            }
            "--solver" => {
                solver = Some(SolverKind::parse(
                    args.get(i + 1).map(String::as_str).unwrap_or_default(),
                )?);
                i += 2;
            }
            "--quiet" => {
                quiet = true;
                i += 1;
            }
            _ => return Err(usage().into()),
        }
    }
    let (Some(spec), Some(out)) = (spec, out) else {
        return Err(usage().into());
    };
    let report = generate_with(Path::new(&spec), Path::new(&out), threads, !quiet, solver)?;
    println!("{}", report.summary);
    if let Some(st) = &report.strength
        && st.verdict == "fail"
    {
        return Err(format!(
            "GENERATE_STRENGTH_FAILED: {}{}; see report.json",
            st.message,
            st.hint
                .as_ref()
                .map(|h| format!(". Hint: {h}"))
                .unwrap_or_default()
        ));
    }
    if !report.part.written {
        if let Some(x) = &report.exact_output {
            return Err(format!(
                "GENERATE_PART_CHECKS_FAILED: part.stl and part.3mf not written; see report.json: {}",
                x.failures.join("; ")
            ));
        }
        return Err("GENERATE_PART_CHECKS_FAILED: part.stl not written; see report.json".into());
    }
    Ok(())
}

pub fn generate(
    spec_path: &Path,
    out: &Path,
    threads: usize,
    progress: bool,
) -> Result<Report, String> {
    generate_with(spec_path, out, threads, progress, None)
}

/// `generate` with an optional solver override (the CLI `--solver`).
pub fn generate_with(
    spec_path: &Path,
    out: &Path,
    threads: usize,
    progress: bool,
    solver: Option<SolverKind>,
) -> Result<Report, String> {
    let text = std::fs::read_to_string(spec_path)
        .map_err(|e| format!("SPEC_READ {}: {e}", spec_path.display()))?;
    // A bare file name has an empty parent, which reads as the current directory.
    let base_dir = match spec_path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    generate_text(
        &text,
        base_dir,
        out,
        &RunOptions {
            threads,
            progress,
            solver,
            keep_rejected: false,
        },
    )
}

/// How a run is driven (the CLI flags, plus what the M5 sweep commands need).
#[derive(Clone, Copy, Debug, Default)]
pub struct RunOptions {
    /// 0 = min(cores, 8).
    pub threads: usize,
    pub progress: bool,
    pub solver: Option<SolverKind>,
    /// A part that fails the strength check is kept as `part.rejected.stl`
    /// instead of being deleted (the gallery and the orientation sweep show
    /// it). `generate` never sets it.
    pub keep_rejected: bool,
}

/// A part below the strength target, kept only with `keep_rejected`.
pub const REJECTED_STL: &str = "part.rejected.stl";

/// Run a spec given as text; relative mesh paths resolve against `base_dir`.
pub fn generate_text(
    text: &str,
    base_dir: &Path,
    out: &Path,
    opts: &RunOptions,
) -> Result<Report, String> {
    generate_text_with_hooks(text, base_dir, out, opts, &mut NoHooks)
}

/// Identities a resume must match (M4): the inputs, the grid, the solver
/// backend and the algorithm. Threads are not part of them: a run is
/// byte-identical at any thread count.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Identities {
    /// SHA-256 of the spec JSON and of every mesh body file it reads.
    pub study: String,
    /// Grid dimensions, spacing, origin and the SHA-256 of the cell classes.
    pub grid: String,
    /// The resolved linear solver ("jacobi" or "gmg").
    pub backend: String,
    /// Crate version, checkpoint format, optimizer revision and the hash of
    /// the optimizer sources ([`optimizer_source_hash`]).
    pub algorithm: String,
}

/// Bumped whenever the optimization loop changes what a checkpoint means.
pub const ALGORITHM_REVISION: &str = "topopt-oc-simp-heaviside-r1";

/// The sources that decide what an optimizer state means and how it evolves.
/// Their hash is part of the algorithm identity, so a build with any change to
/// them (even a comment) refuses to resume an older checkpoint, without anyone
/// having to remember [`ALGORITHM_REVISION`].
const OPTIMIZER_SOURCES: &[&[u8]] = &[
    include_bytes!("am_filter.rs"),
    include_bytes!("bc.rs"),
    include_bytes!("classify.rs"),
    include_bytes!("classify_mesh.rs"),
    include_bytes!("filter.rs"),
    include_bytes!("gmg.rs"),
    include_bytes!("cuda.rs"),
    include_bytes!("grid.rs"),
    include_bytes!("ke.rs"),
    include_bytes!("material.rs"),
    include_bytes!("oc.rs"),
    include_bytes!("operator.rs"),
    include_bytes!("optimize.rs"),
    include_bytes!("problem.rs"),
    include_bytes!("projection.rs"),
    include_bytes!("run.rs"),
    include_bytes!("selector.rs"),
    include_bytes!("solver.rs"),
    include_bytes!("spec.rs"),
];

/// First 16 hex digits of the SHA-256 over [`OPTIMIZER_SOURCES`].
pub fn optimizer_source_hash() -> String {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    for s in OPTIMIZER_SOURCES {
        h.update((s.len() as u64).to_le_bytes());
        h.update(s);
    }
    format!("{:x}", h.finalize())[..16].to_string()
}

/// Where a resumed run continues: the auto-strengthen attempt, its volume
/// fraction target and the optimizer state of the checkpoint.
#[derive(Clone, Debug)]
pub struct Resume {
    pub attempt: usize,
    pub volume_fraction: f64,
    pub state: ResumeState,
}

/// What a hook sees after each optimizer iteration.
pub struct IterationContext<'a> {
    pub problem: &'a Problem,
    pub attempt: usize,
    pub volume_fraction: f64,
    pub row: &'a HistoryRow,
    pub state: &'a RunState<'a>,
    /// `checkpoint.bin` was (re)written for this iteration.
    pub checkpoint_written: bool,
}

/// Observers of a run (the M4 generation worker). The default hooks do
/// nothing, so `generate` is unchanged.
pub trait RunHooks {
    /// Called once the problem is set up; may return a checkpoint to continue.
    fn start(&mut self, _ids: &Identities) -> Result<Option<Resume>, String> {
        Ok(None)
    }
    /// After an iteration; false stops the run (a checkpoint of this
    /// iteration is written first, and the run fails with [`STOPPED`]).
    fn iteration(&mut self, _ctx: &IterationContext) -> bool {
        true
    }
    /// The optimization of an attempt finished; extraction and the strength
    /// check follow.
    fn optimized(&mut self, _attempt: usize) {}
}

/// Error of a run a hook stopped.
pub const STOPPED: &str = "GENERATE_STOPPED";

struct NoHooks;
impl RunHooks for NoHooks {}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    format!("{:x}", sha2::Sha256::digest(bytes))
}

fn identities(
    spec: &Spec,
    base_dir: &Path,
    problem: &Problem,
    backend: SolverKind,
) -> Result<Identities, String> {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    h.update(serde_json::to_vec(spec).map_err(|e| e.to_string())?);
    for body in spec
        .mesh_design_space
        .iter()
        .chain(&spec.mesh_preserve)
        .chain(&spec.mesh_obstacles)
    {
        let path = base_dir.join(&body.file);
        let bytes =
            std::fs::read(&path).map_err(|e| format!("MESH_READ {}: {e}", path.display()))?;
        h.update(body.name.as_bytes());
        h.update(sha2::Sha256::digest(&bytes));
    }
    let g = &problem.grid;
    let classes: Vec<u8> = problem.classes.iter().map(|c| *c as u8).collect();
    Ok(Identities {
        study: format!("{:x}", h.finalize()),
        grid: format!(
            "{}x{}x{} h={:?} origin={:?} classes={}",
            g.nx,
            g.ny,
            g.nz,
            g.h_mm,
            g.origin_mm,
            sha256_hex(&classes)
        ),
        backend: backend.as_str().into(),
        algorithm: format!(
            "gendesign-topopt/{} GDTOCKP2 {ALGORITHM_REVISION} src={}",
            env!("CARGO_PKG_VERSION"),
            optimizer_source_hash()
        ),
    })
}

/// Read a `GDTOCKP2` checkpoint back (the history is left empty).
pub fn read_checkpoint(path: &Path) -> Result<ResumeState, String> {
    let b = std::fs::read(path).map_err(|e| format!("CHECKPOINT_READ {}: {e}", path.display()))?;
    let bad = || "CHECKPOINT_INVALID".to_string();
    if b.len() < 48 || &b[..8] != b"GDTOCKP2" {
        return Err(bad());
    }
    let mut at = 8;
    let mut word = || -> Result<[u8; 8], String> {
        let w: [u8; 8] = b
            .get(at..at + 8)
            .and_then(|s| s.try_into().ok())
            .ok_or_else(bad)?;
        at += 8;
        Ok(w)
    };
    let iteration = u64::from_le_bytes(word()?) as usize;
    let beta = f64::from_le_bytes(word()?);
    let at_beta = u64::from_le_bytes(word()?) as usize;
    let lambda = f64::from_le_bytes(word()?);
    let m = u64::from_le_bytes(word()?) as usize;
    if m > 1024 {
        return Err(bad());
    }
    let normalizers = (0..m)
        .map(|_| word().map(f64::from_le_bytes))
        .collect::<Result<Vec<_>, _>>()?;
    let n = u64::from_le_bytes(word()?) as usize;
    if n.checked_mul(24)
        .is_none_or(|need| b.len() != 8 * (7 + m) + need)
    {
        return Err(bad());
    }
    let mut field = || {
        (0..n)
            .map(|_| word().map(f64::from_le_bytes))
            .collect::<Result<Vec<_>, _>>()
    };
    let x = field()?;
    let moves = field()?;
    let prev_step = field()?;
    Ok(ResumeState {
        iteration,
        beta,
        at_beta,
        lambda: (!lambda.is_nan()).then_some(lambda),
        normalizers,
        x,
        moves,
        prev_step,
        history: Vec::new(),
    })
}

/// [`generate_text`] with hooks (progress, cancellation, resume).
pub fn generate_text_with_hooks(
    text: &str,
    base_dir: &Path,
    out: &Path,
    opts: &RunOptions,
    hooks: &mut (dyn RunHooks + Send),
) -> Result<Report, String> {
    let t0 = Instant::now();
    std::fs::create_dir_all(out).map_err(|e| format!("OUT_DIR {}: {e}", out.display()))?;
    // Outputs of an earlier run must not sit next to this run's files, or next to
    // the error of a spec that does not parse.
    for stale in [
        "part.stl",
        "part.candidate.stl",
        "part.3mf",
        "part.candidate.3mf",
        REJECTED_STL,
        "report.json",
        "history.json",
        "density.vti",
        "checkpoint.bin",
        "checkpoint.bin.tmp",
        "spec.resolved.json",
        "stress.vti",
    ] {
        let f = out.join(stale);
        if f.exists() {
            std::fs::remove_file(&f).map_err(|e| format!("OUT_DIR_CLEAN {}: {e}", f.display()))?;
        }
    }
    let spec = Spec::from_json(text)?;
    let threads = if opts.threads == 0 {
        std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .min(DEFAULT_MAX_THREADS)
    } else {
        opts.threads
    };
    let pool = crate::thread_pool(threads)?;
    let threads_used = pool.current_num_threads();
    pool.install(|| run_in_pool(&spec, base_dir, out, threads_used, opts, t0, hooks))
}

fn run_in_pool(
    spec: &Spec,
    base_dir: &Path,
    out: &Path,
    threads: usize,
    opts: &RunOptions,
    t0: Instant,
    hooks: &mut (dyn RunHooks + Send),
) -> Result<Report, String> {
    let (progress, solver) = (opts.progress, opts.solver);
    let (problem, setup) = problem::build_in(spec, base_dir)?;
    write_json(&out.join("spec.resolved.json"), &setup)?;
    let setup_s = t0.elapsed().as_secs_f64();
    if progress {
        if let Some(x) = &problem.exact {
            let t = &x.timing;
            eprintln!(
                "mesh setup: intake {:.3} s, overlap {:.3} s, classify {:.3} s (scanline {:.3}, triangles {:.3}, distance {:.3}), loads and supports {:.3} s",
                t.intake_s,
                t.overlap_s,
                t.classify.total_s,
                t.classify.scanline_s,
                t.classify.triangle_s,
                t.classify.distance_s,
                t.bc_s
            );
        }
        eprintln!(
            "grid {}x{}x{} ({} cells; design {}, preserve {}, obstacle {}, outside {}), h = {} mm, r = {:.3} mm, {} threads",
            problem.grid.nx,
            problem.grid.ny,
            problem.grid.nz,
            problem.grid.cells(),
            setup.counts.design,
            setup.counts.preserve,
            setup.counts.obstacle,
            setup.counts.outside,
            problem.grid.h_mm,
            problem.filter_radius_mm,
            threads
        );
    }
    let cells = problem.grid.cells();
    let (kind, source) = match (solver, spec.solver) {
        (Some(k), _) => (k, "--solver"),
        (None, Some(k)) => (k, "spec"),
        (None, None) => (SolverKind::Auto, "default"),
    };
    let chosen = kind.resolve(cells);
    let selection = if kind == SolverKind::Auto {
        format!(
            "auto ({source}): {cells} cells {} {} -> {}",
            if chosen == SolverKind::Gmg { ">=" } else { "<" },
            crate::solver::AUTO_GMG_MIN_CELLS,
            chosen.as_str()
        )
    } else {
        format!("{} ({source})", kind.as_str())
    };
    let cfg = strength_config(spec, &problem, &setup)?;
    let exact = problem
        .exact
        .as_ref()
        .is_some_and(|x| x.output == crate::spec::OutputMode::Exact);
    let mut first_opt = Some(Optimizer::new(&problem, kind.backend(cells))?);
    let mut ids = identities(spec, base_dir, &problem, chosen)?;
    if let Some(identity) = first_opt
        .as_ref()
        .and_then(|o| o.backend().checkpoint_identity())
    {
        ids.backend = identity;
    }
    let mut resume = hooks.start(&ids)?;
    let mut vf = problem.volume_fraction;
    let mut x0 = problem.initial_x.clone();
    let mut normalizers: Option<Vec<f64>> = None;
    let mut attempts: Vec<AttemptSummary> = Vec::new();
    let mut attempt_base = 0;
    let mut resumed_note = None;
    if let Some(r) = &resume {
        attempt_base = r.attempt;
        vf = r.volume_fraction;
        normalizers = Some(r.state.normalizers.clone());
        x0 = r.state.x.clone();
        resumed_note = Some(format!(
            "GENERATION_RESUMED: continued from the checkpoint after iteration {} of attempt {} \
             (volume fraction {:.4}); its solves restarted cold, so the result is close to, not \
             bitwise equal to, an uninterrupted run{}",
            r.state.iteration,
            r.attempt,
            r.volume_fraction,
            if r.attempt > 0 {
                format!("; attempts before {} are not listed", r.attempt)
            } else {
                String::new()
            }
        ));
    }
    let mut optimize_total = 0.0;
    let mut strength_total = 0.0;
    let mut extract_total = 0.0;
    let mut update_total = 0.0;
    let mut solve_total = 0.0;
    let mut iterations_total = 0usize;
    // The last part read back (on the bed, welded) and its z shift.
    let mut last_part: Option<(gendesign_meshops::TriMesh, f64)>;
    let (mut report, analysis, verdict, message, hint) = loop {
        let attempt = attempt_base + attempts.len();
        last_part = None;
        let t_attempt = Instant::now();
        let t1 = Instant::now();
        let mut opt = match first_opt.take() {
            Some(opt) => opt,
            None => Optimizer::new(&problem, kind.backend(cells))?,
        };
        if opt
            .backend()
            .checkpoint_identity()
            .is_some_and(|id| id != ids.backend)
        {
            return Err("SOLVER_IDENTITY_CHANGED".into());
        }
        opt.set_volume_target(vf);
        if let Some(n) = &normalizers {
            opt.set_normalizers(n.clone());
        }
        let solver_description = opt.backend().description();
        if progress {
            if attempt == 0 {
                eprintln!("solver: {solver_description}; {selection}");
            } else {
                eprintln!(
                    "auto-strengthen attempt {attempt}: volume fraction {vf:.4}, warm start, beta \
                     schedule restarted"
                );
            }
        }
        let every = problem.params.checkpoint_every;
        let ckpt = out.join("checkpoint.bin");
        let mut ckpt_err = None;
        let resume_state = resume.take().map(|r| r.state);
        let problem_ref = &problem;
        let outcome = opt.run_controlled(x0.clone(), resume_state, |row: &HistoryRow, st: &RunState| {
            if progress {
                eprintln!(
                    "it {:4} beta {:5.1} obj {:.6e} vf {:.4} gray {:.3} change {:.4} phys {:.4} oc {} pcg {:?} solve {:.2}s t {:.1}s",
                    row.iteration,
                    row.beta,
                    row.objective,
                    row.volume_fraction,
                    row.gray_fraction,
                    row.change,
                    row.change_phys,
                    row.oc_trials,
                    row.pcg_iterations,
                    row.update_s + row.solve_s,
                    row.seconds
                );
            }
            let mut written = false;
            if every > 0 && st.iteration.is_multiple_of(every) {
                match write_checkpoint(&ckpt, st) {
                    Ok(()) => written = true,
                    Err(e) => ckpt_err = Some(e),
                }
            }
            let mut ctx = IterationContext {
                problem: problem_ref,
                attempt,
                volume_fraction: vf,
                row,
                state: st,
                checkpoint_written: written,
            };
            let go_on = hooks.iteration(&ctx);
            if !go_on && !written {
                // Stopping: keep this iteration's state for a resume.
                match write_checkpoint(&ckpt, st) {
                    Ok(()) => {
                        ctx.checkpoint_written = true;
                        hooks.iteration(&ctx);
                    }
                    Err(e) => ckpt_err = Some(e),
                }
            }
            go_on && ckpt_err.is_none()
        });
        if let Some(e) = ckpt_err {
            return Err(e);
        }
        let outcome = outcome.map_err(|e| {
            if e == crate::optimize::STOPPED {
                STOPPED.to_string()
            } else {
                e
            }
        })?;
        hooks.optimized(attempt);
        let optimize_s = t1.elapsed().as_secs_f64();
        optimize_total += optimize_s;
        iterations_total += outcome.iterations;
        normalizers = opt.normalizers().map(<[f64]>::to_vec);
        // After the run: the description and info also count solver recoveries.
        let solver = SolverRecord {
            name: opt.backend().name().to_string(),
            description: opt.backend().description(),
            info: opt.backend().info(),
            warnings: opt.backend().warnings(),
            selection: selection.clone(),
        };
        write_json(&out.join("history.json"), &outcome.history)?;

        // Reactions of the optimizer's final design on the case supports.
        let reactions = {
            let p = &problem.params;
            let scale: Vec<f64> = outcome
                .rho_phys
                .iter()
                .map(|r| p.emin + r.powf(p.penal) * (1.0 - p.emin))
                .collect();
            crate::reactions::case_reports(
                &problem.grid,
                &setup.transform,
                &problem.ke0.k,
                &scale,
                &problem.supports,
                &problem.fixed,
                &problem.cases,
                &opt.u,
            )?
        };
        let t2 = Instant::now();
        let mut report = finish(spec, &problem, &setup, &outcome, out, solver, cfg.gating)?;
        extract_total += t2.elapsed().as_secs_f64();
        report.volume_fraction_target = vf;
        report.reactions = reactions;
        let fe = &outcome.final_eval;
        update_total += outcome.history.iter().map(|r| r.update_s).sum::<f64>() + fe.update_s;
        solve_total += outcome.history.iter().map(|r| r.solve_s).sum::<f64>() + fe.solve_s;

        // Strength reanalysis of the file as written.
        let checks_passed = report.part.written;
        let t3 = Instant::now();
        let analysed = if checks_passed {
            let file = out.join(if cfg.gating {
                exact_output::CANDIDATE_STL
            } else {
                "part.stl"
            });
            let z_shift = report.part.extraction.z_shift_mm;
            Some(
                gendesign_meshops::stl::read_any_file(&file).and_then(|mut mesh| {
                    mesh.weld_exact();
                    last_part = Some((mesh.clone(), z_shift));
                    mesh.translate([0.0, 0.0, -z_shift]);
                    strength::analyse(&strength::StrengthInput {
                        boundary: &problem.boundary,
                        base_grid: &problem.grid,
                        filter_radius_mm: problem.filter_radius_mm,
                        material: &setup.material,
                        target_sf: cfg.target_sf,
                        part: &mesh,
                        solver: kind,
                        max_pcg_iterations: problem.params.max_pcg_iterations,
                        optimizer_compliance_j: Some(&fe.compliance_j),
                        z_shift_mm: z_shift,
                        refinement: None,
                    })
                }),
            )
        } else {
            None
        };
        let strength_s = t3.elapsed().as_secs_f64();
        strength_total += strength_s;
        let (sf, governing, error) = match &analysed {
            Some(Ok(a)) => (Some(a.report.sf_achieved), a.report.governing.clone(), None),
            Some(Err(e)) => (None, None, Some(e.clone())),
            None => (None, None, None),
        };
        if progress {
            match &analysed {
                Some(Ok(a)) => eprintln!(
                    "strength: SF {:.3} (target {}) on a {}x{}x{} grid at h = {} mm in {:.1} s{}",
                    a.report.sf_achieved,
                    cfg.target_sf,
                    a.report.analysis_grid.grid.nx,
                    a.report.analysis_grid.grid.ny,
                    a.report.analysis_grid.grid.nz,
                    a.report.analysis_grid.grid.h_mm,
                    a.report.timing.total_s,
                    a.report
                        .governing
                        .as_ref()
                        .map(|g| format!(", {} in {} on {}", g.mode, g.case, g.supports))
                        .unwrap_or_default()
                ),
                Some(Err(e)) => eprintln!("strength: reanalysis failed: {e}"),
                None => eprintln!("strength: not run (the part failed its checks)"),
            }
        }
        attempts.push(AttemptSummary {
            attempt,
            volume_fraction_target: vf,
            volume_fraction: fe.volume_fraction,
            iterations: outcome.iterations,
            converged: outcome.converged,
            part_checks_passed: checks_passed,
            part_volume_cm3: report.part.volume_cm3,
            sf_achieved: sf,
            governing: governing.clone(),
            error: error.clone(),
            seconds: t_attempt.elapsed().as_secs_f64(),
            strength_s,
        });
        let analysis = analysed.and_then(Result::ok);
        if !checks_passed {
            break (
                report,
                analysis,
                "not_run",
                "the part failed its mesh checks, so the strength \
                   check did not run"
                    .to_string(),
                None,
            );
        }
        let passes = analysis.as_ref().is_some_and(|a| a.report.passes);
        if !cfg.gating {
            let message = match (&analysis, &error) {
                (Some(a), _) => format!(
                    "report only (voxel output): SF {:.2} against a target of {}{}",
                    a.report.sf_achieved,
                    cfg.target_sf,
                    if a.report.blocked.is_empty() {
                        String::new()
                    } else {
                        format!("; not to be trusted: {}", a.report.blocked.join("; "))
                    }
                ),
                (None, Some(e)) => format!("report only; the reanalysis failed: {e}"),
                _ => "report only".into(),
            };
            if let Some(a) = &analysis
                && !passes
            {
                report.warnings.push(format!(
                    "STRENGTH_BELOW_TARGET: SF {:.2} < target {} (report only; voxel output is \
                     not strengthened unless strength.auto_strengthen is true)",
                    a.report.sf_achieved, cfg.target_sf
                ));
            }
            break (report, analysis, "report_only", message, None);
        }
        if passes {
            commit(out, exact)?;
            if opts.keep_rejected {
                let _ = std::fs::remove_file(out.join(REJECTED_STL));
            }
            report.part.file = "part.stl".into();
            if let Some(x) = &mut report.exact_output {
                x.files = vec!["part.stl".into(), "part.3mf".into()];
            }
            let a = analysis
                .as_ref()
                .map(|a| a.report.sf_achieved)
                .unwrap_or_default();
            let message = format!(
                "pass: SF {a:.2} >= target {}{}",
                cfg.target_sf,
                if attempt > 0 {
                    format!(" after {attempt} auto-strengthen attempt(s), volume fraction {vf:.4}")
                } else {
                    String::new()
                }
            );
            break (report, analysis, "pass", message, None);
        }
        // Below target (or not analysable): strengthen or fail.
        discard(out, opts.keep_rejected);
        // A broken load path (or an unconverged solve) has no SF to trust:
        // strengthen by the largest step.
        let blocked: Vec<String> = analysis
            .as_ref()
            .map(|a| a.report.blocked.clone())
            .unwrap_or_default();
        let next = sf
            .map(|s| if blocked.is_empty() { s } else { 0.0 })
            .map(|s| strength::bumped_volume_fraction(vf, cfg.target_sf, s));
        let can_retry = cfg.auto && attempt < cfg.max_attempts;
        if let (true, Some(next)) = (can_retry, next)
            && next > vf + 1e-9
        {
            let ratio = next / vf;
            x0 = outcome
                .x
                .iter()
                .zip(&problem.classes)
                .map(|(x, c)| {
                    if *c == CellClass::Design {
                        (x * ratio).min(1.0)
                    } else {
                        *x
                    }
                })
                .collect();
            vf = next;
            continue;
        }
        report.part.written = false;
        report.part.file = String::new();
        if let Some(x) = &mut report.exact_output {
            x.files.clear();
        }
        let mode = governing.as_ref().map_or("unknown", |g| g.mode);
        let why = match (&governing, &error) {
            _ if !blocked.is_empty() => {
                format!("the computed SF cannot be trusted: {}", blocked.join("; "))
            }
            (Some(g), _) => format!(
                "SF {:.2} < target {} ({} in case {} on supports {}{})",
                g.sf,
                cfg.target_sf,
                g.mode,
                g.case,
                g.supports,
                g.location
                    .as_ref()
                    .map(|l| format!(
                        ", at part ({:.1}, {:.1}, {:.1}) mm",
                        l.part_mm[0], l.part_mm[1], l.part_mm[2]
                    ))
                    .or_else(|| g.region.as_ref().map(|r| format!(", hole wall {r}")))
                    .unwrap_or_default()
            ),
            (None, Some(e)) => format!("the reanalysis failed: {e}"),
            _ => "no result".into(),
        };
        let tried = if !cfg.auto {
            "auto_strengthen is off".to_string()
        } else if attempt >= cfg.max_attempts {
            format!("after {attempt} auto-strengthen attempt(s)")
        } else {
            format!("the volume fraction cannot rise above {vf:.4}")
        };
        let message = format!("STRENGTH_FAILED: {why}; {tried}; part.stl not written");
        report.warnings.push(message.clone());
        let hint = if analysis
            .as_ref()
            .is_some_and(|a| a.report.blocked_verdict == Some("fail"))
        {
            strength::BROKEN_HINT.to_string()
        } else {
            strength::hint(mode)
        };
        break (report, analysis, "fail", message, Some(hint));
    };
    // Stress field of the last part analysed (exact output only; box
    // density.vti stays unchanged).
    if exact && let Some(a) = &analysis {
        let f = &a.fields;
        let mut origin = f.grid.origin_mm;
        origin[2] += report.part.extraction.z_shift_mm;
        vti::write(
            &out.join("stress.vti"),
            &f.grid,
            origin,
            &[
                CellField::F32("sf", &f.sf),
                CellField::F32("von_mises_pa", &f.von_mises_pa),
                CellField::F32("max_principal_pa", &f.max_principal_pa),
                CellField::F32("interlayer_index", &f.interlayer_index),
                CellField::U8("solid", &f.solid),
                CellField::U8("contact", &f.contact),
            ],
        )?;
    }
    if let Some(a) = &analysis {
        report
            .not_modelled
            .retain(|s| !s.starts_with("strength check") && !s.starts_with("service temperature"));
        report
            .not_modelled
            .extend(a.report.not_modelled.iter().copied());
        report.assumptions.push(STRENGTH_ASSUMPTION.into());
        for w in &a.report.warnings {
            report.warnings.push(format!("STRENGTH: {w}"));
        }
    }
    if let Some((mesh, z_shift)) = &last_part {
        let p = printability::report(&printability::PrintabilityInput {
            mesh,
            part: if report.part.written {
                "part.stl".into()
            } else {
                format!("{} (not written)", exact_output::CANDIDATE_STL)
            },
            z_shift_mm: *z_shift,
            transform: &setup.transform,
            printer: &spec.printer,
            usable_extent_mm: setup.usable_extent_mm,
            density_kg_m3: setup.material.density_kg_m3,
            material_label: &setup.material.label,
            boundary: &problem.boundary,
            solid: analysis
                .as_ref()
                .map(|a| (&a.fields.grid, a.fields.solid.as_slice())),
        });
        // SMALL_BED_CONTACT is already in the run's warnings.
        report.warnings.extend(
            p.warnings
                .iter()
                .filter(|w| !w.starts_with("PRINT_SMALL_BED_CONTACT"))
                .cloned(),
        );
        report.printability = Some(p);
    }
    report.strength = Some(StrengthBlock {
        verdict,
        gating: cfg.gating,
        target_sf: cfg.target_sf,
        sf_achieved: analysis.as_ref().map(|a| a.report.sf_achieved),
        auto_strengthen: cfg.auto,
        max_attempts: cfg.max_attempts,
        attempts,
        message,
        hint,
        analysis: analysis.map(|a| a.report),
    });
    report.timing = Timing {
        threads,
        setup_s,
        optimize_s: optimize_total,
        extract_s: extract_total,
        update_s: update_total,
        solve_s: solve_total,
        total_s: t0.elapsed().as_secs_f64(),
        seconds_per_iteration: optimize_total / iterations_total.max(1) as f64,
        strength_s: strength_total,
    };
    if let Some(note) = resumed_note {
        report.warnings.push(note);
    }
    report.summary = summary_text(&report);
    write_json(&out.join("report.json"), &report)?;
    Ok(report)
}

pub const STRENGTH_ASSUMPTION: &str = "Strength: linear elastic reanalysis of the written part \
(re-voxelized, binary), centroid stress C B u averaged over a sphere, nominal allowables S/SF; \
in-plane max(von Mises, principal tension) <= S_xy/SF, interlayer (<s_zz>+/S_z)^2 + \
(tau_z/S_zshear)^2 <= 1/SF^2, bolt bearing F/(d t) <= S_xy/SF. A rough screen, not a stress \
verification.";

/// Strength settings resolved for a run.
pub(crate) struct StrengthConfig {
    pub(crate) target_sf: f64,
    pub(crate) auto: bool,
    pub(crate) max_attempts: usize,
    /// A part below target is not written.
    pub(crate) gating: bool,
}

pub(crate) fn strength_config(
    spec: &Spec,
    problem: &Problem,
    setup: &Setup,
) -> Result<StrengthConfig, String> {
    let exact = problem
        .exact
        .as_ref()
        .is_some_and(|x| x.output == crate::spec::OutputMode::Exact);
    let s = spec.strength.clone().unwrap_or_default();
    let target_sf = s.target_sf.unwrap_or(setup.material.safety_factor);
    if !(1.0..=10.0).contains(&target_sf) {
        return Err(format!(
            "SPEC_STRENGTH_INVALID: target_sf {target_sf} not in [1, 10]"
        ));
    }
    let max_attempts = s.max_attempts.unwrap_or(3);
    if max_attempts > 10 {
        return Err(format!(
            "SPEC_STRENGTH_INVALID: max_attempts {max_attempts} > 10"
        ));
    }
    let auto = s.auto_strengthen.unwrap_or(exact);
    Ok(StrengthConfig {
        target_sf,
        auto,
        max_attempts,
        gating: exact || auto,
    })
}

/// Rename the staged candidates to the part files.
fn commit(out: &Path, exact: bool) -> Result<(), String> {
    std::fs::rename(out.join(exact_output::CANDIDATE_STL), out.join("part.stl"))
        .map_err(|e| format!("STL_RENAME: {e}"))?;
    if exact {
        std::fs::rename(out.join(exact_output::CANDIDATE_3MF), out.join("part.3mf"))
            .map_err(|e| format!("3MF_RENAME: {e}"))?;
    }
    Ok(())
}

/// Remove staged candidates (a part that did not pass the strength check);
/// with `keep`, the STL is kept as [`REJECTED_STL`].
fn discard(out: &Path, keep: bool) {
    if keep {
        let _ = std::fs::rename(
            out.join(exact_output::CANDIDATE_STL),
            out.join(REJECTED_STL),
        );
    }
    for f in [exact_output::CANDIDATE_STL, exact_output::CANDIDATE_3MF] {
        let _ = std::fs::remove_file(out.join(f));
    }
}

/// What report.json records about the backend.
struct SolverRecord {
    name: String,
    description: String,
    info: serde_json::Value,
    warnings: Vec<String>,
    selection: String,
}

fn finish(
    spec: &Spec,
    problem: &Problem,
    setup: &Setup,
    outcome: &crate::optimize::Outcome,
    out: &Path,
    solver: SolverRecord,
    stage: bool,
) -> Result<Report, String> {
    let grid = &problem.grid;
    let part = extract::extract(
        grid,
        &problem.classes,
        &outcome.rho_phys,
        problem.params.threshold,
    );
    let geometry = problem
        .exact
        .as_ref()
        .filter(|x| x.output == crate::spec::OutputMode::Exact);
    let usable = setup.usable_extent_mm;
    // The checked part: exact booleans, or the voxel part read back from disk.
    let (check, fits, within_bed, on_bed, written, extent, z_shift, stage_warnings, exact_report) =
        if let Some(geometry) = geometry {
            // Contour the filtered density at the level the projection maps to
            // `threshold`: the same cells are inside, but crossings interpolate.
            let field: Vec<f64> = problem
                .classes
                .iter()
                .zip(&outcome.rho_tilde)
                .map(|(c, t)| match c {
                    CellClass::Design => *t,
                    CellClass::Preserve => 1.0,
                    _ => 0.0,
                })
                .collect();
            let level = crate::projection::inverse(
                problem.params.threshold,
                outcome.beta,
                problem.params.eta,
            );
            let o = exact_output::run_staged(
                &ExactInput {
                    name: &spec.name,
                    grid,
                    classes: &problem.classes,
                    field: &field,
                    threshold: level,
                    geometry,
                    printer: &spec.printer,
                    usable_extent_mm: usable,
                },
                out,
                !stage,
            )?;
            let z = o.report.z_shift_mm;
            (
                o.check,
                o.fits,
                o.within_bed,
                o.on_bed,
                o.written,
                o.extent_mm,
                z,
                o.warnings,
                Some(o.report),
            )
        } else {
            let shift = [0.0, 0.0, part.report.z_shift_mm];
            let mesh = extract::mesh(grid, &problem.classes, &part.solid, shift)?;
            // Write, read back and check the STL actually on disk.
            let stl_path = out.join("part.stl");
            let candidate = out.join("part.candidate.stl");
            gendesign_meshops::stl::write_binary_file(
                &mesh,
                &format!("gendesign {} M1 voxel mm", spec.name),
                &candidate,
            )?;
            let mut back = gendesign_meshops::stl::read_binary_file(&candidate)?;
            back.weld_exact();
            let check = gendesign_meshops::check(&back);
            let extent = [0, 1, 2].map(|a| check.bbox_max[a] - check.bbox_min[a]);
            let fits = gendesign_meshops::fits_extent(check.bbox_min, check.bbox_max, usable);
            let bed = spec.printer.bed_mm;
            let m = spec.printer.margin_mm;
            let within_bed = check.bbox_min[0] >= m - 1e-6
                && check.bbox_min[1] >= m - 1e-6
                && check.bbox_max[0] <= bed[0] - m + 1e-6
                && check.bbox_max[1] <= bed[1] - m + 1e-6
                && check.bbox_max[2] <= spec.printer.height_mm - m + 1e-6;
            let on_bed = check.bbox_min[2].abs() < 1e-6;
            let written = check.watertight && fits && within_bed && on_bed;
            if written && !stage {
                std::fs::rename(&candidate, &stl_path).map_err(|e| format!("STL_RENAME: {e}"))?;
            } else if !written {
                let _ = std::fs::remove_file(&stl_path);
                let _ = std::fs::remove_file(&candidate);
            }
            let warn = part.report.warnings.clone();
            (
                check,
                fits,
                within_bed,
                on_bed,
                written,
                extent,
                part.report.z_shift_mm,
                warn,
                None,
            )
        };
    let solid_u8: Vec<u8> = part.solid.iter().map(|s| u8::from(*s)).collect();
    let class_u8: Vec<u8> = problem.classes.iter().map(|c| c.code()).collect();
    let mut origin = grid.origin_mm;
    origin[2] += z_shift;
    vti::write(
        &out.join("density.vti"),
        grid,
        origin,
        &[
            CellField::F32("rho_phys", &outcome.rho_phys),
            CellField::F32("x", &outcome.x),
            CellField::U8("class", &class_u8),
            CellField::U8("solid", &solid_u8),
        ],
    )?;
    let volume_cm3 = check.volume / 1000.0;
    let mut warnings = setup.warnings.clone();
    warnings.extend(stage_warnings);
    if exact_report.is_none() {
        let ignored = [
            (!spec.interfaces.is_empty(), "interfaces"),
            (spec.chord_mm.is_some(), "chord_mm"),
            (spec.max_triangles.is_some(), "max_triangles"),
            (spec.smooth_passes.is_some(), "smooth_passes"),
            (spec.field_smooth_mm.is_some(), "field_smooth_mm"),
            (spec.hole_access_mm.is_some(), "hole_access_mm"),
        ]
        .iter()
        .filter(|(set, _)| *set)
        .map(|(_, name)| *name)
        .collect::<Vec<_>>();
        if !ignored.is_empty() {
            warnings.push(format!(
                "EXACT_FIELDS_IGNORED: {} set, but this run has voxel output, so they are neither \
                 validated nor applied and no interface is checked; set \"output\": \"exact\"",
                ignored.join(", ")
            ));
        }
    }
    if outcome.unconverged_solves > 0 {
        warnings.push(format!(
            "PCG_NOT_CONVERGED: {} solves hit max_pcg_iterations",
            outcome.unconverged_solves
        ));
    }
    if !outcome.converged {
        warnings.push("OPTIMIZER_STOPPED_AT_MAX_ITERATIONS".into());
    }
    warnings.extend(solver.warnings.iter().cloned());
    if outcome.oc_volume_misses > 0 {
        let worst = outcome
            .history
            .iter()
            .map(|r| r.oc_volume_error.abs())
            .fold(0.0, f64::max);
        warnings.push(format!(
            "OC_VOLUME_TARGET_MISSED: {} updates could not reach the volume target within \
             the move limits (worst |error| {worst:.2e})",
            outcome.oc_volume_misses
        ));
    }
    let thin_design_cells =
        extract::thin_design_cells(grid, &problem.classes, &part.solid, setup.min_feature_mm);
    let solid_design = (0..grid.cells())
        .filter(|&e| part.solid[e] && problem.classes[e] == crate::grid::CellClass::Design)
        .count();
    if thin_design_cells > 0 {
        warnings.push(format!(
            "THIN_MEMBERS: {thin_design_cells} of {solid_design} solid design cells ({:.1}%) \
             lie in members thinner than min_feature_mm = {} along some axis \
             (min_feature_mm only sets the filter radius; it is not enforced)",
            100.0 * thin_design_cells as f64 / solid_design.max(1) as f64,
            setup.min_feature_mm
        ));
    }
    if problem.params.overhang_angle().is_some() {
        warnings.extend(floating_preserve(
            grid,
            &problem.classes,
            &part.solid,
            problem.exact.as_ref(),
        ));
    }
    if exact_report.is_none() && check.components > part.report.components {
        warnings.push(format!(
            "ENCLOSED_VOIDS: {} sealed internal cavities (surface shells {} > solid components {})",
            check.components - part.report.components,
            check.components,
            part.report.components
        ));
    }
    let bed_contact_mm2 = exact_report
        .as_ref()
        .map_or(part.report.bed_contact_mm2, |x| x.bed_contact_mm2);
    if bed_contact_mm2 < 150.0 {
        warnings.push(format!(
            "SMALL_BED_CONTACT: {bed_contact_mm2:.0} mm2 < 150 mm2"
        ));
    }
    let fe = &outcome.final_eval;
    let cases = problem
        .cases
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let its: Vec<usize> = outcome
                .history
                .iter()
                .map(|r| r.pcg_iterations[i])
                .collect();
            CaseResult {
                name: c.name.clone(),
                weight: c.weight,
                compliance_j: fe.compliance_j[i],
                max_displacement_mm: outcome.max_displacement_mm[i],
                final_pcg_iterations: fe.stats[i].iterations,
                final_relative_residual: fe.stats[i].relative_residual,
                mean_pcg_iterations: its.iter().sum::<usize>() as f64 / its.len().max(1) as f64,
                max_pcg_iterations: its.iter().copied().max().unwrap_or(0),
            }
        })
        .collect();
    Ok(Report {
        name: spec.name.clone(),
        stage: if exact_report.is_some() {
            "Stage 3 M3 (mesh bodies, exact interfaces, strength check)"
        } else if problem.exact.is_some() {
            "Stage 3 M2 (mesh bodies, blocky voxel output)"
        } else {
            "Stage 3 M1/M1b (box domains, blocky voxel output)"
        },
        fidelity: report::FIDELITY,
        summary: String::new(),
        assumptions: vec![
            report::SOLID_PRINT_ASSUMPTION.into(),
            "Material axes: printer X/Y in-plane, Z interlayer (identity material frame).".into(),
            "Compliance and displacement are ballpark (linear elastic, SIMP field before thresholding).".into(),
        ],
        material: setup.material.clone(),
        material_assumption: crate::material::SOLID_PRINT_ASSUMPTION,
        orientation_up: spec.orientation.up.clone(),
        orientation_rotate_z_deg: spec.orientation.rotate_z_deg,
        orientation_rationale: spec.orientation.rationale.clone(),
        solver: solver.description,
        solver_name: solver.name,
        solver_info: solver.info,
        solver_selection: solver.selection,
        grid: grid.clone(),
        cells: grid.cells(),
        dofs: grid.dofs(),
        class_counts: setup.counts.clone(),
        filter_radius_mm: setup.filter_radius_mm,
        obstacle_dilation_mm: setup.obstacle_dilation_mm,
        volume_fraction_target: problem.volume_fraction,
        volume_fraction: fe.volume_fraction,
        gray_fraction: fe.gray_fraction,
        nondiscreteness: fe.nondiscreteness,
        objective: fe.objective,
        iterations: outcome.iterations,
        converged: outcome.converged,
        final_beta: outcome.beta,
        unconverged_solves: outcome.unconverged_solves,
        oc_volume_misses: outcome.oc_volume_misses,
        cases,
        loads: setup.loads.clone(),
        supports: setup.supports.clone(),
        reactions: Vec::new(),
        part: PartReport {
            file: if written {
                "part.stl".into()
            } else {
                String::new()
            },
            written,
            mesh: check,
            fits_build_volume: fits,
            within_bed,
            on_bed,
            extent_mm: extent,
            usable_extent_mm: usable,
            volume_cm3,
            mass_g: volume_cm3 * setup.material.density_kg_m3 / 1000.0,
            print_time_estimate_h: volume_cm3 * 1000.0 / 9.0 / 3600.0,
            thin_design_cells,
            // Describes the thresholded voxels; the shift is that of the part.
            extraction: extract::ExtractReport {
                z_shift_mm: z_shift,
                ..part.report
            },
        },
        timing: Timing {
            threads: 0,
            setup_s: 0.0,
            optimize_s: 0.0,
            extract_s: 0.0,
            update_s: 0.0,
            solve_s: 0.0,
            total_s: 0.0,
            seconds_per_iteration: 0.0,
            strength_s: 0.0,
        },
        warnings,
        not_modelled: if exact_report.is_some() {
            report::NOT_MODELLED_EXACT.to_vec()
        } else {
            report::NOT_MODELLED.to_vec()
        },
        exact_output: exact_report,
        strength: None,
        printability: None,
    })
}

/// Underside area (mm2) over empty space below which a floating preserve body
/// is not worth a warning.
const FLOATING_PRESERVE_MM2: f64 = 25.0;

/// With the overhang filter on, preserve cells count as support wherever they
/// are. A preserve body that does not reach the bed and has empty space under
/// part of its underside therefore lets filtered material stand on something
/// that itself needs support. One warning per such body (6-connected preserve
/// cells), largest unsupported underside first.
fn floating_preserve(
    grid: &crate::grid::StructuredGrid,
    classes: &[CellClass],
    solid: &[bool],
    exact: Option<&crate::exact::ExactGeometry>,
) -> Vec<String> {
    let [nx, ny, nz] = grid.dims();
    let mut label = vec![usize::MAX; grid.cells()];
    let mut found: Vec<(f64, String)> = Vec::new();
    let mut stack = Vec::new();
    for seed in 0..grid.cells() {
        if classes[seed] != CellClass::Preserve || label[seed] != usize::MAX {
            continue;
        }
        let id = seed;
        label[seed] = id;
        stack.push(seed);
        let (mut k_min, mut open, mut lowest) = (usize::MAX, 0usize, seed);
        while let Some(e) = stack.pop() {
            let [i, j, k] = grid.cell_ijk(e);
            if k < k_min {
                (k_min, lowest) = (k, e);
            }
            if k > 0 {
                let below = grid.cell(i, j, k - 1);
                if classes[below] != CellClass::Preserve && !solid[below] {
                    open += 1;
                }
            }
            let mut push = |n: usize| {
                if classes[n] == CellClass::Preserve && label[n] == usize::MAX {
                    label[n] = id;
                    stack.push(n);
                }
            };
            if i > 0 {
                push(grid.cell(i - 1, j, k));
            }
            if i + 1 < nx {
                push(grid.cell(i + 1, j, k));
            }
            if j > 0 {
                push(grid.cell(i, j - 1, k));
            }
            if j + 1 < ny {
                push(grid.cell(i, j + 1, k));
            }
            if k > 0 {
                push(grid.cell(i, j, k - 1));
            }
            if k + 1 < nz {
                push(grid.cell(i, j, k + 1));
            }
        }
        let area = open as f64 * grid.h_mm * grid.h_mm;
        if k_min == 0 || area < FLOATING_PRESERVE_MM2 {
            continue;
        }
        let c = grid.cell_center_mm(lowest);
        let name = exact
            .and_then(|g| {
                g.preserve.iter().find(|b| {
                    b.mesh.bbox().is_some_and(|(lo, hi)| {
                        (0..3).all(|a| c[a] >= lo[a] - grid.h_mm && c[a] <= hi[a] + grid.h_mm)
                    })
                })
            })
            .map_or_else(
                || "a preserve body".to_string(),
                |b| format!("preserve {}", b.name),
            );
        found.push((
            area,
            format!(
                "OVERHANG_FILTER_FLOATING_PRESERVE: {name} does not reach the bed (lowest at \
                 {:.1} mm) and has about {area:.0} mm2 of underside over empty space. The overhang \
                 filter treats preserve as support, so material above it prints, but that \
                 underside itself needs support",
                k_min as f64 * grid.h_mm
            ),
        ));
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    found.into_iter().map(|(_, w)| w).collect()
}

pub fn material_source(s: crate::material::MaterialSource) -> &'static str {
    match s {
        crate::material::MaterialSource::Datasheet => "datasheet",
        crate::material::MaterialSource::PublishedNominal => "published_nominal",
        crate::material::MaterialSource::KitchenTableTuned => "kitchen_table_tuned",
    }
}

fn summary_text(r: &Report) -> String {
    let written_label = match &r.exact_output {
        Some(_) if r.part.written => "part.stl and part.3mf written",
        _ if r.part.written => "part.stl written",
        _ => "NOT written",
    };
    let mut s = format!(
        "{}: {} iterations ({}), vf {:.4} (target {:.3}), gray {:.3}, {:.1} s on {} threads ({}). ",
        r.name,
        r.iterations,
        if r.converged {
            "converged"
        } else {
            "max iterations"
        },
        r.volume_fraction,
        r.volume_fraction_target,
        r.gray_fraction,
        r.timing.total_s,
        r.timing.threads,
        r.solver_name
    );
    for c in &r.cases {
        s += &format!(
            "[{}] C = {:.4e} J, max |u| = {:.4} mm. ",
            c.name, c.compliance_j, c.max_displacement_mm
        );
    }
    s += &format!(
        "Part: {}, {:.1} cm3 ({:.1} g), extent {:.1} x {:.1} x {:.1} mm, watertight {}, fits {}. {}.",
        written_label,
        r.part.volume_cm3,
        r.part.mass_g,
        r.part.extent_mm[0],
        r.part.extent_mm[1],
        r.part.extent_mm[2],
        r.part.mesh.watertight,
        r.part.fits_build_volume && r.part.within_bed,
        r.fidelity
    );
    if let Some(x) = &r.exact_output {
        let worst = x
            .interfaces
            .iter()
            .filter_map(|i| i.max_deviation_mm)
            .fold(0.0, f64::max);
        s += &format!(
            " Worst interface deviation {worst:.2e} mm over {} interfaces.",
            x.interfaces.len()
        );
        if !x.failures.is_empty() {
            s += &format!(" Refused: {}.", x.failures.join("; "));
        }
    }
    s += &format!(
        " Material: {} ({}); solid print assumed: 100% infill, 4 walls, 0.2 mm layers (sparse \
         infill invalidates the numbers).",
        r.material.label,
        material_source(r.material.source)
    );
    if let Some(p) = &r.printability {
        s += &format!(
            " Print: {:.0} mm2 bed contact, {:.0} mm2 overhang beyond 45 deg, {} thin-wall \
             regions, about {:.1}-{:.1} h.",
            p.bed_contact_mm2,
            p.overhangs.area_mm2,
            p.thin_walls.as_ref().map_or(0, |t| t.region_count),
            p.print_time_h[0],
            p.print_time_h[1]
        );
    }
    if let Some(st) = &r.strength {
        s += &format!(" Strength {}: {}", st.verdict, st.message);
        if let Some(g) = st.analysis.as_ref().and_then(|a| a.governing.as_ref()) {
            s += &format!(" (governing: {} in {} on {}", g.mode, g.case, g.supports);
            if let Some(l) = &g.location {
                s += &format!(
                    ", part ({:.1}, {:.1}, {:.1}) mm",
                    l.part_mm[0], l.part_mm[1], l.part_mm[2]
                );
            }
            if let Some(reg) = &g.region {
                s += &format!(", {reg}");
            }
            s += ")";
        }
        if st.attempts.len() > 1 {
            s += &format!(", {} attempts", st.attempts.len());
        }
        s += ".";
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::StructuredGrid;

    #[test]
    fn floating_preserve_is_named_once_and_grounded_is_not() {
        let g = StructuredGrid {
            nx: 10,
            ny: 10,
            nz: 10,
            h_mm: 1.0,
            origin_mm: [0.0; 3],
        };
        let mut classes = vec![CellClass::Design; g.cells()];
        // A 6 x 6 pad at k = 5..6 with nothing under it, and a post on the bed.
        for k in 5..7 {
            for j in 2..8 {
                for i in 2..8 {
                    classes[g.cell(i, j, k)] = CellClass::Preserve;
                }
            }
        }
        for k in 0..3 {
            classes[g.cell(0, 0, k)] = CellClass::Preserve;
        }
        let mut solid = vec![false; g.cells()];
        let w = floating_preserve(&g, &classes, &solid, None);
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(
            w[0].contains("lowest at 5.0 mm") && w[0].contains("about 36 mm2"),
            "{w:?}"
        );
        // Material fills the space under it: no longer worth a warning.
        for k in 0..5 {
            for j in 2..8 {
                for i in 2..8 {
                    solid[g.cell(i, j, k)] = true;
                }
            }
        }
        assert!(floating_preserve(&g, &classes, &solid, None).is_empty());
    }
}
