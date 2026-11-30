//! `check-part` (Stage 3 M3): the same part given in the part frame and in the
//! printer frame gives the same verdict, and a part below the target fails
//! with a non-zero CLI result and a check.json.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use gendesign_meshops::primitives::box_mesh;
use gendesign_topopt::check::{self, CheckOptions, Frame};
use gendesign_topopt::problem;
use gendesign_topopt::spec::Spec;
use serde_json::json;
use std::path::{Path, PathBuf};

fn fixture_dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The T8 bar, printed lying along X, pulled by `force` N.
fn bar_spec(force: f64) -> serde_json::Value {
    json!({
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
        "orientation": {"up": "+X"},
        "voxel_mm": 1.0,
        "grid_multiple": 1,
        "volume_fraction": 0.5
    })
}

fn opts(dir: &Path, spec: &str, part: &str, frame: Frame, z: Option<f64>) -> CheckOptions {
    CheckOptions {
        spec: dir.join(spec),
        part: dir.join(part),
        out: dir.join(format!("out-{spec}-{part}")),
        frame,
        z_shift_mm: z,
        threads: 2,
        solver: None,
        progress: false,
    }
}

#[test]
fn check_part_frames_and_failure() {
    let dir = fixture_dir("check_part");
    for (name, force) in [("pass.json", 950.0), ("fail.json", 4000.0)] {
        std::fs::write(dir.join(name), bar_spec(force).to_string()).unwrap();
    }
    // Part frame file.
    let part = box_mesh([0.0; 3], [10.0, 10.0, 60.0]).unwrap();
    gendesign_meshops::stl::write_binary_file(&part, "bar", &dir.join("part.stl")).unwrap();
    // The same part as generate would write it: printer frame, on the bed,
    // here lifted by 0.25 mm and told so with --z-shift.
    let spec: Spec = serde_json::from_value(bar_spec(950.0)).unwrap();
    let (_, setup) = problem::build(&spec).unwrap();
    let mut printer = part.clone();
    for p in &mut printer.positions {
        *p = setup.transform.point(*p);
        p[2] += 0.25;
    }
    gendesign_meshops::stl::write_binary_file(&printer, "bar", &dir.join("printer.stl")).unwrap();

    let a = check::check_part(&opts(&dir, "pass.json", "part.stl", Frame::Part, None)).unwrap();
    let b = check::check_part(&opts(
        &dir,
        "pass.json",
        "printer.stl",
        Frame::Printer,
        Some(0.25),
    ))
    .unwrap();
    println!("{}", a.summary);
    assert_eq!(a.strength.verdict, "pass");
    // The bar along X is governed by S_xy: SF = 40 MPa / 9.5 MPa (a margin
    // over the target 4, so the verdict does not hang on round-off).
    let sf = a.strength.sf_achieved.unwrap();
    assert!((sf / (40.0 / 9.5) - 1.0).abs() < 0.005, "{sf}");
    assert_eq!(b.strength.sf_achieved, a.strength.sf_achieved);
    assert!((a.printability.bed_contact_mm2 - 600.0).abs() < 1e-6);
    assert_eq!(a.printability.overhangs.area_mm2, 0.0);
    assert_eq!(a.printability.thin_walls.as_ref().unwrap().thin_cells, 0);
    assert!((a.printability.mass_g - 6.0 * 1.24).abs() < 1e-9);
    assert!(a.summary.contains("solid print assumed"));
    // The wrong frame lands off the grid and says so.
    let e = check::check_part(&opts(&dir, "pass.json", "printer.stl", Frame::Part, None))
        .expect_err("wrong frame accepted");
    assert!(e.starts_with("CHECK_PART_OFF_GRID"), "{e}");
    // About 4x the load: SF 1, below the target 4; the CLI fails, check.json says why.
    let o = opts(&dir, "fail.json", "part.stl", Frame::Part, None);
    let args: Vec<String> = [
        "--spec",
        o.spec.to_str().unwrap(),
        "--part",
        o.part.to_str().unwrap(),
        "--out",
        o.out.to_str().unwrap(),
        "--threads",
        "2",
        "--quiet",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let e = check::cli(&args).unwrap_err();
    assert!(e.starts_with("CHECK_PART_STRENGTH_FAILED"), "{e}");
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(o.out.join("check.json")).unwrap()).unwrap();
    assert_eq!(v["strength"]["verdict"], "fail");
    assert!(o.out.join("stress.vti").exists());
}
