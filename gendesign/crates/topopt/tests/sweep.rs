//! M5 orientation sweep and variants gallery on a small bracket.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use gendesign_meshops::primitives::{box_mesh, cylinder};
use gendesign_meshops::{Boolmesh, MeshBoolean, stl};
use gendesign_topopt::run::RunOptions;
use gendesign_topopt::sweep::{self, OrientOptions, Overhang, VariantOptions};
use serde_json::json;
use std::path::{Path, PathBuf};

fn fixture_dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A base plate with a bolt hole, a pad on a post to load, and the bolt as
/// obstacles (as in tests/exact_output.rs), with a short optimizer run.
fn bracket(dir: &Path) {
    let b = Boolmesh::default();
    let hole = cylinder([5.0, 5.0, -1.0], [5.0, 5.0, 4.0], 3.2, 0.005).unwrap();
    let base = b
        .subtract(&box_mesh([0.0; 3], [24.0, 24.0, 3.0]).unwrap(), &hole)
        .unwrap();
    let files = [
        ("base.stl", base),
        (
            "pad.stl",
            box_mesh([12.0, 12.0, 13.0], [20.0, 20.0, 16.0]).unwrap(),
        ),
        (
            "shank.stl",
            cylinder([5.0, 5.0, 0.0], [5.0, 5.0, 3.0], 3.1, 0.005).unwrap(),
        ),
        (
            "head.stl",
            cylinder([5.0, 5.0, 3.0], [5.0, 5.0, 16.0], 4.5, 0.005).unwrap(),
        ),
    ];
    for (f, m) in &files {
        stl::write_binary_file(m, f, &dir.join(f)).unwrap();
    }
    let spec = json!({
        "name": "bracket",
        "design_space": [{"name": "space", "min": [0, 0, 0], "max": [24, 24, 16]}],
        "mesh_preserve": [{"name": "base", "file": "base.stl"}, {"name": "pad", "file": "pad.stl"}],
        "mesh_obstacles": [{"name": "shank", "file": "shank.stl"}, {"name": "head", "file": "head.stl"}],
        "regions": {
            "seat": {"plane": {"point": [0, 0, 0], "normal": [0, 0, -1]}, "body": "base"},
            "load": {"plane": {"point": [0, 0, 16], "normal": [0, 0, 1]}, "body": "pad"},
            "bolt": {"cylinder": {"point": [5, 5, 0], "axis": [0, 0, 1], "radius_mm": 3.2}},
        },
        "interfaces": ["bolt"],
        "load_cases": [{"name": "c", "loads": [{"region": "load", "force_n": [10, 0, -20]}],
                        "supports": [{"region": "seat", "dofs": "xyz"}]}],
        "voxel_mm": 1.0,
        "obstacle_dilation_mm": 0.5,
        "volume_fraction": 0.3,
        "optimizer": {"max_iterations": 25, "checkpoint_every": 0},
    });
    std::fs::write(dir.join("spec.json"), spec.to_string()).unwrap();
}

fn run_opts(threads: usize) -> RunOptions {
    RunOptions {
        threads,
        progress: false,
        solver: None,
        keep_rejected: true,
    }
}

