//! M1b solver measurements (ignored; run explicitly):
//!
//! ```sh
//! cargo test --release -p gendesign-topopt --test gmg_bench -- --ignored --nocapture
//! ```
//!
//! Cold solves (x0 = 0) to rtol 1e-6 on the M1 demo problems, with the
//! element scales of (a) the initial design at beta = 1 and (b) the final M1
//! design (late beta, full SIMP contrast, read from its density.vti). Each
//! line gives the backend, update time, PCG iterations and solve time per
//! load case. Timings depend on machine load; log `uptime` next to them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gendesign_topopt::gmg::{CoarseStorage, GmgConfig, GmgPcg};
use gendesign_topopt::problem::{self, Problem};
use gendesign_topopt::solver::{JacobiPcg, SolverBackend};
use gendesign_topopt::spec::Spec;
use std::path::PathBuf;
use std::time::Instant;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_rho(vti: &PathBuf, cells: usize) -> Vec<f64> {
    let text = std::fs::read_to_string(vti).unwrap();
    let start = text.find("Name=\"rho_phys\"").unwrap();
    let body = &text[start..];
    let open = body.find('>').unwrap() + 1;
    let close = body.find("</DataArray>").unwrap();
    let v: Vec<f64> = body[open..close]
        .split_whitespace()
        .map(|t| t.parse().unwrap())
        .collect();
    assert_eq!(v.len(), cells);
    v
}

fn scales(p: &Problem, rho: &[f64]) -> Vec<f64> {
    let (penal, emin) = (p.params.penal, p.params.emin);
    rho.iter()
        .map(|r| emin + r.powf(penal) * (1.0 - emin))
        .collect()
}

fn run<B: SolverBackend>(label: &str, mut b: B, p: &Problem, s: &[f64], max_it: usize) -> f64 {
    let frozen: Vec<bool> = p.classes.iter().map(|c| c.is_void()).collect();
    b.setup(&p.grid, &frozen, &p.fixed, &p.ke0).unwrap();
    // Two updates: the second is the steady per-iteration cost (warm
    // eigenvector start).
    b.update(s).unwrap();
    let t = Instant::now();
    b.update(s).unwrap();
    let upd = t.elapsed().as_secs_f64();
    let mut line = format!("  {label:<34} update {upd:7.3}s |");
    let mut total = 0.0;
    for case in &p.cases {
        let mut x = vec![0.0; p.grid.dofs()];
        let t = Instant::now();
        let st = b.solve(&case.rhs, &mut x, 1e-6, max_it).unwrap();
        let dt = t.elapsed().as_secs_f64();
        total += dt;
        line += &format!(
            " {:5} it {:7.3}s{}",
            st.iterations,
            dt,
            if st.converged { "" } else { " (NOT CONVERGED)" }
        );
    }
    eprintln!("{line}");
    total
}

fn configs() -> Vec<(String, GmgConfig)> {
    let base = GmgConfig::default();
    let mut v = vec![("default".to_string(), base.clone())];
    for coarse_degree in [4, 6] {
        v.push((
            format!("coarse degree {coarse_degree}"),
            GmgConfig {
                coarse_degree,
                ..base.clone()
            },
        ));
    }
    for (degree, coarse_degree) in [(1, 4), (3, 6)] {
        v.push((
            format!("degree {degree}/{coarse_degree}"),
            GmgConfig {
                degree,
                coarse_degree,
                ..base.clone()
            },
        ));
    }
    for degree in [1, 3] {
        v.push((
            format!("degree {degree}"),
            GmgConfig {
                degree,
                ..base.clone()
            },
        ));
    }
    for range in [8.0, 30.0] {
        v.push((
            format!("range {range}"),
            GmgConfig {
                smoothing_range: range,
                ..base.clone()
            },
        ));
    }
    v.push((
        "element storage".into(),
        GmgConfig {
            storage: CoarseStorage::Element,
            ..base.clone()
        },
    ));
    v.push((
        "coarse_max_dofs 1000".into(),
        GmgConfig {
            coarse_max_dofs: 1_000,
            ..base.clone()
        },
    ));
    v.push((
        "coarse_max_dofs 20000".into(),
        GmgConfig {
            coarse_max_dofs: 20_000,
            ..base.clone()
        },
    ));
    v
}

