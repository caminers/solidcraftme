//! T8 and the strength-check pipeline (Stage 3 M3).
#![allow(clippy::unwrap_used, clippy::expect_used)]
use gendesign_meshops::primitives::box_mesh;
use gendesign_topopt::problem;
use gendesign_topopt::solver::SolverKind;
use gendesign_topopt::spec::Spec;
use gendesign_topopt::strength::{self, StrengthInput};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn fixture_dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A 10 x 10 x 60 mm bar along part Z, pulled by `force` N on its top face.
/// The bottom face is fixed along the bar only, the centre node of the bottom
/// face across it and one edge node about the axis, so the exact solution is
/// uniform uniaxial stress F/A (no end restraint).
fn bar_spec(up: &str, force: f64) -> Spec {
    let v = json!({
        "name": "bar",
        "design_space": [{"name": "bar", "min": [0, 0, 0], "max": [10, 10, 60]}],
        "preserve": [
            {"name": "foot", "min": [0, 0, 0], "max": [10, 10, 2]},
            {"name": "head", "min": [0, 0, 58], "max": [10, 10, 60]}
        ],
        "regions": {
            "bottom": {"min": [0, 0, 0], "max": [10, 10, 0]},
            "top": {"min": [0, 0, 60], "max": [10, 10, 60]},
            "pin_centre": {"min": [4.9, 4.9, -0.1], "max": [5.1, 5.1, 0.1], "tolerance_mm": 0.01},
            "pin_edge": {"min": [4.9, -0.1, -0.1], "max": [5.1, 0.1, 0.1], "tolerance_mm": 0.01}
        },
        "load_cases": [{
            "name": "pull",
            "loads": [{"region": "top", "force_n": [0, 0, force]}],
            "supports": [
                {"region": "bottom", "dofs": "z"},
                {"region": "pin_centre", "dofs": "xy"},
                {"region": "pin_edge", "dofs": "x"}
            ]
        }],
        "orientation": {"up": up},
        "voxel_mm": 1.0,
        "grid_multiple": 1,
        "volume_fraction": 0.5
    });
    serde_json::from_value(v).unwrap()
}

/// Stress along the bar (Pa) from the fields, in cells more than `margin`
/// mm from either end, and the reanalysis report.
fn bar_analysis(up: &str, force: f64) -> (strength::StrengthOutcome, Vec<f64>) {
    let spec = bar_spec(up, force);
    let (p, setup) = problem::build(&spec).unwrap();
    let b = setup.transform.aabb([0.0; 3], [10.0, 10.0, 60.0]);
    let mesh = box_mesh(b.min, b.max).unwrap();
    let out = strength::analyse(&StrengthInput {
        boundary: &p.boundary,
        base_grid: &p.grid,
        filter_radius_mm: p.filter_radius_mm,
        material: &setup.material,
        target_sf: 4.0,
        part: &mesh,
        solver: SolverKind::Auto,
        max_pcg_iterations: 20_000,
        optimizer_compliance_j: None,
        z_shift_mm: 0.0,
        refinement: None,
    })
    .unwrap();
    let f = &out.fields;
    let mut along = Vec::new();
    for e in 0..f.grid.cells() {
        if f.solid[e] == 0 {
            continue;
        }
        let c = setup.transform.point_to_part(f.grid.cell_center_mm(e));
        if c[2] > 10.0 && c[2] < 50.0 {
            along.push(match up {
                // Interlayer index = sigma_zz / S_z for pure Z tension.
                "+Z" => f.interlayer_index[e] * setup.material.s_z_pa,
                _ => f.max_principal_pa[e],
            });
        }
    }
    (out, along)
}

