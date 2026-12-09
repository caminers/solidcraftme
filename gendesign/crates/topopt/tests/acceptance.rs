//! Stage 3 M1 acceptance checks T1-T4 and the M1b check T5
//! (docs/stage-3-plan.md) plus the thread-count determinism checks and small
//! end-to-end `generate` runs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gendesign_analysis::fem::{self, Constraint, ElasticCase, HexMesh, NodalForce};
use gendesign_topopt::gmg::{GmgConfig, GmgPcg32};
use gendesign_topopt::grid::CellClass;
use gendesign_topopt::optimize::Optimizer;
use gendesign_topopt::problem::{self, Problem, Setup};
use gendesign_topopt::solver::{JacobiPcg, SolverBackend, SolverKind};
use gendesign_topopt::spec::Spec;
use serde_json::json;

fn spec(v: serde_json::Value) -> Spec {
    serde_json::from_value(v).unwrap()
}

fn build(v: serde_json::Value) -> (Problem, Setup) {
    problem::build(&spec(v)).unwrap()
}

/// 48 x 16 x 8 mm cantilever at 1 mm voxels (scaled by `s`): a one-voxel
/// preserved wall on x = 0 (fixed), a small preserved pad at the middle of
/// the free end carrying 1 N downward.
fn cantilever(nx: usize, ny: usize, nz: usize, vf: f64, iterations: usize) -> serde_json::Value {
    let (x, y, z) = (nx as f64, ny as f64, nz as f64);
    let (py0, py1) = (y / 2.0 - y / 8.0, y / 2.0 + y / 8.0);
    let (pz0, pz1) = (z / 2.0 - z / 8.0, z / 2.0 + z / 8.0);
    json!({
        "name": "cantilever3d",
        "design_space": [{"name": "box", "min": [0, 0, 0], "max": [x, y, z]}],
        "preserve": [
            {"name": "wall", "min": [0, 0, 0], "max": [1, y, z]},
            {"name": "pad", "min": [x - 1.0, py0, pz0], "max": [x, py1, pz1]}
        ],
        "regions": {
            "fixed": {"min": [0, 0, 0], "max": [0, y, z]},
            "tip": {"min": [x, py0, pz0], "max": [x, py1, pz1]}
        },
        "load_cases": [{
            "name": "tip",
            "loads": [{"region": "tip", "force_n": [0, 0, -1]}],
            "supports": [{"region": "fixed"}]
        }],
        "voxel_mm": 1.0,
        "volume_fraction": vf,
        "grid_multiple": 1,
        "optimizer": {"max_iterations": iterations}
    })
}

fn rel_l2(a: &[f64], b: &[f64]) -> f64 {
    let num: f64 = a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum();
    let den: f64 = b.iter().map(|y| y * y).sum();
    (num / den).sqrt()
}

