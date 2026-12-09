//! `gendesign check-part`: the strength reanalysis and the printability
//! report on an existing part mesh (Stage 3 M3; SPEC.md "check-part").
use crate::printability::{self, PrintabilityReport};
use crate::problem;
use crate::report;
use crate::run;
use crate::solver::SolverKind;
use crate::spec::Spec;
use crate::strength::{self, StrengthReport};
use crate::vti::{self, CellField};
use gendesign_meshops::{MeshCheck, TriMesh};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub fn usage() -> &'static str {
    "usage: gendesign check-part --spec SPEC_JSON --part PART_STL --out DIR [--frame part|printer] \
     [--z-shift MM] [--threads N] [--solver jacobi|gmg|auto|cuda] [--quiet]  (strength reanalysis and \
     printability report of an existing part under the spec's orientation, loads, supports and \
     support variants; writes check.json and stress.vti, exits non-zero if the strength check \
     fails. --frame part (default): the mesh is in the spec's part frame, as modelled or edited; \
     --frame printer: as written by generate (on the bed), moved down by --z-shift or by \
     part.extraction.z_shift_mm of a report.json next to it)"
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Frame {
    Part,
    Printer,
}

pub struct CheckOptions {
    pub spec: PathBuf,
    pub part: PathBuf,
    pub out: PathBuf,
    pub frame: Frame,
    pub z_shift_mm: Option<f64>,
    pub threads: usize,
    pub solver: Option<SolverKind>,
    pub progress: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckStrength {
    /// "pass", "fail" or "not_run" (the mesh is not a closed solid, or the
    /// reanalysis could not be set up: see `message`).
    pub verdict: &'static str,
    pub target_sf: f64,
    pub sf_achieved: Option<f64>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    pub governing: Option<strength::Governing>,
    pub analysis: Option<StrengthReport>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CheckTiming {
    pub threads: usize,
    pub setup_s: f64,
    pub strength_s: f64,
    pub printability_s: f64,
    pub total_s: f64,
}

/// `check.json`.
#[derive(Clone, Debug, Serialize)]
pub struct CheckReport {
    pub name: String,
    pub stage: &'static str,
    pub fidelity: &'static str,
    pub summary: String,
    pub spec_file: String,
    pub part_file: String,
    pub frame: Frame,
    /// Printer frame of the optimizer = on the bed - (0, 0, z_shift).
    pub z_shift_mm: f64,
    pub material: crate::material::MaterialPreset,
    pub material_assumption: &'static str,
    pub assumptions: Vec<String>,
    /// The mesh as read (welded exactly), in its own frame.
    pub part_mesh: MeshCheck,
    pub strength: CheckStrength,
    pub printability: PrintabilityReport,
    pub warnings: Vec<String>,
    pub not_modelled: Vec<&'static str>,
    pub timing: CheckTiming,
}

/// Parse CLI arguments after the subcommand name and run.
pub fn cli(args: &[String]) -> Result<(), String> {
    let mut o = CheckOptions {
        spec: PathBuf::new(),
        part: PathBuf::new(),
        out: PathBuf::new(),
        frame: Frame::Part,
        z_shift_mm: None,
        threads: 0,
        solver: None,
        progress: true,
    };
    let (mut spec, mut part, mut out) = (None, None, None);
    let mut i = 0;
    let val = |i: usize| args.get(i + 1).cloned().ok_or_else(|| usage().to_string());
    while i < args.len() {
        match args[i].as_str() {
            "--spec" => spec = Some(val(i)?),
            "--part" => part = Some(val(i)?),
            "--out" => out = Some(val(i)?),
            "--frame" => {
                o.frame = match val(i)?.as_str() {
                    "part" => Frame::Part,
                    "printer" => Frame::Printer,
                    _ => return Err(format!("CHECK_FRAME_INVALID: {}", usage())),
                }
            }
            "--z-shift" => {
                o.z_shift_mm = Some(
                    val(i)?
                        .parse()
                        .map_err(|_| "CHECK_Z_SHIFT_INVALID".to_string())?,
                )
            }
            "--threads" => {
                o.threads = val(i)?
                    .parse()
                    .map_err(|_| "CHECK_THREADS_INVALID".to_string())?
            }
            "--solver" => o.solver = Some(SolverKind::parse(&val(i)?)?),
            "--quiet" => {
                o.progress = false;
                i += 1;
                continue;
            }
            _ => return Err(usage().into()),
        }
        i += 2;
    }
    let (Some(spec), Some(part), Some(out)) = (spec, part, out) else {
        return Err(usage().into());
    };
    o.spec = spec.into();
    o.part = part.into();
    o.out = out.into();
    let r = check_part(&o)?;
    println!("{}", r.summary);
    match r.strength.verdict {
        "pass" => Ok(()),
        "fail" => Err(format!(
            "CHECK_PART_STRENGTH_FAILED: {}{}; see check.json",
            r.strength.message,
            r.strength
                .hint
                .as_ref()
                .map(|h| format!(". Hint: {h}"))
                .unwrap_or_default()
        )),
        _ => Err(format!(
            "CHECK_PART_NOT_ANALYSED: {}; see check.json",
            r.strength.message
        )),
    }
}

fn z_shift_from_report(part: &Path) -> Result<f64, String> {
    let dir = match part.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let path = dir.join("report.json");
    let text = std::fs::read_to_string(&path).map_err(|_| {
        format!(
            "CHECK_Z_SHIFT_UNKNOWN: --frame printer needs --z-shift MM or a report.json next to \
             the part ({} not readable)",
            path.display()
        )
    })?;
    let v: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("CHECK_REPORT_PARSE {}: {e}", path.display()))?;
    v.pointer("/part/extraction/z_shift_mm")
        .and_then(serde_json::Value::as_f64)
        .ok_or_else(|| {
            format!(
                "CHECK_Z_SHIFT_UNKNOWN: {} has no part.extraction.z_shift_mm; pass --z-shift MM",
                path.display()
            )
        })
}

/// Run the check and write `check.json` (and `stress.vti` when analysed).
pub fn check_part(o: &CheckOptions) -> Result<CheckReport, String> {
    let t0 = Instant::now();
    let text = std::fs::read_to_string(&o.spec)
        .map_err(|e| format!("SPEC_READ {}: {e}", o.spec.display()))?;
    std::fs::create_dir_all(&o.out).map_err(|e| format!("OUT_DIR {}: {e}", o.out.display()))?;
    for stale in ["check.json", "stress.vti"] {
        let f = o.out.join(stale);
        if f.exists() {
            std::fs::remove_file(&f).map_err(|e| format!("OUT_DIR_CLEAN {}: {e}", f.display()))?;
        }
    }
    let spec = Spec::from_json(&text)?;
    let threads = if o.threads == 0 {
        std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .min(run::DEFAULT_MAX_THREADS)
    } else {
        o.threads
    };
    let pool = crate::thread_pool(threads)?;
    let threads_used = pool.current_num_threads();
    let base_dir = match o.spec.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    pool.install(|| check_in_pool(o, &spec, &base_dir, threads_used, t0))
}

fn check_in_pool(
    o: &CheckOptions,
    spec: &Spec,
    base_dir: &Path,
    threads: usize,
    t0: Instant,
) -> Result<CheckReport, String> {
    let (problem, setup) = problem::build_in(spec, base_dir)?;
    let cfg = run::strength_config(spec, &problem, &setup)?;
    let mut mesh = gendesign_meshops::stl::read_any_file(&o.part)?;
    mesh.weld_exact();
    let part_mesh = gendesign_meshops::check(&mesh);
    // `opt`: printer frame of the optimizer (before the bed shift); `bed`: as
    // it would sit on the bed.
    let (opt, z_shift) = match o.frame {
        Frame::Printer => {
            let z = match o.z_shift_mm {
                Some(z) => z,
                None => z_shift_from_report(&o.part)?,
            };
            let mut m = mesh.clone();
            m.translate([0.0, 0.0, -z]);
            (m, z)
        }
        Frame::Part => {
            let mut m = mesh.clone();
            for p in &mut m.positions {
                *p = setup.transform.point(*p);
            }
            let zmin = m.bbox().map_or(0.0, |(lo, _)| lo[2]);
            (m, 0.0 - zmin + 0.0)
        }
    };
    let mut bed = opt.clone();
    bed.translate([0.0, 0.0, z_shift]);
    let mut warnings = setup.warnings.clone();
    // A frame mix-up puts the part off the optimizer grid.
    let g = &problem.grid;
    if let Some((lo, hi)) = opt.bbox() {
        let gmax = [g.nx, g.ny, g.nz].map(|n| n as f64 * g.h_mm);
        let slack = 2.0 * g.h_mm;
        let off = (0..3)
            .any(|a| lo[a] < g.origin_mm[a] - slack || hi[a] > g.origin_mm[a] + gmax[a] + slack);
        if off {
            return Err(format!(
                "CHECK_PART_OFF_GRID: the part (printer frame {lo:?} to {hi:?} mm) does not lie in \
                 the spec's grid ({:?} to {:?} mm); wrong --frame or --z-shift?",
                g.origin_mm,
                [0, 1, 2].map(|a| g.origin_mm[a] + gmax[a])
            ));
        }
    }
    let setup_s = t0.elapsed().as_secs_f64();
    let t1 = Instant::now();
    let kind = o.solver.or(spec.solver).unwrap_or(SolverKind::Auto);
    let analysed = if part_mesh.watertight {
        if o.progress {
            eprintln!(
                "check-part: {} triangles, volume {:.1} mm3; strength reanalysis on {} support \
                 set(s), {} case(s)",
                mesh.triangles.len(),
                part_mesh.volume,
                1 + spec.support_variants.len(),
                spec.load_cases.len()
            );
        }
        Some(strength::analyse(&strength::StrengthInput {
            boundary: &problem.boundary,
            base_grid: &problem.grid,
            filter_radius_mm: problem.filter_radius_mm,
            material: &setup.material,
            target_sf: cfg.target_sf,
            part: &opt,
            solver: kind,
            max_pcg_iterations: problem.params.max_pcg_iterations,
            optimizer_compliance_j: None,
            z_shift_mm: z_shift,
            refinement: None,
        }))
    } else {
        None
    };
    let strength_s = t1.elapsed().as_secs_f64();
    let (strength_block, analysis) = match analysed {
        Some(Ok(a)) => {
            let r = &a.report;
            let passes = r.passes;
            let governing = r.governing.clone();
            let mode = governing.as_ref().map_or("unknown", |g| g.mode);
            let at = governing
                .as_ref()
                .map(|g| {
                    format!(
                        "{} in case {} on supports {}{}",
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
                    )
                })
                .unwrap_or_default();
            let message = if passes {
                format!(
                    "pass: SF {:.2} >= target {} (governing {at})",
                    r.sf_achieved, cfg.target_sf
                )
            } else if !r.blocked.is_empty() {
                format!(
                    "STRENGTH_{}: the computed SF {:.2} cannot be trusted: {}",
                    if r.blocked_verdict == Some("not_run") {
                        "NOT_RUN"
                    } else {
                        "FAILED"
                    },
                    r.sf_achieved,
                    r.blocked.join("; ")
                )
            } else {
                format!(
                    "STRENGTH_FAILED: SF {:.2} < target {} ({at})",
                    r.sf_achieved, cfg.target_sf
                )
            };
            for w in &r.warnings {
                warnings.push(format!("STRENGTH: {w}"));
            }
            (
                CheckStrength {
                    verdict: if passes {
                        "pass"
                    } else {
                        r.blocked_verdict.unwrap_or("fail")
                    },
                    target_sf: cfg.target_sf,
                    sf_achieved: Some(r.sf_achieved),
                    message,
                    hint: (!passes).then(|| {
                        if r.blocked_verdict == Some("fail") {
                            strength::BROKEN_HINT.to_string()
                        } else {
                            strength::hint(mode)
                        }
                    }),
                    governing,
                    analysis: Some(a.report.clone()),
                },
                Some(a),
            )
        }
        Some(Err(e)) => (
            CheckStrength {
                verdict: "not_run",
                target_sf: cfg.target_sf,
                sf_achieved: None,
                message: format!("the reanalysis failed: {e}"),
                hint: None,
                governing: None,
                analysis: None,
            },
            None,
        ),
        None => (
            CheckStrength {
                verdict: "not_run",
                target_sf: cfg.target_sf,
                sf_achieved: None,
                message: format!(
                    "CHECK_PART_NOT_CLOSED: the mesh is not a closed, manifold, oriented solid \
                     ({} boundary edges, {} non-manifold edges, {} misoriented edges); the \
                     inside test needs one",
                    part_mesh.boundary_edges,
                    part_mesh.nonmanifold_edges,
                    part_mesh.misoriented_edges
                ),
                hint: None,
                governing: None,
                analysis: None,
            },
            None,
        ),
    };
    if o.progress {
        eprintln!("check-part strength: {}", strength_block.message);
    }
    if let Some(a) = &analysis {
        let f = &a.fields;
        let mut origin = f.grid.origin_mm;
        origin[2] += z_shift;
        vti::write(
            &o.out.join("stress.vti"),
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
    let t2 = Instant::now();
    let printability = printability::report(&printability::PrintabilityInput {
        mesh: &bed,
        part: o.part.display().to_string(),
        z_shift_mm: z_shift,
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
    let printability_s = t2.elapsed().as_secs_f64();
    warnings.extend(printability.warnings.iter().cloned());
    let mut not_modelled: Vec<&'static str> = strength::NOT_MODELLED.to_vec();
    if !spec.support_variants.is_empty() {
        not_modelled.push(strength::NOT_MODELLED_LIFT_OFF);
    }
    let summary = summary_text(spec, &setup.material, &strength_block, &printability, &bed);
    let report = CheckReport {
        name: spec.name.clone(),
        stage: "Stage 3 M3 check-part",
        fidelity: report::FIDELITY,
        summary,
        spec_file: o.spec.display().to_string(),
        part_file: o.part.display().to_string(),
        frame: o.frame,
        z_shift_mm: z_shift,
        material: setup.material.clone(),
        material_assumption: crate::material::SOLID_PRINT_ASSUMPTION,
        assumptions: vec![
            crate::material::SOLID_PRINT_ASSUMPTION.into(),
            "Material axes: printer X/Y in-plane, Z interlayer (identity material frame).".into(),
            run::STRENGTH_ASSUMPTION.into(),
        ],
        part_mesh,
        strength: strength_block,
        printability,
        warnings,
        not_modelled,
        timing: CheckTiming {
            threads,
            setup_s,
            strength_s,
            printability_s,
            total_s: t0.elapsed().as_secs_f64(),
        },
    };
    let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    let path = o.out.join("check.json");
    std::fs::write(&path, text + "\n").map_err(|e| format!("WRITE {}: {e}", path.display()))?;
    Ok(report)
}

fn summary_text(
    spec: &Spec,
    m: &crate::material::MaterialPreset,
    s: &CheckStrength,
    p: &PrintabilityReport,
    bed: &TriMesh,
) -> String {
    format!(
        "{} check-part: strength{}: {}. Print: {:.1} cm3 ({:.1} g at 100% infill), extent {:.1} x \
         {:.1} x {:.1} mm, {:.0} mm2 bed contact, {:.0} mm2 overhang beyond 45 deg, {} thin-wall \
         regions, about {:.1}-{:.1} h; {} triangles. Material: {} ({}); solid print assumed: 100% \
         infill, 4 walls, 0.2 mm layers (sparse infill invalidates the numbers). {}.",
        spec.name,
        if s.verdict == "not_run" {
            " not run"
        } else {
            ""
        },
        s.message,
        p.volume_cm3,
        p.mass_g,
        p.extent_mm[0],
        p.extent_mm[1],
        p.extent_mm[2],
        p.bed_contact_mm2,
        p.overhangs.area_mm2,
        p.thin_walls.as_ref().map_or(0, |t| t.region_count),
        p.print_time_h[0],
        p.print_time_h[1],
        bed.triangles.len(),
        m.label,
        run::material_source(m.source),
        report::FIDELITY
    )
}