/// T8 `strength_bar`: sigma = F/A within 2% away from the ends; the Z bar is
/// governed by S_z (interlayer), the X bar by S_xy (in-plane), and SF matches
/// the hand calculation S / (F/A).
#[test]
fn strength_bar() {
    let force = 1000.0;
    let sigma = force / 1e-4; // 10 MPa on 10 x 10 mm
    for (up, mode, hand_sf) in [
        ("+Z", "interlayer", 20e6 / sigma),
        ("+X", "in_plane", 40e6 / sigma),
    ] {
        let (out, along) = bar_analysis(up, force);
        let r = &out.report;
        println!(
            "{up}: grid {:?} (refinement {}), {} solid cells, SF {:.5} ({:?}), {:.2} s",
            r.analysis_grid.grid.dims(),
            r.analysis_grid.refinement,
            r.analysis_grid.solid_cells,
            r.sf_achieved,
            r.governing.as_ref().map(|g| g.mode),
            r.timing.total_s
        );
        assert!(!along.is_empty());
        let worst = along
            .iter()
            .map(|s| (s / sigma - 1.0).abs())
            .fold(0.0, f64::max);
        println!("  stress along the bar away from the ends: worst |s/(F/A) - 1| = {worst:.2e}");
        assert!(worst < 0.02, "{up}: {worst}");
        let g = r.governing.as_ref().unwrap();
        assert!(g.mode.starts_with(mode), "{up}: {}", g.mode);
        assert!(
            (r.sf_achieved / hand_sf - 1.0).abs() < 0.02,
            "{up}: SF {} vs hand {hand_sf}",
            r.sf_achieved
        );
        assert_eq!(r.passes, r.sf_achieved >= 4.0);
        let res = &r.results[0];
        // The other criterion: Z bar in-plane SF = S_xy / sigma; X bar has no
        // interlayer stress.
        if up == "+Z" {
            assert!((res.sf_in_plane / (40e6 / sigma) - 1.0).abs() < 0.02);
        } else {
            assert!(res.sf_interlayer > 1e3);
        }
        // Equilibrium of the reanalysis.
        let rr = &r.reactions[0];
        assert!(rr.relative_force_imbalance < 1e-6, "{rr:?}");
        // Elongation F L / (E A), the bar fixed at one end: max |u| at the top.
        let e = if up == "+Z" { 0.85 * 2.3e9 } else { 2.3e9 };
        let du = force * 0.06 / (e * 1e-4) * 1e3;
        assert!(
            res.max_displacement_mm > 0.98 * du && res.max_displacement_mm < 1.05 * du,
            "{} vs {du}",
            res.max_displacement_mm
        );
    }
}

