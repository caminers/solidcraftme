//! One-shot generation worker (M4): `gendesign generation-worker WORK_DIR`.
//!
//! The service writes `job.json` (the [`GenerationRequest`], threads and
//! whether to resume) and `capture.3mf` (the revision's surface) into
//! `WORK_DIR` and starts this process. It runs the whole `generate` loop in
//! one process and writes:
//!
//! - `spec.json`: the spec of the request (`gendesign generate --spec` on it
//!   is the same run);
//! - `out/`: the `generate` outputs (part.stl, part.3mf, report.json, ...);
//! - `history.jsonl`: one optimizer row per iteration, tagged with the
//!   auto-strengthen attempt and its volume fraction target;
//! - `resume/checkpoint.bin` and `resume/resume.json`: the last checkpoint and
//!   the identities (study, grid, backend, algorithm) it belongs to;
//! - `previews/preview-NNNN.3mf`: a coarse surface (filtered density at the
//!   projection's 0.5 level, printer frame, no smoothing or booleans) at every checkpoint, NNNN the
//!   row number in `history.jsonl`;
//! - `progress.json` after every iteration and `status.json` at the end.
//!
//! A file named `cancel` in `WORK_DIR` stops the run after the current
//! iteration; its checkpoint is kept and a later run with `resume: true`
//! continues from it when all four identities match (otherwise it refuses).
use crate::filter::DensityFilter;
use crate::grid::CellClass;
use crate::optimize::HistoryRow;
use crate::run::{self, Identities, IterationContext, Resume, RunHooks, RunOptions};
use gendesign_contracts::generation::GenerationRequest;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

/// `job.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerJob {
    pub request: GenerationRequest,
    pub threads: usize,
    #[serde(default)]
    pub resume: bool,
}

/// `resume/resume.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResumeRecord {
    pub identities: Identities,
    pub attempt: usize,
    pub volume_fraction: f64,
    pub iteration: usize,
    /// SHA-256 of `resume/checkpoint.bin`, so a resume never continues from a
    /// checkpoint that is not the one this record describes.
    pub checkpoint_sha256: String,
}

/// One `history.jsonl` line.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HistoryLine {
    pub attempt: usize,
    pub volume_fraction_target: f64,
    #[serde(flatten)]
    pub row: HistoryRow,
}

/// Exit codes: 0 the run finished (report.json says whether a part was
/// written), [`EXIT_STOPPED`] cancelled with a checkpoint, 1 failed.
pub const EXIT_STOPPED: u8 = 3;

pub fn usage() -> &'static str {
    "usage: gendesign generation-worker WORK_DIR  (M4 one-shot generation worker; reads \
     WORK_DIR/job.json and capture.3mf, writes spec.json, out/, history.jsonl, resume/, \
     previews/, progress.json and status.json; a WORK_DIR/cancel file stops it at the next \
     iteration)"
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("WRITE {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("RENAME {}: {e}", path.display()))
}

fn json_bytes<T: Serialize>(v: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(v)
        .map(|mut b| {
            b.push(b'\n');
            b
        })
        .map_err(|e| e.to_string())
}

/// Run the worker; returns the process exit code.
pub fn cli(args: &[String]) -> u8 {
    let [dir] = args else {
        eprintln!("{}", usage());
        return 2;
    };
    let dir = PathBuf::from(dir);
    let result = run_job(&dir);
    let (code, status) = match &result {
        Ok(Some(r)) => (
            0,
            serde_json::json!({"state":"finished","part_written":r.part.written,
                "summary":r.summary}),
        ),
        Ok(None) => (
            EXIT_STOPPED,
            serde_json::json!({"state":"stopped","resumable":true}),
        ),
        Err(e) => (1, serde_json::json!({"state":"failed","error":e})),
    };
    if let Err(e) = json_bytes(&status).and_then(|b| write_atomic(&dir.join("status.json"), &b)) {
        eprintln!("generation-worker: {e}");
        return 1;
    }
    if let Err(e) = &result {
        eprintln!("generation-worker: {e}");
    }
    code
}