/// T1: the matrix-free operator, KE0, the orientation rotation and the BC
/// mapping agree with `gendesign_analysis::fem::solve` on the same HexMesh.
#[test]
fn operator_matches_fem() {
    let (p, setup) = build(json!({
        "name": "t1",
        "design_space": [{"name": "box", "min": [0, 0, 0], "max": [4, 3, 2]}],
        "preserve": [{"name": "all", "min": [0, 0, 0], "max": [4, 3, 2]}],
        "regions": {
            "fixed": {"min": [0, 0, 0], "max": [0, 3, 2]},
            "tip": {"min": [4, 0, 0], "max": [4, 3, 2]}
        },
        "load_cases": [{
            "name": "tip",
            "loads": [{"region": "tip", "force_n": [2.0, 3.0, -10.0]}],
            "supports": [{"region": "fixed"}]
        }],
        "orientation": {"up": "+X", "rotate_z_deg": 90},
        "voxel_mm": 1.0,
        "volume_fraction": 0.5,
        "grid_multiple": 1
    }));
    let g = &p.grid;
    assert_eq!(g.cells(), 24);
    assert!(p.classes.iter().all(|c| *c == CellClass::Preserve));
    let mut backend = JacobiPcg::new();
    let frozen = vec![false; g.cells()];
    backend.setup(g, &frozen, &p.fixed, &p.ke0).unwrap();
    let mut u = vec![0.0; g.dofs()];
    // 1e-12 on the true residual, far below the 1e-8 gate. (At 1e-14 the
    // true residual stalls at 2.5e-14, which M1 reported as converged from
    // the recurrence residual.)
    let stats = backend
        .solve(&p.cases[0].rhs, &mut u, 1e-12, 10_000)
        .unwrap();
    assert!(stats.converged, "{stats:?}");

    // The same model in the part frame, metres, for the Stage 2 solver.
    let t = &setup.transform;
    let nodes_m: Vec<[f64; 3]> = (0..g.nodes())
        .map(|n| t.point_to_part(g.node_mm(n)).map(|v| v * 1e-3))
        .collect();
    let cells: Vec<[usize; 8]> = (0..g.cells()).map(|e| g.cell_nodes(e)).collect();
    let part_axis = |d: usize| {
        let mut e = [0.0; 3];
        e[d] = 1.0;
        let v = t.vector_to_part(e);
        (0..3)
            .max_by(|&i, &j| v[i].abs().total_cmp(&v[j].abs()))
            .unwrap()
    };
    let constraints: Vec<Constraint> = (0..g.dofs())
        .filter(|&i| p.fixed[i])
        .map(|i| Constraint {
            node: i / 3,
            axis: part_axis(i % 3),
            displacement_m: 0.0,
        })
        .collect();
    let forces: Vec<NodalForce> = (0..g.nodes())
        .filter(|&n| (0..3).any(|d| p.cases[0].rhs[3 * n + d] != 0.0))
        .map(|n| NodalForce {
            node: n,
            force_n: t.vector_to_part([0, 1, 2].map(|d| p.cases[0].rhs[3 * n + d])),
        })
        .collect();
    let mut material = setup.material.orthotropic();
    let r = t.rotation;
    material.material_to_part = [0, 1, 2].map(|row| [0, 1, 2].map(|col| r[col][row]));
    let sol = fem::solve(&ElasticCase {
        mesh: HexMesh { nodes_m, cells },
        material,
        constraints,
        forces,
    })
    .unwrap();
    let ours: Vec<f64> = (0..g.nodes())
        .flat_map(|n| t.vector_to_part([u[3 * n], u[3 * n + 1], u[3 * n + 2]]))
        .collect();
    let theirs: Vec<f64> = sol.displacement_m.iter().flatten().copied().collect();
    let err = rel_l2(&ours, &theirs);
    eprintln!(
        "T1 relative L2 = {err:.3e}, PCG iterations {}",
        stats.iterations
    );
    assert!(err < 1e-8, "relative L2 {err}");
}

/// T2: analytic sensitivities (SIMP, filter, projection at beta = 4, frozen
/// cells, two weighted cases) match central finite differences.
#[test]
fn fd_sensitivity() {
    fd_check(json!({}), "T2");
}

/// T2 with the Langelaar overhang filter on (M5): the same check through the
/// layer-wise smax/smin chain, with the preserve wall and pad and the obstacle
/// as frozen supports/voids.
#[test]
fn fd_sensitivity_overhang_filter() {
    fd_check(json!({"overhang_filter": {"enabled": true}}), "T2-overhang");
}