/// A short in-plane cantilever with exact output: root pad bonded, tip pad
/// pushed sideways by `force` N.
fn cantilever(force: f64, extra: Value) -> Value {
    let mut v = json!({
        "name": "cant", "output": "exact",
        "design_space": [{"name": "space", "min": [0, 0, 0], "max": [30, 12, 8]}],
        "preserve": [{"name": "root", "min": [0, 0, 0], "max": [3, 12, 8]},
                     {"name": "tip", "min": [27, 0, 0], "max": [30, 12, 8]}],
        "regions": {"root_face": {"min": [0, 0, 0], "max": [0, 12, 8]},
                    "tip_face": {"min": [30, 0, 0], "max": [30, 12, 8]}},
        "load_cases": [{"name": "side", "loads": [{"region": "tip_face", "force_n": [0, -force, 0]}],
                        "supports": [{"region": "root_face"}]}],
        "voxel_mm": 1.0, "volume_fraction": 0.25, "filter_radius_mm": 2.0, "field_smooth_mm": 0,
        "optimizer": {"max_iterations": 100, "beta_interval": 20, "checkpoint_every": 0}
    });
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn run_spec(
    dir: &Path,
    spec: &Value,
    out: &str,
    threads: usize,
) -> gendesign_topopt::report::Report {
    std::fs::write(dir.join("spec.json"), spec.to_string()).unwrap();
    gendesign_topopt::run::generate(&dir.join("spec.json"), &dir.join(out), threads, false).unwrap()
}

/// Fails the check at vf 0.25, passes after one auto-strengthen attempt, and
/// the result does not depend on the thread count.
#[test]
fn auto_strengthen_passes_after_one_attempt() {
    let dir = fixture_dir("strength-pass");
    let spec = cantilever(24.0, json!({}));
    let mut files = Vec::new();
    for threads in [4, 1] {
        let out = format!("out{threads}");
        let r = run_spec(&dir, &spec, &out, threads);
        println!("{}", r.summary);
        let s = r.strength.as_ref().unwrap();
        for a in &s.attempts {
            println!(
                "  attempt {}: vf {:.4}, SF {:?}, {:.1} s",
                a.attempt, a.volume_fraction_target, a.sf_achieved, a.seconds
            );
        }
        assert_eq!(s.verdict, "pass", "{}", s.message);
        assert!(s.gating && s.auto_strengthen);
        assert_eq!(s.attempts.len(), 2);
        assert!(s.attempts[0].sf_achieved.unwrap() < 4.0);
        assert!(s.attempts[1].sf_achieved.unwrap() >= 4.0);
        let want = strength::bumped_volume_fraction(0.25, 4.0, s.attempts[0].sf_achieved.unwrap());
        assert!((s.attempts[1].volume_fraction_target - want).abs() < 1e-12);
        assert!(r.part.written);
        let d = dir.join(&out);
        assert!(!d.join("part.candidate.stl").exists());
        files.push(
            [
                "part.stl",
                "part.3mf",
                "density.vti",
                "stress.vti",
                "spec.resolved.json",
            ]
            .map(|f| std::fs::read(d.join(f)).ok()),
        );
    }
    assert!(files[0].iter().all(Option::is_some));
    assert_eq!(files[0], files[1]);
}

/// A load no volume fraction can carry: three attempts, then FAIL with the
/// governing location and a hint, and no part files.
#[test]
fn auto_strengthen_fails_without_writing() {
    let dir = fixture_dir("strength-fail");
    let spec = cantilever(2000.0, json!({}));
    let r = run_spec(&dir, &spec, "out", 4);
    println!("{}", r.summary);
    let s = r.strength.as_ref().unwrap();
    for a in &s.attempts {
        println!(
            "  attempt {}: vf {:.4}, SF {:?}",
            a.attempt, a.volume_fraction_target, a.sf_achieved
        );
    }
    assert_eq!(s.verdict, "fail");
    assert_eq!(s.attempts.len(), 4);
    assert!(s.hint.is_some());
    assert!(s.message.starts_with("STRENGTH_FAILED"), "{}", s.message);
    let g = s.analysis.as_ref().unwrap().governing.as_ref().unwrap();
    assert!(g.location.is_some() && g.sf < 4.0);
    assert!(!r.part.written);
    for f in [
        "part.stl",
        "part.3mf",
        "part.candidate.stl",
        "part.candidate.3mf",
    ] {
        assert!(!dir.join("out").join(f).exists(), "{f}");
    }
    // The report and the stress field say where.
    assert!(dir.join("out/report.json").exists() && dir.join("out/stress.vti").exists());
    // The CLI exits non-zero (no reruns here, to keep it quick).
    let quick = cantilever(2000.0, json!({"strength": {"max_attempts": 0}}));
    std::fs::write(dir.join("spec.json"), quick.to_string()).unwrap();
    let args: Vec<String> = [
        "--spec",
        dir.join("spec.json").to_str().unwrap(),
        "--out",
        dir.join("out-cli").to_str().unwrap(),
        "--threads",
        "4",
        "--quiet",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let e = gendesign_topopt::run::cli(&args).unwrap_err();
    assert!(e.starts_with("GENERATE_STRENGTH_FAILED"), "{e}");
}

/// A square cantilever of side `b` mm along part X (40 mm), root face fixed,
/// `force` N along -Y at the tip, analysed on the part made of `boxes`
/// (part frame; the whole bar when empty).
fn cantilever_analysis(
    b: f64,
    force: f64,
    boxes: &[([f64; 3], [f64; 3])],
) -> strength::StrengthOutcome {
    let v = json!({
        "name": "beam",
        "design_space": [{"name": "space", "min": [0, 0, 0], "max": [40, b, b]}],
        "preserve": [{"name": "root", "min": [0, 0, 0], "max": [1, b, b]},
                     {"name": "tip", "min": [39, 0, 0], "max": [40, b, b]}],
        "regions": {
            "root_face": {"min": [0, 0, 0], "max": [0, b, b]},
            "tip_face": {"min": [40, 0, 0], "max": [40, b, b]}
        },
        "load_cases": [{
            "name": "tip",
            "loads": [{"region": "tip_face", "force_n": [0, -force, 0]}],
            "supports": [{"region": "root_face"}]
        }],
        "voxel_mm": 1.0,
        "grid_multiple": 1,
        "filter_radius_mm": 2.5,
        "volume_fraction": 0.5
    });
    let spec: Spec = serde_json::from_value(v).unwrap();
    let (p, setup) = problem::build(&spec).unwrap();
    let whole = [([0.0; 3], [40.0, b, b])];
    let mut mesh = gendesign_meshops::TriMesh::default();
    for (lo, hi) in if boxes.is_empty() { &whole[..] } else { boxes } {
        let bb = setup.transform.aabb(*lo, *hi);
        mesh.append(&box_mesh(bb.min, bb.max).unwrap()).unwrap();
    }
    strength::analyse(&StrengthInput {
        boundary: &p.boundary,
        base_grid: &p.grid,
        filter_radius_mm: p.filter_radius_mm,
        material: &setup.material,
        target_sf: 4.0,
        part: &mesh,
        solver: SolverKind::Auto,
        max_pcg_iterations: 20_000,
        optimizer_compliance_j: None,
        z_shift_mm: 0.0,
        refinement: None,
    })
    .unwrap()
}

/// T8 bending (review fix): a thin (4 mm) and a thick (12 mm) cantilever at
/// the same nominal root stress 6 F L / b^3 = 30 MPa. The governing stress
/// sits at the first cells outside the 2 mm contact zone and must be close to
/// beam theory there, on the thin one too (the old 2.5 mm averaging sphere
/// read 12.8 MPa against 27.9, and the Emin skin carried 35% of the load).
#[test]
fn strength_bending_thin_and_thick() {
    for (b, force) in [(4.0, 8.0), (12.0, 216.0)] {
        let out = cantilever_analysis(b, force, &[]);
        let r = &out.report;
        let res = &r.results[0];
        let x = 2.25; // first analysis cell centre outside the contact zone
        let theory = 6.0 * force * (40.0 - x) * 1e-3 / (b * 1e-3).powi(3);
        let ratio = res.max_principal_pa / theory;
        let i = b * b * b * b / 12.0;
        let tip = force * 40f64.powi(3) / (3.0 * 2.3e3 * i);
        println!(
            "b {b} mm: max principal {:.2} MPa vs beam {:.2} MPa (ratio {ratio:.3}), SF {:.3} \
             ({}), tip {:.3} mm vs {tip:.3} mm, void share {:.1e}, levels {:?}",
            res.max_principal_pa / 1e6,
            theory / 1e6,
            r.sf_achieved,
            res.mode,
            res.max_displacement_mm,
            r.reactions[0].inactive_share,
            r.analysis_grid
                .averaging_levels
                .iter()
                .filter(|l| l.cells > 0)
                .map(|l| (l.radius_mm, l.cells))
                .collect::<Vec<_>>()
        );
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        assert!(r.reactions[0].inactive_share < 1e-4);
        assert!((0.8..1.25).contains(&ratio), "b {b}: ratio {ratio}");
        assert!(
            r.sf_achieved < 40e6 / (0.8 * theory),
            "b {b}: SF {}",
            r.sf_achieved
        );
        assert!(!r.passes);
        // Bending deflection, plus some shear on the stubby one.
        let d = res.max_displacement_mm / tip;
        assert!((0.9..1.15).contains(&d), "b {b}: tip ratio {d}");
    }
}

/// Review blocker: a loaded piece that does not touch the supports must not
/// pass, whatever SF its void-held stresses give.
#[test]
fn strength_disconnected_piece_fails() {
    let boxes = [
        ([0.0; 3], [18.0, 4.0, 4.0]),
        ([22.0, 0.0, 0.0], [40.0, 4.0, 4.0]),
    ];
    let out = cantilever_analysis(4.0, 0.5, &boxes);
    let r = &out.report;
    println!(
        "SF {:.2}, blocked {:?}, pieces {}",
        r.sf_achieved, r.blocked, r.analysis_grid.pieces
    );
    assert_eq!(r.analysis_grid.pieces, 2);
    assert!(!r.passes);
    assert_eq!(r.blocked_verdict, Some("fail"));
    assert!(r.blocked[0].starts_with("STRENGTH_PART_DISCONNECTED"));
}