/// `Ok(None)`: stopped by a cancel request.
pub fn run_job(dir: &Path) -> Result<Option<crate::report::Report>, String> {
    let job: WorkerJob = serde_json::from_slice(
        &std::fs::read(dir.join("job.json")).map_err(|e| format!("JOB_READ: {e}"))?,
    )
    .map_err(|e| format!("JOB_PARSE: {e}"))?;
    let spec = crate::generation::spec_from_request(&job.request)?;
    let text = String::from_utf8(json_bytes(&spec)?).map_err(|e| e.to_string())?;
    write_atomic(&dir.join("spec.json"), text.as_bytes())?;
    for sub in ["resume", "previews"] {
        std::fs::create_dir_all(dir.join(sub)).map_err(|e| format!("WORK_DIR: {e}"))?;
    }
    if !job.resume {
        for f in [
            "resume/checkpoint.bin",
            "resume/resume.json",
            "history.jsonl",
        ] {
            let _ = std::fs::remove_file(dir.join(f));
        }
        if let Ok(entries) = std::fs::read_dir(dir.join("previews")) {
            for e in entries.flatten() {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let _ = std::fs::remove_file(dir.join("status.json"));
    let _ = std::fs::remove_file(dir.join("part-design.3mf"));
    let mut hooks = WorkerHooks {
        dir: dir.to_path_buf(),
        resume: job.resume,
        identities: None,
        rows: 0,
        last: None,
        filter: None,
        error: None,
        parent: std::os::unix::process::parent_id(),
    };
    let out = dir.join("out");
    let result = run::generate_text_with_hooks(
        &text,
        dir,
        &out,
        &RunOptions {
            threads: job.threads,
            progress: true,
            solver: None,
            keep_rejected: false,
        },
        &mut hooks,
    );
    if let Some(e) = hooks.error.take() {
        return Err(e);
    }
    match result {
        Ok(r) => {
            if out.join("part.3mf").is_file() {
                let transform = resolved_transform(&out.join("spec.resolved.json"))?;
                write_design_frame(
                    &out.join("part.3mf"),
                    &transform,
                    &dir.join("part-design.3mf"),
                )?;
            }
            Ok(Some(r))
        }
        Err(e) if e == run::STOPPED => Ok(None),
        Err(e) => Err(e),
    }
}

struct WorkerHooks {
    dir: PathBuf,
    resume: bool,
    identities: Option<Identities>,
    /// Rows in history.jsonl.
    rows: usize,
    /// (attempt, iteration) of the last row written.
    last: Option<(usize, usize)>,
    filter: Option<(DensityFilter, Option<crate::am_filter::AmFilter>)>,
    /// First hook failure; stops the run.
    error: Option<String>,
    /// The service that started this worker; if it goes away, stop (with a
    /// checkpoint) rather than run on unsupervised.
    parent: u32,
}

/// The run's part-to-printer transform (orientation and bed placement), as
/// `spec.resolved.json` records it.
fn resolved_transform(path: &Path) -> Result<crate::problem::Transform, String> {
    let v: serde_json::Value = serde_json::from_slice(
        &std::fs::read(path).map_err(|e| format!("RESOLVED_SPEC_READ: {e}"))?,
    )
    .map_err(|e| format!("RESOLVED_SPEC_PARSE: {e}"))?;
    let t = &v["transform"];
    Ok(crate::problem::Transform {
        rotation: serde_json::from_value(t["rotation"].clone())
            .map_err(|e| format!("RESOLVED_TRANSFORM: {e}"))?,
        translation_mm: serde_json::from_value(t["translation_mm"].clone())
            .map_err(|e| format!("RESOLVED_TRANSFORM: {e}"))?,
    })
}

/// `part.3mf` is in the printer frame (oriented and placed on the bed). Write a
/// copy in the part (design) frame, so an imported outcome sits where it was
/// designed, around its keep and keep-out bodies. The rotation is proper, so
/// the winding and the face tags carry over unchanged.
fn write_design_frame(
    part: &Path,
    transform: &crate::problem::Transform,
    dest: &Path,
) -> Result<(), String> {
    let objects = gendesign_meshops::threemf::read_file(part)?;
    let moved: Vec<(u64, String, gendesign_meshops::TriMesh)> = objects
        .into_iter()
        .map(|o| {
            let mut mesh = o.mesh;
            for p in &mut mesh.positions {
                *p = transform.point_to_part(*p);
            }
            (o.id, o.name.unwrap_or_else(|| "part".into()), mesh)
        })
        .collect();
    let refs: Vec<(u64, &str, &gendesign_meshops::TriMesh)> = moved
        .iter()
        .map(|(id, n, m)| (*id, n.as_str(), m))
        .collect();
    write_atomic(dest, &gendesign_meshops::threemf::write_objects(&refs)?)
}

impl WorkerHooks {
    fn load_resume(&mut self, ids: &Identities) -> Result<Option<Resume>, String> {
        let record_path = self.dir.join("resume/resume.json");
        let Ok(bytes) = std::fs::read(&record_path) else {
            return Err("GENERATION_RESUME_UNAVAILABLE: no checkpoint".into());
        };
        let rec: ResumeRecord =
            serde_json::from_slice(&bytes).map_err(|e| format!("RESUME_RECORD_INVALID: {e}"))?;
        let mismatched: Vec<&str> = [
            ("study", rec.identities.study != ids.study),
            ("grid", rec.identities.grid != ids.grid),
            ("backend", rec.identities.backend != ids.backend),
            ("algorithm", rec.identities.algorithm != ids.algorithm),
        ]
        .iter()
        .filter(|(_, m)| *m)
        .map(|(n, _)| *n)
        .collect();
        if !mismatched.is_empty() {
            return Err(format!(
                "GENERATION_RESUME_IDENTITY_MISMATCH: {}",
                mismatched.join(", ")
            ));
        }
        let checkpoint = self.dir.join("resume/checkpoint.bin");
        let bytes = std::fs::read(&checkpoint).map_err(|e| format!("CHECKPOINT_READ: {e}"))?;
        if run::sha256_hex(&bytes) != rec.checkpoint_sha256 {
            return Err("GENERATION_RESUME_CHECKPOINT_MISMATCH: checkpoint.bin hash".into());
        }
        let mut state = run::read_checkpoint(&checkpoint)?;
        if state.iteration != rec.iteration {
            return Err("GENERATION_RESUME_CHECKPOINT_MISMATCH".into());
        }
        // Keep the rows before the checkpoint; later rows are redone.
        let text = std::fs::read_to_string(self.dir.join("history.jsonl")).unwrap_or_default();
        let mut kept = Vec::new();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let h: HistoryLine =
                serde_json::from_str(line).map_err(|e| format!("HISTORY_INVALID: {e}"))?;
            let before = h.attempt < rec.attempt
                || (h.attempt == rec.attempt && h.row.iteration < rec.iteration);
            if before {
                if h.attempt == rec.attempt {
                    state.history.push(h.row.clone());
                }
                kept.push(line.to_string());
            }
        }
        if state.history.len() != rec.iteration {
            return Err("GENERATION_RESUME_HISTORY_INCOMPLETE".into());
        }
        let mut body = kept.join("\n");
        if !body.is_empty() {
            body.push('\n');
        }
        write_atomic(&self.dir.join("history.jsonl"), body.as_bytes())?;
        self.rows = kept.len();
        Ok(Some(Resume {
            attempt: rec.attempt,
            volume_fraction: rec.volume_fraction,
            state,
        }))
    }

    fn on_iteration(&mut self, ctx: &IterationContext) -> Result<bool, String> {
        let key = (ctx.attempt, ctx.row.iteration);
        if self.last != Some(key) {
            self.last = Some(key);
            let line = HistoryLine {
                attempt: ctx.attempt,
                volume_fraction_target: ctx.volume_fraction,
                row: ctx.row.clone(),
            };
            let mut text = serde_json::to_string(&line).map_err(|e| e.to_string())?;
            text.push('\n');
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.dir.join("history.jsonl"))
                .map_err(|e| format!("HISTORY_WRITE: {e}"))?;
            f.write_all(text.as_bytes())
                .map_err(|e| format!("HISTORY_WRITE: {e}"))?;
            self.rows += 1;
        }
        let row_index = self.rows - 1;
        let mut preview = None;
        if ctx.checkpoint_written {
            let src = self.dir.join("out/checkpoint.bin");
            let dst = self.dir.join("resume/checkpoint.bin");
            let bytes = std::fs::read(&src).map_err(|e| format!("CHECKPOINT_COPY: {e}"))?;
            write_atomic(&dst, &bytes).map_err(|e| format!("CHECKPOINT_COPY: {e}"))?;
            let ids = self.identities.clone().ok_or("IDENTITIES_MISSING")?;
            let rec = ResumeRecord {
                identities: ids,
                attempt: ctx.attempt,
                volume_fraction: ctx.volume_fraction,
                iteration: ctx.state.iteration,
                checkpoint_sha256: run::sha256_hex(&bytes),
            };
            write_atomic(&self.dir.join("resume/resume.json"), &json_bytes(&rec)?)?;
            let name = format!("preview-{row_index:04}.3mf");
            self.write_preview(ctx, &self.dir.join("previews").join(&name))?;
            preview = Some(name);
        }
        let progress = serde_json::json!({
            "attempt": ctx.attempt,
            "volume_fraction_target": ctx.volume_fraction,
            "iteration": ctx.row.iteration,
            "rows": self.rows,
            "beta": ctx.row.beta,
            "objective": ctx.row.objective,
            "volume_fraction": ctx.row.volume_fraction,
            "gray_fraction": ctx.row.gray_fraction,
            "change": ctx.row.change,
            "seconds": ctx.row.seconds,
            "max_iterations": ctx.problem.params.max_iterations,
            "latest_preview": preview,
        });
        write_atomic(&self.dir.join("progress.json"), &json_bytes(&progress)?)?;
        let orphaned = std::os::unix::process::parent_id() != self.parent;
        Ok(!orphaned && !self.dir.join("cancel").exists())
    }

    /// The checkpoint design contoured on the optimization grid (printer
    /// frame, before booleans and smoothing).
    fn write_preview(&mut self, ctx: &IterationContext, path: &Path) -> Result<(), String> {
        let p = ctx.problem;
        if self.filter.is_none() {
            let f = DensityFilter::new(&p.grid, &p.classes, p.filter_radius_mm)?;
            let am = match p.params.overhang_angle() {
                Some(a) => Some(crate::am_filter::AmFilter::new(&p.grid, &p.classes, a)?),
                None => None,
            };
            self.filter = Some((f, am));
        }
        let Some((filter, am)) = &self.filter else {
            return Err("PREVIEW_FILTER".into());
        };
        let mut tilde = vec![0.0; ctx.state.x.len()];
        filter.apply(ctx.state.x, &mut tilde);
        if let Some(am) = am {
            tilde = am.forward(&tilde).printed().to_vec();
        }
        let mesh = preview_mesh(p, &tilde, ctx.state.beta)?;
        let bytes = gendesign_meshops::threemf::write(&mesh, "preview")?;
        write_atomic(path, &bytes)
    }
}

/// A preview surface from the filtered (and overhang-filtered) field
/// `tilde` at projection sharpness `beta`: contoured at the level the
/// projection maps to the threshold, as the exact output does, so crossings
/// interpolate instead of stepping from voxel to voxel. Printer frame, on the
/// optimization grid, without booleans or smoothing.
pub fn preview_mesh(
    p: &crate::problem::Problem,
    tilde: &[f64],
    beta: f64,
) -> Result<gendesign_meshops::TriMesh, String> {
    let level = crate::projection::inverse(p.params.threshold, beta, p.params.eta);
    let rho: Vec<f64> = tilde
        .iter()
        .zip(&p.classes)
        .map(|(t, c)| match c {
            CellClass::Design => *t,
            CellClass::Preserve => 1.0,
            _ => 0.0,
        })
        .collect();
    let field = crate::exact_output::nodal_field(&p.grid, &p.classes, &rho);
    crate::mtet::marching_tetrahedra(&field, level)
}

impl RunHooks for WorkerHooks {
    fn start(&mut self, ids: &Identities) -> Result<Option<Resume>, String> {
        self.identities = Some(ids.clone());
        if self.resume {
            self.load_resume(ids)
        } else {
            Ok(None)
        }
    }

    fn iteration(&mut self, ctx: &IterationContext) -> bool {
        if self.error.is_some() {
            return false;
        }
        match self.on_iteration(ctx) {
            Ok(go_on) => go_on,
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use crate::optimize::RunState;
    use crate::run::{read_checkpoint, write_checkpoint};

    /// The imported candidate goes back to the design frame; tags and winding survive.
    #[test]
    fn design_frame_copy_undoes_orientation_and_bed_placement() {
        let dir = std::env::temp_dir().join(format!("gd-frame-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let design = gendesign_meshops::TriMesh {
            positions: vec![
                [-30.0, 0.0, 0.0],
                [30.0, 0.0, 0.0],
                [0.0, 40.0, 0.0],
                [0.0, 0.0, 82.0],
            ],
            triangles: vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]],
            tags: vec![0, 1, 2, 3],
        };
        // +Y up, centred on a 220 mm bed, as spec.resolved.json records it.
        let t = crate::problem::Transform {
            rotation: [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
            translation_mm: [110.0, 151.0, 0.0],
        };
        let mut printed = design.clone();
        for p in &mut printed.positions {
            *p = t.point(*p);
        }
        std::fs::write(
            dir.join("part.3mf"),
            gendesign_meshops::threemf::write(&printed, "part").unwrap(),
        )
        .unwrap();
        std::fs::write(
            dir.join("spec.resolved.json"),
            serde_json::to_vec(&serde_json::json!({"transform": t})).unwrap(),
        )
        .unwrap();
        let read = super::resolved_transform(&dir.join("spec.resolved.json")).unwrap();
        assert_eq!(read, t);
        super::write_design_frame(&dir.join("part.3mf"), &read, &dir.join("part-design.3mf"))
            .unwrap();
        let back = gendesign_meshops::threemf::read_file(&dir.join("part-design.3mf")).unwrap();
        assert_eq!(back.len(), 1);
        let m = &back[0].mesh;
        assert_eq!(m.triangles.len(), design.triangles.len());
        assert_eq!(m.tags, design.tags);
        for tri in 0..m.triangles.len() {
            for k in 0..3 {
                let a = m.positions[m.triangles[tri][k] as usize];
                let b = design.positions[design.triangles[tri][k] as usize];
                assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-9), "{a:?} vs {b:?}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// resume.json names its checkpoint by hash; a different checkpoint.bin
    /// (same iteration count) is refused.
    #[test]
    fn resume_refuses_a_swapped_checkpoint() {
        let dir = std::env::temp_dir().join(format!("gd-resume-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("resume")).unwrap();
        let ckpt = dir.join("resume/checkpoint.bin");
        fn state(x: &[f64]) -> RunState<'_> {
            RunState {
                iteration: 0,
                beta: 1.0,
                at_beta: 0,
                lambda: None,
                normalizers: &[1.0],
                x,
                moves: &[0.2, 0.2],
                prev_step: &[0.0, 0.0],
            }
        }
        write_checkpoint(&ckpt, &state(&[0.5, 0.5])).unwrap();
        let ids = crate::run::Identities {
            study: "s".into(),
            grid: "g".into(),
            backend: "jacobi".into(),
            algorithm: "a".into(),
        };
        let rec = super::ResumeRecord {
            identities: ids.clone(),
            attempt: 0,
            volume_fraction: 0.3,
            iteration: 0,
            checkpoint_sha256: crate::run::sha256_hex(&std::fs::read(&ckpt).unwrap()),
        };
        std::fs::write(
            dir.join("resume/resume.json"),
            serde_json::to_vec(&rec).unwrap(),
        )
        .unwrap();
        let mut hooks = super::WorkerHooks {
            dir: dir.clone(),
            resume: true,
            identities: None,
            rows: 0,
            last: None,
            filter: None,
            error: None,
            parent: 0,
        };
        assert!(hooks.load_resume(&ids).unwrap().is_some());
        write_checkpoint(&ckpt, &state(&[0.4, 0.6])).unwrap();
        let e = hooks.load_resume(&ids).unwrap_err();
        assert!(
            e.starts_with("GENERATION_RESUME_CHECKPOINT_MISMATCH"),
            "{e}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn checkpoint_round_trips() {
        let dir = std::env::temp_dir().join(format!("gd-ckpt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("checkpoint.bin");
        let x = [0.1, 0.5, 1.0];
        let moves = [0.2, 0.14, 0.2];
        let prev = [0.0, -0.01, 0.02];
        for lambda in [Some(3.5), None] {
            write_checkpoint(
                &path,
                &RunState {
                    iteration: 20,
                    beta: 4.0,
                    at_beta: 3,
                    lambda,
                    normalizers: &[1.5, 2.5],
                    x: &x,
                    moves: &moves,
                    prev_step: &prev,
                },
            )
            .unwrap();
            let r = read_checkpoint(&path).unwrap();
            assert_eq!(
                (r.iteration, r.beta, r.at_beta, r.lambda),
                (20, 4.0, 3, lambda)
            );
            assert_eq!(r.normalizers, vec![1.5, 2.5]);
            assert_eq!(
                (r.x, r.moves, r.prev_step),
                (x.to_vec(), moves.to_vec(), prev.to_vec())
            );
        }
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.pop();
        std::fs::write(&path, &bytes).unwrap();
        assert!(read_checkpoint(&path).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
