//! Strength reanalysis of a written part, for measurement:
//! `strength_check SPEC PART_STL Z_SHIFT_MM [REFINEMENT] [THREADS]`.
//! `Z_SHIFT_MM` is `exact_output.z_shift_mm` (or `part.extraction.z_shift_mm`)
//! of the run that wrote the part; REFINEMENT is 1 (h), 2 (h/2) or auto.
use gendesign_topopt::{problem, solver::SolverKind, spec::Spec, strength};
use std::path::Path;

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 4 {
        return Err("usage: strength_check SPEC PART_STL Z_SHIFT_MM [1|2|auto] [THREADS]".into());
    }
    let spec_path = Path::new(&a[1]);
    let text = std::fs::read_to_string(spec_path).map_err(|e| e.to_string())?;
    let spec = Spec::from_json(&text)?;
    let z: f64 = a[3].parse().map_err(|_| "Z_SHIFT_MM")?;
    let refinement = match a.get(4).map(String::as_str) {
        Some("1") => Some(1),
        Some("2") => Some(2),
        _ => None,
    };
    let threads: usize = a.get(5).and_then(|t| t.parse().ok()).unwrap_or(8);
    let pool = gendesign_topopt::thread_pool(threads)?;
    pool.install(|| {
        let base = spec_path.parent().unwrap_or(Path::new("."));
        let (p, setup) = problem::build_in(&spec, base)?;
        let mut mesh = gendesign_meshops::stl::read_any_file(Path::new(&a[2]))?;
        mesh.weld_exact();
        mesh.translate([0.0, 0.0, -z]);
        let t = std::time::Instant::now();
        let out = strength::analyse(&strength::StrengthInput {
            boundary: &p.boundary,
            base_grid: &p.grid,
            filter_radius_mm: p.filter_radius_mm,
            material: &setup.material,
            target_sf: setup.material.safety_factor,
            part: &mesh,
            solver: SolverKind::Auto,
            max_pcg_iterations: p.params.max_pcg_iterations,
            optimizer_compliance_j: None,
            z_shift_mm: z,
            refinement,
        })?;
        let r = &out.report;
        println!(
            "grid {:?} h {} ({} cells, {} solid), {} sets x {} cases, SF {:.3} {:?}, {:.2} s wall",
            r.analysis_grid.grid.dims(),
            r.analysis_grid.grid.h_mm,
            r.analysis_grid.cells,
            r.analysis_grid.solid_cells,
            r.support_sets.len(),
            p.cases.len(),
            r.sf_achieved,
            r.governing.as_ref().map(|g| (g.mode, &g.case, &g.supports)),
            t.elapsed().as_secs_f64()
        );
        println!("timing {:?}", r.timing);
        for c in &r.results {
            println!(
                "  {}/{}: C {:.4e} J, max|u| {:.4} mm, SF {:.2} ({}), {} PCG its, rel res {:.1e}",
                c.supports,
                c.case,
                c.compliance_j,
                c.max_displacement_mm,
                c.sf,
                c.mode,
                c.pcg_iterations,
                c.relative_residual
            );
        }
        Ok(())
    })
}