fn fd_check(optimizer: serde_json::Value, label: &str) {
    let (p, _) = build(json!({
        "optimizer": optimizer,
        "name": "t2",
        "design_space": [{"name": "box", "min": [0, 0, 0], "max": [6, 4, 3]}],
        "preserve": [
            {"name": "wall", "min": [0, 0, 0], "max": [1, 4, 3]},
            {"name": "pad", "min": [5, 1, 0], "max": [6, 3, 1]}
        ],
        "obstacles": [{"name": "hole", "min": [2.2, 1.2, 1.2], "max": [2.8, 2.8, 1.8]}],
        "obstacle_dilation_mm": 0.0,
        "regions": {
            "fixed": {"min": [0, 0, 0], "max": [0, 4, 3]},
            "pad_bottom": {"min": [5, 1, 0], "max": [6, 3, 0]},
            "pad_end": {"min": [6, 1, 0], "max": [6, 3, 1]}
        },
        "load_cases": [
            {"name": "down", "weight": 1.0,
             "loads": [{"region": "pad_end", "force_n": [0, 0, -5]}],
             "supports": [{"region": "fixed"}]},
            {"name": "side", "weight": 0.7,
             "loads": [{"region": "pad_bottom", "force_n": [1, 2, 0]}],
             "supports": [{"region": "fixed"}]}
        ],
        "voxel_mm": 1.0,
        "filter_radius_mm": 1.5,
        "volume_fraction": 0.4,
        "grid_multiple": 1
    }));
    assert!(p.classes.contains(&CellClass::Obstacle));
    let mut opt = Optimizer::new(&p, JacobiPcg::new()).unwrap();
    let mut seed = 12345u64;
    let mut x = p.initial_x.clone();
    for &e in opt.design_cells().to_vec().iter() {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        x[e] = 0.1 + 0.8 * ((seed >> 11) as f64 / (1u64 << 53) as f64);
    }
    let beta = 4.0;
    let rtol = 1e-14;
    opt.evaluate(&x, beta, rtol, true).unwrap();
    let grad = opt.grad.clone();
    let design = opt.design_cells().to_vec();
    let gmax = design.iter().map(|&e| grad[e].abs()).fold(0.0, f64::max);
    let step = 1e-5;
    let mut worst: f64 = 0.0;
    for k in 0..10 {
        let e = design[(k * 7 + 3) % design.len()];
        let mut xp = x.clone();
        xp[e] += step;
        let fp = opt.evaluate(&xp, beta, rtol, false).unwrap().objective;
        let mut xm = x.clone();
        xm[e] -= step;
        let fm = opt.evaluate(&xm, beta, rtol, false).unwrap().objective;
        let fd = (fp - fm) / (2.0 * step);
        let rel = (fd - grad[e]).abs() / grad[e].abs().max(1e-3 * gmax);
        worst = worst.max(rel);
        assert!(
            rel < 1e-4,
            "cell {e}: fd {fd} analytic {} rel {rel}",
            grad[e]
        );
    }
    // The volume gradient too.
    let e = design[5];
    let mut xp = x.clone();
    xp[e] += step;
    let mut xm = x.clone();
    xm[e] -= step;
    let fd = (opt.volume_of(&xp, beta) - opt.volume_of(&xm, beta)) / (2.0 * step);
    assert!((fd - opt.dv[e]).abs() < 1e-4 * opt.dv[e].abs());
    eprintln!("{label} worst relative error {worst:.3e}");
}

fn slice_ascii(p: &Problem, rho: &[f64], k: usize) -> String {
    let g = &p.grid;
    let mut s = String::new();
    for j in (0..g.ny).rev() {
        for i in 0..g.nx {
            let r = rho[g.cell(i, j, k)];
            s.push(if r > 0.75 {
                '#'
            } else if r > 0.25 {
                '+'
            } else {
                '.'
            });
        }
        s.push('\n');
    }
    s
}