#[test]
fn orient_sweep_ranks_and_respects_bed_face() {
    let dir = fixture_dir("orient-sweep");
    bracket(&dir);
    let opts = OrientOptions {
        candidates: vec![
            ("+Z".into(), None),
            ("-Z".into(), None),
            ("+X".into(), None),
        ],
        bed_face: None,
        screen_voxel_mm: Some(1.5),
        screen_iterations: 12,
        overhang: Overhang::Spec,
        run_top: 2,
        run: run_opts(2),
        quiet: true,
    };
    let out = dir.join("all");
    let s = sweep::orient_sweep(&dir.join("spec.json"), &out, &opts).unwrap();
    println!(
        "{}",
        std::fs::read_to_string(out.join("orient-sweep.md")).unwrap()
    );
    assert_eq!(s.candidates.len(), 3);
    assert_eq!(s.ranking.len(), 3, "{:?}", s.candidates);
    for c in &s.candidates {
        let m = c.metrics.as_ref().unwrap();
        assert!(m.sf_achieved.is_some() && m.overhang_mm2.is_some() && m.print_time_h > 0.0);
        assert_eq!(c.renders.len(), 2);
        for r in &c.renders {
            assert!(out.join(r).exists());
        }
        let screen: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(out.join(&c.dir).join("spec.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(screen["voxel_mm"], json!(1.5));
        assert_eq!(screen["strength"]["auto_strengthen"], json!(false));
    }
    // Ranks follow the score.
    let scores: Vec<f64> = s
        .ranking
        .iter()
        .map(|l| {
            let c = s.candidates.iter().find(|c| &c.label == l).unwrap();
            c.score.as_ref().unwrap().total
        })
        .collect();
    assert!(scores.windows(2).all(|w| w[0] <= w[1]), "{scores:?}");
    // The top two get full runs; the recommendation is the better full score.
    assert_eq!(s.full_runs.len(), 2);
    assert_eq!(s.full_runs[0].label, s.ranking[0]);
    let best = s
        .full_runs
        .iter()
        .min_by(|a, b| {
            let f = |r: &sweep::FullRun| r.score.as_ref().unwrap().total;
            f(a).total_cmp(&f(b))
        })
        .unwrap();
    let other = s.full_runs.iter().find(|f| f.label != best.label).unwrap();
    let gap = other.score.as_ref().unwrap().total - best.score.as_ref().unwrap().total;
    if gap < sweep::TIE_POINTS {
        assert_eq!(s.recommended, None);
        assert_eq!(
            s.no_clear_winner,
            vec![best.label.clone(), other.label.clone()]
        );
        assert!(s.notes.iter().any(|n| n.starts_with("No clear winner")));
    } else {
        assert_eq!(s.recommended.as_deref(), Some(best.label.as_str()));
    }
    // Upside down, the seat faces up: only +Z keeps it on the bed.
    // With the overhang filter forced on, so the full run must carry it too.
    let only = OrientOptions {
        bed_face: Some("seat".into()),
        overhang: Overhang::On(45.0),
        ..opts
    };
    let out = dir.join("seat");
    let s = sweep::orient_sweep(&dir.join("spec.json"), &out, &only).unwrap();
    assert_eq!(s.ranking, vec!["+Z@0".to_string()]);
    let bad: Vec<_> = s
        .candidates
        .iter()
        .filter(|c| c.status == "infeasible")
        .collect();
    assert_eq!(bad.len(), 2);
    assert!(
        bad.iter()
            .all(|c| c.reason.as_deref().unwrap().contains("bed face"))
    );
    // Only one candidate is feasible, so only one full run.
    assert_eq!(s.full_runs.len(), 1);
    let w = &s.full_runs[0];
    assert_eq!(s.recommended.as_deref(), Some("+Z@0"));
    let m = w.metrics.as_ref().unwrap();
    // The full run is an ordinary generate at the spec's resolution.
    let full: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join(&w.dir).join("spec.json")).unwrap())
            .unwrap();
    assert_eq!(full["voxel_mm"], json!(1.0));
    assert_eq!(
        full["optimizer"]["overhang_filter"],
        json!({"enabled": true, "angle_deg": 45.0})
    );
    assert!(m.part_file.is_some(), "{m:?}");
}

#[test]
fn variants_gallery_is_thread_independent() {
    let dir = fixture_dir("variants");
    bracket(&dir);
    let mk = |threads| VariantOptions {
        volume_fractions: vec![0.2, 0.35],
        overhang: vec![Overhang::Off, Overhang::On(45.0)],
        strengthen: false,
        run: run_opts(threads),
        quiet: true,
    };
    let a = sweep::variants(&dir.join("spec.json"), &dir.join("t1"), &mk(1)).unwrap();
    let b = sweep::variants(&dir.join("spec.json"), &dir.join("t3"), &mk(3)).unwrap();
    assert_eq!(a.variants.len(), 4);
    for v in &a.variants {
        let m = v.metrics.as_ref().unwrap();
        assert!(m.part_file.is_some(), "{}: {m:?}", v.label);
        assert_eq!(v.renders.len(), 3);
        assert_eq!(v.overhang_filter_on, v.label.contains("oh45"));
    }
    let mass = |g: &sweep::Gallery, l: &str| {
        g.variants
            .iter()
            .find(|v| v.label == l)
            .and_then(|v| v.metrics.as_ref())
            .unwrap()
            .mass_g
    };
    assert!(mass(&a, "vf0.20-nooh") < mass(&a, "vf0.35-nooh"));
    for f in ["index.html", "index.md", "variants.json"] {
        assert!(dir.join("t1").join(f).exists());
    }
    // Parts and renders are bit-identical for 1 and 3 threads.
    for v in &a.variants {
        let m = v.metrics.as_ref().unwrap();
        let file = m.part_file.as_ref().unwrap();
        let read =
            |root: &str, f: &str| std::fs::read(dir.join(root).join(&v.dir).join(f)).unwrap();
        assert_eq!(read("t1", file), read("t3", file), "{}", v.label);
        for r in &v.renders {
            let r = r.strip_prefix(&format!("{}/", v.dir)).unwrap();
            assert_eq!(read("t1", r), read("t3", r), "{} {r}", v.label);
        }
    }
    assert_eq!(a.lightest_passing, b.lightest_passing);
    let md = std::fs::read_to_string(dir.join("t1/index.md")).unwrap();
    println!("{md}");
}
