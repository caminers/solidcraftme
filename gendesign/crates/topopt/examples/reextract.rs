//! Re-run only the exact output stage from a finished run's `density.vti`, for
//! tuning extraction settings without optimizing again. The design variables
//! come from the VTI's float32 `x` field, so results can differ from a full
//! run in the last bits.
//!
//!   cargo run --release -p gendesign-topopt --example reextract -- \
//!       SPEC_JSON RUN_DIR OUT_DIR [FIELD_SMOOTH_MM] [SMOOTH_PASSES]
use gendesign_topopt::exact_output::{self, ExactInput};
use gendesign_topopt::grid::CellClass;
use gendesign_topopt::optimize::Optimizer;
use gendesign_topopt::problem;
use gendesign_topopt::projection;
use gendesign_topopt::solver::SolverKind;
use gendesign_topopt::spec::Spec;
use std::path::Path;

fn read_x(vti: &Path, cells: usize) -> Result<Vec<f64>, String> {
    let s = std::fs::read_to_string(vti).map_err(|e| e.to_string())?;
    let start = s
        .find("Name=\"x\"")
        .ok_or("no x field in the VTI (ascii expected)")?;
    let body = &s[start..];
    let open = body.find('>').ok_or("bad VTI")? + 1;
    let close = body.find("</DataArray>").ok_or("bad VTI")?;
    let x: Vec<f64> = body[open..close]
        .split_whitespace()
        .map(|t| t.parse::<f64>().map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    if x.len() != cells {
        return Err(format!("x has {} values, grid has {cells}", x.len()));
    }
    Ok(x)
}

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 4 {
        return Err(
            "usage: reextract SPEC RUN_DIR OUT_DIR [FIELD_SMOOTH_MM] [SMOOTH_PASSES]".into(),
        );
    }
    let spec_path = Path::new(&a[1]);
    let mut spec: Spec =
        serde_json::from_str(&std::fs::read_to_string(spec_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    if let Some(v) = a.get(4) {
        spec.field_smooth_mm = Some(v.parse().map_err(|e| format!("{e}"))?);
    }
    if let Some(v) = a.get(5) {
        spec.smooth_passes = Some(v.parse().map_err(|e| format!("{e}"))?);
    }
    let base = spec_path.parent().unwrap_or(Path::new("."));
    let (p, setup) = problem::build_in(&spec, base)?;
    let x = read_x(&Path::new(&a[2]).join("density.vti"), p.grid.cells())?;
    // Density filter, then the overhang filter when the spec turns it on.
    let tilde = gendesign_topopt::optimize::printed_field(&p, &x)?;
    let field: Vec<f64> = p
        .classes
        .iter()
        .zip(&tilde)
        .map(|(c, t)| match c {
            CellClass::Design => *t,
            CellClass::Preserve => 1.0,
            _ => 0.0,
        })
        .collect();
    let level = projection::inverse(p.params.threshold, p.params.beta_max, p.params.eta);
    let out = Path::new(&a[3]);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let o = exact_output::run(
        &ExactInput {
            name: &spec.name,
            grid: &p.grid,
            classes: &p.classes,
            field: &field,
            threshold: level,
            geometry: p.exact.as_ref().ok_or("not a mesh-body spec")?,
            printer: &spec.printer,
            usable_extent_mm: setup.usable_extent_mm,
        },
        out,
    )?;
    println!(
        "written {} volume {:.1} mm3 checks {:?} failures {:?}",
        o.written, o.check.volume, o.report.checks, o.report.failures
    );
    for w in &o.warnings {
        println!("warning: {w}");
    }
    println!("slivers {:?}", o.report.slivers);
    // COMPLIANCE=1: FE compliance of the original design against a binary
    // design rebuilt from the smoothed field (same filter and projection).
    if std::env::var("COMPLIANCE").is_ok_and(|v| v == "1") {
        let sigma = p.exact.as_ref().map_or(0.0, |g| g.field_smooth_mm);
        let smoothed = exact_output::smooth_field(&p.grid, &p.classes, &field, sigma);
        let x2: Vec<f64> = (0..x.len())
            .map(|e| match p.classes[e] {
                CellClass::Design => f64::from(u8::from(smoothed[e] > level)),
                _ => x[e],
            })
            .collect();
        let mut opt = Optimizer::new(&p, SolverKind::Auto.backend(p.grid.cells()))?;
        let beta = p.params.beta_max;
        let rtol = p.params.rtol_final;
        let a = opt.evaluate(&x, beta, rtol, false)?;
        let b = opt.evaluate(&x2, beta, rtol, false)?;
        let x0: Vec<f64> = (0..x.len())
            .map(|e| match p.classes[e] {
                CellClass::Design => f64::from(u8::from(field[e] > level)),
                _ => x[e],
            })
            .collect();
        let c = opt.evaluate(&x0, beta, rtol, false)?;
        println!(
            "compliance original {:?} vf {:.4} | binary unsmoothed {:?} vf {:.4} | binary smoothed {:?} vf {:.4}",
            a.compliance_j,
            a.volume_fraction,
            c.compliance_j,
            c.volume_fraction,
            b.compliance_j,
            b.volume_fraction
        );
    }
    Ok(())
}