/// T3: 48x16x8 cantilever at vf 0.3.
///
/// Mirror symmetry is checked with early solves at rtol 1e-3. At the
/// production rtol_early of 1e-2, the inexact warm-started solves seed a
/// mirror asymmetry of about 4e-6 in x that the OC dynamics amplify to about
/// 0.1 within ten iterations, so whether the final topology is symmetric
/// then depends on round-off (stage 3 M1 review, numerics P5). The
/// production-tolerance run is checked on volume, gray fraction and
/// compliance instead.
#[test]
fn cantilever3d() {
    let mut tight = cantilever(48, 16, 8, 0.3, 300);
    tight["optimizer"]["rtol_early"] = json!(1e-3);
    let (p, _) = build(tight);
    let mut opt = Optimizer::new(&p, JacobiPcg::new()).unwrap();
    let out = opt.run(|_, _| {}).unwrap();
    let (pp, _) = build(cantilever(48, 16, 8, 0.3, 300));
    let prod = Optimizer::new(&pp, JacobiPcg::new())
        .unwrap()
        .run(|_, _| {})
        .unwrap();
    let fe = &out.final_eval;
    let g = &p.grid;
    let mut sym_y: f64 = 0.0;
    let mut sym_z: f64 = 0.0;
    let (mut l1_y, mut l1_z, mut mass) = (0.0, 0.0, 0.0);
    for e in 0..g.cells() {
        let [i, j, k] = g.cell_ijk(e);
        let dy = (out.rho_phys[e] - out.rho_phys[g.cell(i, g.ny - 1 - j, k)]).abs();
        let dz = (out.rho_phys[e] - out.rho_phys[g.cell(i, j, g.nz - 1 - k)]).abs();
        sym_y = sym_y.max(dy);
        sym_z = sym_z.max(dz);
        l1_y += dy;
        l1_z += dz;
        mass += out.rho_phys[e];
    }
    eprintln!(
        "T3 symmetry: max |d| y {sym_y:.3} z {sym_z:.3}; relative L1 y {:.4} z {:.4}",
        l1_y / mass,
        l1_z / mass
    );
    let tail: Vec<String> = out
        .history
        .iter()
        .rev()
        .take(12)
        .map(|r| format!("{:.3}/{:?}", r.change, r.pcg_iterations))
        .collect();
    eprintln!("T3 last changes/pcg: {tail:?}");
    let betas: Vec<(usize, f64)> = out
        .history
        .windows(2)
        .filter(|w| w[0].beta != w[1].beta)
        .map(|w| (w[1].iteration, w[1].beta))
        .collect();
    eprintln!("T3 beta steps: {betas:?}");
    eprintln!(
        "T3: {} iterations, converged {}, vf {:.5}, gray {:.4}, C {:.5e} J, sym_y {sym_y:.2e}, sym_z {sym_z:.2e}",
        out.iterations, out.converged, fe.volume_fraction, fe.gray_fraction, fe.compliance_j[0]
    );
    eprintln!(
        "top layer (k = 7, x right, y up):\n{}",
        slice_ascii(&p, &out.rho_phys, 7)
    );
    eprintln!("mid layer (k = 4):\n{}", slice_ascii(&p, &out.rho_phys, 4));
    assert!(
        (fe.volume_fraction - 0.3).abs() < 1e-3,
        "vf {}",
        fe.volume_fraction
    );
    assert!(fe.gray_fraction < 0.05, "gray {}", fe.gray_fraction);
    assert!(sym_y <= 0.05, "mirror symmetry y {sym_y}");
    assert!(sym_z <= 0.05, "mirror symmetry z {sym_z}");
    // The objective decreased substantially from the initial design.
    assert!(out.history.last().unwrap().objective < 0.5 * out.history[0].objective);
    let pe = &prod.final_eval;
    eprintln!(
        "T3 production rtol: {} iterations, converged {}, vf {:.5}, gray {:.4}, C {:.5e} J",
        prod.iterations, prod.converged, pe.volume_fraction, pe.gray_fraction, pe.compliance_j[0]
    );
    assert!((pe.volume_fraction - 0.3).abs() < 1e-3);
    assert!(pe.gray_fraction < 0.05);
    let rel = (pe.compliance_j[0] - fe.compliance_j[0]).abs() / fe.compliance_j[0];
    assert!(rel < 0.02, "production vs tight compliance differ by {rel}");
}