#[test]
#[ignore]
fn gmg_bench() {
    let threads = 8;
    let pool = gendesign_topopt::thread_pool(threads).unwrap();
    for name in [
        "cantilever3d-48x16x8",
        "cantilever3d-120x40x20",
        "camera-bracket",
    ] {
        let dir = root().join("outputs/stage3-m1-20261029").join(name);
        let spec =
            Spec::from_json(&std::fs::read_to_string(dir.join("spec.json")).unwrap()).unwrap();
        let (p, _) = problem::build(&spec).unwrap();
        let cells = p.grid.cells();
        let final_rho = read_rho(&dir.join("density.vti"), cells);
        let initial_rho: Vec<f64> = p
            .classes
            .iter()
            .zip(&p.initial_x)
            .map(|(c, x)| match c {
                gendesign_topopt::grid::CellClass::Design => *x,
                gendesign_topopt::grid::CellClass::Preserve => 1.0,
                _ => 0.0,
            })
            .collect();
        for (field, rho) in [
            ("initial (beta 1)", &initial_rho),
            ("final (late beta)", &final_rho),
        ] {
            let s = scales(&p, rho);
            eprintln!(
                "{name} {}x{}x{} ({cells} cells, {} DOF), {field}, {threads} threads:",
                p.grid.nx,
                p.grid.ny,
                p.grid.nz,
                p.grid.dofs()
            );
            pool.install(|| {
                run("jacobi-pcg", JacobiPcg::new(), &p, &s, 20_000);
                for (label, cfg) in configs() {
                    run(
                        &format!("gmg fp32 {label}"),
                        GmgPcg::<f32>::with_config(cfg),
                        &p,
                        &s,
                        500,
                    );
                }
                run("gmg fp64 default", GmgPcg::<f64>::new(), &p, &s, 500);
            });
        }
    }
}

/// Full optimizations (warm-started, production tolerances) with a few
/// GMG settings; prints the solver time and PCG iterations per run.
#[test]
#[ignore]
fn gmg_optimizer_bench() {
    use gendesign_topopt::optimize::Optimizer;
    let pool = gendesign_topopt::thread_pool(8).unwrap();
    let base = GmgConfig::default();
    let configs = [
        ("default", base.clone()),
        (
            "coarse safety 1.1",
            GmgConfig {
                safety: 1.1,
                ..base.clone()
            },
        ),
        (
            "coarse safety 1.2",
            GmgConfig {
                safety: 1.2,
                ..base.clone()
            },
        ),
        (
            "coarse power 4",
            GmgConfig {
                power_iterations: 4,
                ..base.clone()
            },
        ),
    ];
    let names: Vec<String> = std::env::args()
        .filter_map(|a| a.strip_prefix("bench=").map(String::from))
        .collect();
    for name in ["camera-bracket", "cantilever3d-120x40x20"] {
        if !names.is_empty() && !names.iter().any(|n| n == name) {
            continue;
        }
        let dir = root().join("outputs/stage3-m1-20261029").join(name);
        let spec =
            Spec::from_json(&std::fs::read_to_string(dir.join("spec.json")).unwrap()).unwrap();
        let (p, _) = problem::build(&spec).unwrap();
        for (label, cfg) in &configs {
            let t = Instant::now();
            let (out, info) = pool.install(|| {
                let mut opt = Optimizer::new(&p, GmgPcg::<f32>::with_config(cfg.clone())).unwrap();
                let out = opt.run(|_, _| {}).unwrap();
                (out, opt.backend().info().unwrap())
            });
            let its: Vec<usize> = out
                .history
                .iter()
                .flat_map(|r| r.pcg_iterations.clone())
                .collect();
            let upd: f64 = out.history.iter().map(|r| r.update_s).sum();
            let sol: f64 = out.history.iter().map(|r| r.solve_s).sum();
            eprintln!(
                "{name} {label}: {} TO iterations, wall {:.1}s, update {upd:.1}s, solve {sol:.1}s, \
                 pcg total {} mean {:.1} max {}, final pcg {:?}, recoveries {}, fallbacks {}, C {:?}",
                out.iterations,
                t.elapsed().as_secs_f64(),
                its.iter().sum::<usize>(),
                its.iter().sum::<usize>() as f64 / its.len() as f64,
                its.iter().max().unwrap(),
                out.final_eval
                    .stats
                    .iter()
                    .map(|s| s.iterations)
                    .collect::<Vec<_>>(),
                info.recoveries,
                info.jacobi_fallback_solves,
                out.final_eval.compliance_j
            );
        }
    }
}