/// T4: preserve cells stay at 1 and obstacle cells at 0, also in the part.
#[test]
fn masks() {
    let mut v = cantilever(24, 8, 8, 0.3, 15);
    v["preserve"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name": "boss", "min": [10, 2, 2], "max": [13, 6, 6]}));
    v["obstacle_dilation_mm"] = json!(0.0);
    v["obstacles"] = json!([
        {"name": "bolt", "min": [11, 3, 0], "max": [12, 5, 8]},
        {"name": "keepout", "min": [18, 0, 0], "max": [20, 8, 3]}
    ]);
    let (p, setup) = build(v);
    assert!(setup.counts.obstacle > 0 && setup.counts.preserve > 0);
    let mut opt = Optimizer::new(&p, JacobiPcg::new()).unwrap();
    let out = opt.run(|_, _| {}).unwrap();
    let part = gendesign_topopt::extract::extract(&p.grid, &p.classes, &out.rho_phys, 0.5);
    for (e, c) in p.classes.iter().enumerate() {
        match c {
            CellClass::Preserve => {
                assert_eq!(out.rho_phys[e], 1.0);
                assert!(part.solid[e]);
            }
            CellClass::Obstacle | CellClass::Outside => {
                assert_eq!(out.rho_phys[e], 0.0);
                assert!(!part.solid[e]);
            }
            CellClass::Design => {}
        }
    }
    // The bolt obstacle cuts the preserved boss (box-domain hole).
    let g = &p.grid;
    assert_eq!(p.classes[g.cell(11, 3, 4)], CellClass::Obstacle);
    assert_eq!(p.classes[g.cell(10, 3, 4)], CellClass::Preserve);
}

/// The compliance history is bit-identical for 1 and N threads.
#[test]
fn deterministic_across_thread_counts() {
    let (p, _) = build(cantilever(16, 8, 4, 0.3, 12));
    let run = |threads: usize| {
        gendesign_topopt::thread_pool(threads).unwrap().install(|| {
            let mut opt = Optimizer::new(&p, JacobiPcg::new()).unwrap();
            opt.run(|_, _| {}).unwrap()
        })
    };
    let a = run(1);
    let b = run(6);
    assert_eq!(a.history.len(), b.history.len());
    for (ra, rb) in a.history.iter().zip(&b.history) {
        assert_eq!(ra.objective.to_bits(), rb.objective.to_bits());
        assert_eq!(ra.compliance_j[0].to_bits(), rb.compliance_j[0].to_bits());
        assert_eq!(ra.volume_fraction.to_bits(), rb.volume_fraction.to_bits());
        assert_eq!(ra.pcg_iterations, rb.pcg_iterations);
    }
    assert!(
        a.x.iter()
            .zip(&b.x)
            .all(|(p, q)| p.to_bits() == q.to_bits())
    );
    assert_eq!(
        a.final_eval.compliance_j[0].to_bits(),
        b.final_eval.compliance_j[0].to_bits()
    );
}

/// Orientation changes the frame, not the physics, for an isotropic-in-plane
/// rotation about Z: compliance is identical within solver tolerance.
#[test]
fn rotation_about_z_preserves_compliance() {
    let mut a = cantilever(8, 4, 4, 0.5, 1);
    a["optimizer"]["rtol_final"] = json!(1e-12);
    a["optimizer"]["rtol_early"] = json!(1e-12);
    let mut b = a.clone();
    b["orientation"] = json!({"up": "+Z", "rotate_z_deg": 90});
    let ca = {
        let (p, _) = build(a);
        Optimizer::new(&p, JacobiPcg::new())
            .unwrap()
            .run(|_, _| {})
            .unwrap()
            .history[0]
            .compliance_j[0]
    };
    let cb = {
        let (p, _) = build(b);
        Optimizer::new(&p, JacobiPcg::new())
            .unwrap()
            .run(|_, _| {})
            .unwrap()
            .history[0]
            .compliance_j[0]
    };
    assert!((ca - cb).abs() < 1e-9 * ca, "{ca} vs {cb}");
}

/// End-to-end: the CLI pipeline writes every output and a watertight part.
#[test]
fn generate_writes_outputs() {
    let dir = std::env::temp_dir().join(format!("gendesign-topopt-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let spec_path = dir.join("spec.json");
    std::fs::write(&spec_path, cantilever(16, 8, 4, 0.35, 20).to_string()).unwrap();
    let out = dir.join("out");
    let report = gendesign_topopt::run::generate(&spec_path, &out, 2, false).unwrap();
    for f in [
        "part.stl",
        "density.vti",
        "history.json",
        "report.json",
        "spec.resolved.json",
        "checkpoint.bin",
    ] {
        assert!(out.join(f).is_file(), "{f} missing");
    }
    assert!(report.part.written && report.part.mesh.watertight && report.part.on_bed);
    let back = gendesign_meshops::stl::read_binary_file(&out.join("part.stl")).unwrap();
    assert_eq!(back.triangles.len(), report.part.mesh.triangles);
    let _ = std::fs::remove_dir_all(&dir);
}

/// T5 (M1b): the T3 cantilever optimized with GMG-PCG and with Jacobi-PCG
/// (both at T3's rtol_early 1e-3) reaches the same compliance within 1e-3,
/// and both solvers give the same compliance on the same final design.
#[test]
fn gmg_matches_jacobi_t3() {
    let mut v = cantilever(48, 16, 8, 0.3, 300);
    v["optimizer"]["rtol_early"] = json!(1e-3);
    let (p, _) = build(v);
    let jac = Optimizer::new(&p, JacobiPcg::new())
        .unwrap()
        .run(|_, _| {})
        .unwrap();
    let mut opt = Optimizer::new(&p, GmgPcg32::new()).unwrap();
    let gmg = opt.run(|_, _| {}).unwrap();
    assert!(gmg.history.iter().all(|r| r.solver == "gmg-pcg"));
    let (cj, cg) = (
        jac.final_eval.compliance_j[0],
        gmg.final_eval.compliance_j[0],
    );
    let rel = (cg - cj).abs() / cj;
    let mean = |o: &gendesign_topopt::optimize::Outcome| {
        let its: Vec<usize> = o.history.iter().map(|r| r.pcg_iterations[0]).collect();
        its.iter().sum::<usize>() as f64 / its.len() as f64
    };
    eprintln!(
        "T5: Jacobi C {cj:.6e} J ({} iterations, mean PCG {:.1}), GMG C {cg:.6e} J ({} iterations, mean PCG {:.1}), rel {rel:.2e}",
        jac.iterations,
        mean(&jac),
        gmg.iterations,
        mean(&gmg)
    );
    assert!(rel < 1e-3, "GMG vs Jacobi compliance differ by {rel}");
    assert!((gmg.final_eval.volume_fraction - 0.3).abs() < 1e-3);
    assert!(gmg.final_eval.gray_fraction < 0.05);
    // Same design, both solvers, tight tolerance.
    let beta = gmg.beta;
    let tight_g = opt.evaluate(&gmg.x, beta, 1e-10, false).unwrap();
    let mut jopt = Optimizer::new(&p, JacobiPcg::new()).unwrap();
    let tight_j = jopt.evaluate(&gmg.x, beta, 1e-10, false).unwrap();
    let same = (tight_g.compliance_j[0] - tight_j.compliance_j[0]).abs() / tight_j.compliance_j[0];
    eprintln!(
        "T5 same design at rtol 1e-10: GMG {} vs Jacobi {} PCG iterations, compliance rel diff {same:.2e}",
        tight_g.stats[0].iterations, tight_j.stats[0].iterations
    );
    assert!(same < 1e-8);
}

/// GMG runs (three levels with odd coarse dims) are bit-identical for 1 and
/// 6 threads.
#[test]
fn gmg_deterministic_across_thread_counts() {
    let (p, _) = build(cantilever(30, 10, 6, 0.3, 12));
    let run = |threads: usize| {
        gendesign_topopt::thread_pool(threads).unwrap().install(|| {
            let cfg = GmgConfig {
                coarse_max_dofs: 400,
                ..GmgConfig::default()
            };
            let mut opt = Optimizer::new(&p, GmgPcg32::with_config(cfg)).unwrap();
            let levels = opt.backend().info().unwrap().levels;
            assert_eq!(levels, vec![[30, 10, 6], [15, 5, 3], [8, 3, 2]]);
            opt.run(|_, _| {}).unwrap()
        })
    };
    let a = run(1);
    let b = run(6);
    assert_eq!(a.history.len(), b.history.len());
    for (ra, rb) in a.history.iter().zip(&b.history) {
        assert_eq!(ra.objective.to_bits(), rb.objective.to_bits());
        assert_eq!(ra.compliance_j[0].to_bits(), rb.compliance_j[0].to_bits());
        assert_eq!(ra.pcg_iterations, rb.pcg_iterations);
        assert_eq!(
            ra.relative_residuals[0].to_bits(),
            rb.relative_residuals[0].to_bits()
        );
    }
    assert!(
        a.x.iter()
            .zip(&b.x)
            .all(|(p, q)| p.to_bits() == q.to_bits())
    );
    assert_eq!(
        a.final_eval.compliance_j[0].to_bits(),
        b.final_eval.compliance_j[0].to_bits()
    );
}

/// `--solver` and the spec's `solver` select the backend, which report.json
/// and history.json record.
#[test]
fn generate_records_solver() {
    let dir = std::env::temp_dir().join(format!("gendesign-topopt-solver-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let spec_path = dir.join("spec.json");
    let mut v = cantilever(16, 8, 4, 0.35, 6);
    v["solver"] = json!("jacobi");
    std::fs::write(&spec_path, v.to_string()).unwrap();
    let out = dir.join("out");
    let r = gendesign_topopt::run::generate(&spec_path, &out, 2, false).unwrap();
    assert!(r.solver.starts_with("jacobi-pcg") && r.solver_selection == "jacobi (spec)");
    let r = gendesign_topopt::run::generate_with(&spec_path, &out, 2, false, Some(SolverKind::Gmg))
        .unwrap();
    assert!(r.solver.starts_with("gmg-pcg"), "{}", r.solver);
    assert_eq!(r.solver_selection, "gmg (--solver)");
    let history: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("history.json")).unwrap()).unwrap();
    assert!(
        history
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["solver"] == "gmg-pcg"
                && row["pcg_iterations"].as_array().unwrap().len() == 1)
    );
    assert_eq!(SolverKind::Auto.resolve(1000), SolverKind::Jacobi);
    assert_eq!(SolverKind::Auto.resolve(1_000_000), SolverKind::Gmg);
    let _ = std::fs::remove_dir_all(&dir);
}

/// M3 on the box path: `at_mm` is refused, and a support variant resolves
/// without touching the optimizer's support set or `spec.resolved.json` keys.
#[test]
fn box_path_at_mm_and_variants() {
    let base = cantilever(12, 4, 4, 0.3, 2);
    let (p0, s0) = build(base.clone());
    let mut v = base.clone();
    v["load_cases"][0]["loads"][0]["at_mm"] = json!([20, 2, 2]);
    let e = problem::build(&spec(v)).err().unwrap();
    assert!(e.contains("LOAD_AT_NEEDS_MESH_PIPELINE"), "{e}");
    let mut v = base.clone();
    v["support_variants"] =
        json!([{"name": "pinned", "supports": [{"region": "fixed", "dofs": "x"}]}]);
    let (p, s) = build(v);
    assert_eq!(p.fixed, p0.fixed);
    assert_eq!(p.support_variants[0].dofs.len(), s0.supports[0].nodes);
    let resolved = p.boundary.resolve(&p.grid, &p.classes).unwrap();
    assert_eq!(resolved.sets[0].fixed, p0.fixed);
    assert_eq!(resolved.sets[0].cases[0].rhs, p0.cases[0].rhs);
    assert_eq!(resolved.sets[1].supports.name, "pinned");
    // Without variants the resolved spec has no new keys.
    let j = serde_json::to_value(&s0).unwrap();
    assert!(j.get("support_variants").is_none());
    assert!(j["spec"].get("support_variants").is_none());
    assert!(j["loads"][0].get("at_mm").is_none());
    assert!(
        serde_json::to_value(&s)
            .unwrap()
            .get("support_variants")
            .is_some()
    );
}

/// Entered material properties must survive solving, mass calculation and the print recipe.
#[test]
fn custom_material_is_used_and_named_in_generation_outputs() {
    let dir =
        std::env::temp_dir().join(format!("gendesign-custom-material-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut input = cantilever(8, 4, 4, 0.65, 4);
    input["material"] = json!({"datasheet": {
        "label":"PETG test batch", "e_xy_pa":1.8e9,"e_z_pa":1.2e9,
        "tensile_xy_pa":48e6,"tensile_z_pa":18e6,"nu":0.32,"density_kg_m3":1270.0
    }});
    let path = dir.join("spec.json");
    std::fs::write(&path, input.to_string()).unwrap();
    let report = gendesign_topopt::run::generate(&path, &dir.join("out"), 2, false).unwrap();
    assert_eq!(report.material.e_xy_pa, 1.8e9);
    assert_eq!(report.material.e_z_pa, 1.2e9);
    assert_eq!(report.material.s_z_pa, 18e6);
    assert_eq!(report.material.density_kg_m3, 1270.0);
    assert!((report.part.mass_g - report.part.volume_cm3 * 1.27).abs() < 1e-12);
    assert!(!report.summary.contains("g PLA"));
    let recipe = &report.printability.as_ref().unwrap().recipe;
    assert_eq!(
        recipe.material,
        "PETG test batch (datasheet, not calibrated)"
    );
    assert!(report.part.written && report.part.mesh.watertight);
    let stored: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("out/report.json")).unwrap()).unwrap();
    assert_eq!(
        stored["printability"]["recipe"]["material"],
        recipe.material
    );
}
