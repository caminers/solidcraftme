//! T6 `extract_watertight` and small end-to-end runs of the exact output stage.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use gendesign_analysis::geometry::inspect_3mf;
use gendesign_meshops::boolean::overlap_volume;
use gendesign_meshops::primitives::{box_mesh, cylinder, uv_sphere};
use gendesign_meshops::spatial::TriBvh;
use gendesign_meshops::{Boolmesh, MeshBoolean, TriMesh, check, stl};
use gendesign_topopt::exact_output::{self, ExactInput};
use gendesign_topopt::grid::CellClass;
use gendesign_topopt::problem::{self, Problem};
use gendesign_topopt::run;
use gendesign_topopt::spec::Spec;
use serde_json::{Value, json};
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

fn fixture_dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A sphere design space with a small pad buried in it, all solid or a given
/// radial field; no optimization.
fn sphere_problem(dir: &Path, r: f64) -> (Problem, Spec) {
    let c = [20.0, 20.0, 20.0];
    let sphere = uv_sphere(c, r, 128, 64).unwrap();
    let pad = box_mesh([18.0, 18.0, 18.0], [22.0, 22.0, 22.0]).unwrap();
    stl::write_binary_file(&sphere, "s", &dir.join("sphere.stl")).unwrap();
    stl::write_binary_file(&pad, "p", &dir.join("pad.stl")).unwrap();
    let spec = json!({
        "name": "sphere",
        "mesh_design_space": [{"name": "sphere", "file": "sphere.stl"}],
        "mesh_preserve": [{"name": "pad", "file": "pad.stl"}],
        "regions": {
            "up": {"plane": {"point": [0, 0, 22], "normal": [0, 0, 1]}},
            "down": {"plane": {"point": [0, 0, 18], "normal": [0, 0, -1]}},
        },
        "load_cases": [{"name": "c", "loads": [{"region": "up", "force_n": [0, 0, -1]}],
                        "supports": [{"region": "down", "dofs": "xyz"}]}],
        "voxel_mm": 1.0,
        "volume_fraction": 0.5,
    });
    let spec: Spec = serde_json::from_value(spec).unwrap();
    let (mut p, _) = problem::build_in(&spec, dir).unwrap();
    // The pad's faces are meant to be buried here.
    p.exact.as_mut().unwrap().interfaces.clear();
    (p, spec)
}

fn run_field(p: &Problem, spec: &Spec, rho: &[f64], out: &Path) -> exact_output::ExactOutcome {
    std::fs::create_dir_all(out).unwrap();
    exact_output::run(
        &ExactInput {
            name: "t6",
            grid: &p.grid,
            classes: &p.classes,
            field: rho,
            threshold: 0.5,
            geometry: p.exact.as_ref().unwrap(),
            printer: &spec.printer,
            usable_extent_mm: spec.printer.usable_extent_mm(),
        },
        out,
    )
    .unwrap()
}

/// Closed and manifold on both written files.
fn assert_closed_on_disk(out: &Path) -> (TriMesh, f64) {
    let mut back = stl::read_any_file(&out.join("part.stl")).unwrap();
    back.weld_exact();
    let c = check(&back);
    assert!(c.watertight, "{c:?}");
    let i = inspect_3mf(&std::fs::read(out.join("part.3mf")).unwrap(), 1, 1e-9).unwrap();
    assert_eq!(i.triangles.len(), c.triangles);
    let volume_3mf = i.signed_volume_m3 * 1e9;
    assert!((volume_3mf - c.volume).abs() < 1e-6 * c.volume);
    (back, c.volume)
}

#[test]
fn extract_watertight() {
    let dir = fixture_dir("t6");
    let r = 15.0;
    let exact = 4.0 / 3.0 * PI * r * r * r;
    let (p, spec) = sphere_problem(&dir, r);

    // The design space cuts the sphere: solid everywhere the classes allow.
    let solid: Vec<f64> = p
        .classes
        .iter()
        .map(|c| f64::from(u8::from(!c.is_void())))
        .collect();
    let o = run_field(&p, &spec, &solid, &dir.join("cut"));
    assert!(o.written, "{:?}", o.report.failures);
    let (_, v) = assert_closed_on_disk(&dir.join("cut"));
    println!(
        "design-cut sphere: {v:.1} mm3, analytic {exact:.1}, error {:.4}, {:?}",
        v / exact - 1.0,
        o.report.triangles
    );
    assert!((v / exact - 1.0).abs() < 0.02);

    // The isosurface itself is the sphere: smoothing and marching tetrahedra only.
    let inner = 11.0;
    let exact_inner = 4.0 / 3.0 * PI * inner * inner * inner;
    let g = &p.grid;
    let centre = [0, 1, 2].map(|a| g.origin_mm[a] + 0.5 * g.dims()[a] as f64 * g.h_mm);
    let rho: Vec<f64> = (0..g.cells())
        .map(|e| {
            let q = g.cell_center_mm(e);
            let d = [0, 1, 2].map(|a| q[a] - centre[a]);
            let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            ((inner - l) / g.h_mm + 0.5).clamp(0.0, 1.0)
        })
        .collect();
    // Field smoothing would pull the sphere in by about sigma^2 / R; this checks
    // the extraction alone.
    let mut p = p;
    p.exact.as_mut().unwrap().field_smooth_mm = 0.0;
    let o = run_field(&p, &spec, &rho, &dir.join("iso"));
    assert!(o.written, "{:?}", o.report.failures);
    let (_, v) = assert_closed_on_disk(&dir.join("iso"));
    println!(
        "isosurface sphere: {v:.1} mm3, analytic {exact_inner:.1}, error {:.4}",
        v / exact_inner - 1.0
    );
    assert!((v / exact_inner - 1.0).abs() < 0.02);
}

/// Nothing to write is a refusal with a reason, not a panic.
#[test]
fn empty_part_is_refused() {
    let dir = fixture_dir("t6-empty");
    let (mut p, spec) = sphere_problem(&dir, 15.0);
    p.exact.as_mut().unwrap().preserve.clear();
    let void = vec![0.0; p.grid.cells()];
    let out = dir.join("out");
    let o = run_field(&p, &spec, &void, &out);
    println!("{:?}", o.report.failures);
    assert!(!o.written);
    assert!(o.report.failures.iter().any(|f| f.contains("PART_EMPTY")));
    assert!(!out.join("part.stl").exists() && !out.join("part.candidate.stl").exists());
}

const HOLE: [f64; 2] = [5.0, 5.0];
const HOLE_R: f64 = 3.2;

/// A base plate with a bolt hole, a pad to load, and a bolt as obstacles.
fn bracket(dir: &Path, extra: Value) {
    let b = Boolmesh::default();
    let hole = cylinder(
        [HOLE[0], HOLE[1], -1.0],
        [HOLE[0], HOLE[1], 4.0],
        HOLE_R,
        0.005,
    )
    .unwrap();
    let base = box_mesh([0.0; 3], [24.0, 24.0, 3.0]).unwrap();
    let base = b.subtract(&base, &hole).unwrap();
    let files = [
        ("base.stl", base),
        (
            "pad.stl",
            box_mesh([12.0, 12.0, 13.0], [20.0, 20.0, 16.0]).unwrap(),
        ),
        (
            "shank.stl",
            cylinder([HOLE[0], HOLE[1], 0.0], [HOLE[0], HOLE[1], 3.0], 3.1, 0.005).unwrap(),
        ),
        (
            "head.stl",
            cylinder(
                [HOLE[0], HOLE[1], 3.0],
                [HOLE[0], HOLE[1], 16.0],
                4.5,
                0.005,
            )
            .unwrap(),
        ),
    ];
    for (f, m) in &files {
        stl::write_binary_file(m, f, &dir.join(f)).unwrap();
    }
    let mut spec = json!({
        "name": "bracket",
        "design_space": [{"name": "space", "min": [0, 0, 0], "max": [24, 24, 16]}],
        "mesh_preserve": [{"name": "base", "file": "base.stl"}, {"name": "pad", "file": "pad.stl"}],
        "mesh_obstacles": [{"name": "shank", "file": "shank.stl"}, {"name": "head", "file": "head.stl"}],
        "regions": {
            "seat": {"plane": {"point": [0, 0, 0], "normal": [0, 0, -1]}, "body": "base"},
            "load": {"plane": {"point": [0, 0, 16], "normal": [0, 0, 1]}, "body": "pad"},
            "bolt": {"cylinder": {"point": [HOLE[0], HOLE[1], 0], "axis": [0, 0, 1], "radius_mm": HOLE_R}},
            "base_top": {"plane": {"point": [0, 0, 3], "normal": [0, 0, 1]}, "body": "base"},
        },
        "interfaces": ["bolt"],
        "load_cases": [{"name": "c", "loads": [{"region": "load", "force_n": [10, 0, -20]}],
                        "supports": [{"region": "seat", "dofs": "xyz"}]}],
        "voxel_mm": 1.0,
        "obstacle_dilation_mm": 0.5,
        "volume_fraction": 0.3,
        "optimizer": {"max_iterations": 25, "checkpoint_every": 0},
    });
    for (k, v) in extra.as_object().unwrap() {
        spec[k] = v.clone();
    }
    std::fs::write(dir.join("spec.json"), spec.to_string()).unwrap();
}

#[test]
fn exact_run_keeps_interfaces_and_clears_obstacles() {
    let dir = fixture_dir("bracket");
    bracket(&dir, json!({}));
    let spec_path = dir.join("spec.json");
    let out = dir.join("out");
    let r = run::generate(&spec_path, &out, 2, false).unwrap();
    println!("{}", r.summary);
    let x = r.exact_output.as_ref().unwrap();
    println!("{:?}\n{:?}\n{:?}", x.triangles, x.interfaces, x.obstacles);
    assert!(r.part.written, "{:?}", x.failures);
    assert_eq!(
        r.stage,
        "Stage 3 M3 (mesh bodies, exact interfaces, strength check)"
    );
    assert!(x.checks.a_closed_manifold && x.checks.b_one_component);
    assert!(x.checks.c_interfaces && x.checks.d_obstacles && x.checks.e_build_volume);
    assert_eq!(x.keep_outs, 1);
    let (back, _) = assert_closed_on_disk(&out);
    assert_eq!(check(&back).components, 1 + x.enclosed_voids);

    // Hole deviation, measured from the file rather than taken from the report.
    let spec: Spec = serde_json::from_str(&std::fs::read_to_string(&spec_path).unwrap()).unwrap();
    let (p, setup) = problem::build_in(&spec, &dir).unwrap();
    let axis = setup.transform.point([HOLE[0], HOLE[1], 0.0]);
    let z0 = axis[2] + x.z_shift_mm;
    // The wall: triangles near the radius, inside the plate, facing the axis.
    // Flat faces around the hole also carry vertices a keep-out left in them.
    let mut on_wall = 0;
    let mut worst: f64 = 0.0;
    for t in &back.triangles {
        let [a, b, c] = t.map(|v| back.positions[v as usize]);
        let radius = |q: [f64; 3]| (q[0] - axis[0]).hypot(q[1] - axis[1]);
        let in_plate = |q: [f64; 3]| q[2] >= z0 - 1e-3 && q[2] <= z0 + 3.0 + 1e-3;
        if ![a, b, c]
            .iter()
            .all(|q| in_plate(*q) && (radius(*q) - HOLE_R).abs() < 0.05)
        {
            continue;
        }
        let (u, v) = (
            [0, 1, 2].map(|i| b[i] - a[i]),
            [0, 1, 2].map(|i| c[i] - a[i]),
        );
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        // Inward, so the normal's horizontal part points at the axis.
        let inward = n[0] * (axis[0] - a[0]) + n[1] * (axis[1] - a[1]);
        if inward > 0.0 && n[2].abs() < 0.1 * n[0].hypot(n[1]) {
            on_wall += 1;
            for q in [a, b, c] {
                worst = worst.max((radius(q) - HOLE_R).abs());
            }
        }
    }
    println!("{on_wall} hole wall triangles, worst |r - nominal| {worst:.2e} mm");
    assert!(on_wall >= 8);
    assert!(worst <= 0.005, "{worst}");

    // Interface areas, and no material in the bolt.
    let geometry = p.exact.as_ref().unwrap();
    assert_eq!(x.interfaces.len(), geometry.interfaces.len());
    for i in &x.interfaces {
        assert!(i.area_shortfall.abs() <= 1e-4, "{i:?}");
        assert!(i.max_deviation_mm.unwrap() <= 0.005, "{i:?}");
    }
    let b = Boolmesh::default();
    for o in &geometry.obstacles {
        let mut mesh = o.mesh.clone();
        mesh.translate([0.0, 0.0, x.z_shift_mm]);
        let v = overlap_volume(&b, &back, &mesh).unwrap();
        println!("{} overlap {v:.2e} mm3", o.name);
        assert!(v <= 1e-3, "{}: {v}", o.name);
    }
    // Same file bytes at another thread count.
    let other = dir.join("out3");
    let r3 = run::generate(&spec_path, &other, 3, false).unwrap();
    assert!(r3.part.written);
    for f in ["part.stl", "part.3mf", "density.vti"] {
        assert_eq!(
            std::fs::read(out.join(f)).unwrap(),
            std::fs::read(other.join(f)).unwrap(),
            "{f}"
        );
    }
    assert!(!out.join("part.candidate.stl").exists() && !out.join("part.candidate.3mf").exists());
}

/// Rotating the part must not change what the checks see.
#[test]
fn exact_run_in_another_orientation() {
    let dir = fixture_dir("bracket-up-y");
    bracket(
        &dir,
        json!({"orientation": {"up": "+Y", "rotate_z_deg": 90}}),
    );
    let r = run::generate(&dir.join("spec.json"), &dir.join("out"), 2, false).unwrap();
    let x = r.exact_output.as_ref().unwrap();
    println!("{}", r.summary);
    assert!(r.part.written, "{:?}", x.failures);
    assert_closed_on_disk(&dir.join("out"));
}

/// Material on an interface refuses the part: no files, the reason in
/// report.json, a non-zero exit through the CLI entry.
#[test]
fn covered_interface_refuses_to_write() {
    let dir = fixture_dir("bracket-covered");
    bracket(&dir, json!({"interfaces": ["bolt", "base_top"]}));
    let spec_path = dir.join("spec.json");
    let out = dir.join("out");
    // A stale part from an earlier run must not survive the refusal either.
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("part.stl"), b"stale").unwrap();
    std::fs::write(out.join("part.3mf"), b"stale").unwrap();
    let args: Vec<String> = [
        "--spec",
        spec_path.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
        "--threads",
        "2",
        "--quiet",
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    let e = run::cli(&args).unwrap_err();
    println!("{e}");
    assert!(e.starts_with("GENERATE_PART_CHECKS_FAILED"), "{e}");
    assert!(e.contains("INTERFACE_COVERED [base_top]"), "{e}");
    assert!(e.contains("obstacle envelope"), "{e}");
    for f in [
        "part.stl",
        "part.3mf",
        "part.candidate.stl",
        "part.candidate.3mf",
    ] {
        assert!(!out.join(f).exists(), "{f}");
    }
    let report: Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["part"]["written"], json!(false));
    let x = &report["exact_output"];
    assert_eq!(x["checks"]["c_interfaces"], json!(false));
    assert!(
        x["failures"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f.as_str().unwrap().contains("base_top"))
    );
    assert!(report["summary"].as_str().unwrap().contains("Refused"));
}

#[test]
fn hole_keep_out_is_only_for_hole_walls() {
    let dir = fixture_dir("keep-out");
    bracket(&dir, json!({}));
    let spec: Spec =
        serde_json::from_str(&std::fs::read_to_string(dir.join("spec.json")).unwrap()).unwrap();
    let (p, _) = problem::build_in(&spec, &dir).unwrap();
    let g = p.exact.as_ref().unwrap();
    let k = exact_output::hole_keep_outs(&g.interfaces, &g.preserve, g.chord_mm, g.hole_access_mm)
        .unwrap();
    assert_eq!(k.len(), 1);
    assert!(check(&k[0]).watertight);
    // A class sanity check on the classification that makes keep-outs necessary.
    assert!(p.classes.contains(&CellClass::Preserve));
    // A boss: the same cylinder on the outside of a body gets none.
    let mut boss = g.interfaces.clone();
    boss.retain(|i| i.patch.region == "bolt");
    boss[0].patch.mesh.flip();
    assert!(
        exact_output::hole_keep_outs(&boss, &g.preserve, g.chord_mm, g.hole_access_mm)
            .unwrap()
            .is_empty()
    );
}

/// A 30 x 30 x 4 plate with a through hole of r = 2.5 (64 sides, vertices on the
/// circle), and a top plate to load, with design space between and no access
/// obstacle. This is the fixture that capped its bore, and with max_triangles
/// 15000 the one whose flat triangles flipped for ever in float32_safe.
fn open_hole_fixture(name: &str, extra: Value) -> PathBuf {
    const N: usize = 64;
    let dir = fixture_dir(name);
    let mut plate = TriMesh::new();
    for z in [0.0, 4.0] {
        for ring in 0..2 {
            for i in 0..N {
                let (s, c) = (std::f64::consts::TAU * i as f64 / N as f64).sin_cos();
                let r = if ring == 0 {
                    2.5
                } else {
                    let x = if c.abs() > 1e-12 { 15.0 / c.abs() } else { 1e9 };
                    let y = if s.abs() > 1e-12 { 15.0 / s.abs() } else { 1e9 };
                    x.min(y)
                };
                plate.push_vertex([r * c, r * s, z]).unwrap();
            }
        }
    }
    let n = N as u32;
    let (ib, ob, it, ot) = (0, n, 2 * n, 3 * n);
    for i in 0..n {
        let j = (i + 1) % n;
        for t in [
            [ib + i, ob + j, ob + i],
            [ib + i, ib + j, ob + j],
            [it + i, ot + i, ot + j],
            [it + i, ot + j, it + j],
            [ob + i, ob + j, ot + j],
            [ob + i, ot + j, ot + i],
            [ib + i, it + j, ib + j],
            [ib + i, it + i, it + j],
        ] {
            plate.push_triangle(t, 0);
        }
    }
    stl::write_binary_file(&plate, "plate", &dir.join("plate.stl")).unwrap();
    let top = box_mesh([-15.0, -15.0, 16.0], [15.0, 15.0, 20.0]).unwrap();
    stl::write_binary_file(&top, "top", &dir.join("top.stl")).unwrap();
    let mut spec = json!({
        "name": "open-hole",
        "voxel_mm": 1.0, "volume_fraction": 0.3, "filter_radius_mm": 2.0, "output": "exact",
        "optimizer": {"max_iterations": 25, "checkpoint_every": 0},
        "design_space": [{"name": "env", "min": [-15, -15, 0], "max": [15, 15, 20]}],
        "mesh_preserve": [{"name": "plate", "file": "plate.stl"}, {"name": "top", "file": "top.stl"}],
        "regions": {
            "under": {"plane": {"point": [0, 0, 0], "normal": [0, 0, -1]}, "body": "plate"},
            "load": {"plane": {"point": [0, 0, 20], "normal": [0, 0, 1]}, "body": "top"},
            "hole": {"cylinder": {"point": [0, 0, 0], "axis": [0, 0, 1], "radius_mm": 2.5}, "body": "plate"}
        },
        "interfaces": ["hole"],
        "load_cases": [{"name": "c", "weight": 1.0,
            "loads": [{"region": "load", "force_n": [20, 0, -50]}],
            "supports": [{"region": "under", "dofs": "xyz"}]}]
    });
    for (k, v) in extra.as_object().unwrap() {
        spec[k] = v.clone();
    }
    std::fs::write(dir.join("spec.json"), spec.to_string()).unwrap();
    dir
}

fn report_of(out: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(out.join("report.json")).unwrap()).unwrap()
}

fn warned(report: &Value, prefix: &str) -> bool {
    report["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w.as_str().unwrap().starts_with(prefix))
}

/// Every check used to pass here with 40% of the bore capped just past its end.
#[test]
fn open_hole_stays_clear_past_its_end() {
    let dir = open_hole_fixture("open-hole", json!({}));
    let out = dir.join("out");
    run::generate(&dir.join("spec.json"), &out, 2, false).unwrap();
    let back = stl::read_any_file(&out.join("part.stl")).unwrap();
    let bvh = TriBvh::new(&back);
    let (lo, hi) = back.bbox().unwrap();
    let centre = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])];
    for k in 0..48 {
        let rho = 2.45 * (f64::from(k % 3) + 1.0) / 3.0;
        let (s, c) = (0.37 + f64::from(k)).sin_cos();
        let p = [centre[0] + rho * c, centre[1] + rho * s, 0.01];
        let hit = bvh.first_hit(p, [0.0, 0.0, 1.0], 100.0).map(|h| h.0 + 0.01);
        assert!(hit.is_none_or(|z| z > 14.0), "bore capped at z = {hit:?}");
    }
    let report = report_of(&out);
    let hole = &report["exact_output"]["interfaces"][0];
    assert_eq!(hole["region"], json!("hole"));
    assert!(hole["bore_ends"].as_array().unwrap().len() == 2);
}

/// The flip loop never settled on this fixture and budget, and lost the whole run.
#[test]
fn decimated_part_settles_as_float32() {
    let dir = open_hole_fixture("q15000", json!({"max_triangles": 15000}));
    let out = dir.join("out");
    let report = run::generate(&dir.join("spec.json"), &out, 2, false).unwrap();
    assert!(
        report.part.written,
        "{:?}",
        report.exact_output.as_ref().unwrap().failures
    );
}

/// A wall under material used to pass in silence if it was not listed.
#[test]
fn unlisted_hole_under_material_is_reported() {
    let dir = open_hole_fixture(
        "unlisted-hole",
        json!({"interfaces": [], "optimizer": {"max_iterations": 12, "checkpoint_every": 0}}),
    );
    let out = dir.join("out");
    run::generate(&dir.join("spec.json"), &out, 2, false).unwrap();
    let report = report_of(&out);
    assert!(warned(&report, "PRESERVE_WALL_COVERED [plate]"), "{report}");
}

/// An obstacle sealed inside the part cannot be filled: the failure says so, and
/// check (a) is not blamed for a closed mesh.
#[test]
fn sealed_obstacle_is_named() {
    let dir = open_hole_fixture(
        "sealed",
        json!({"volume_fraction": 0.95, "obstacle_dilation_mm": 0.0,
               "optimizer": {"max_iterations": 3, "checkpoint_every": 0},
               "mesh_obstacles": [{"name": "core", "file": "core.stl"}]}),
    );
    let core = box_mesh([6.0, 6.0, 8.0], [10.0, 10.0, 12.0]).unwrap();
    stl::write_binary_file(&core, "core", &dir.join("core.stl")).unwrap();
    let out = dir.join("out");
    let report = run::generate(&dir.join("spec.json"), &out, 2, false).unwrap();
    let x = report.exact_output.as_ref().unwrap();
    assert!(!report.part.written);
    assert!(
        x.failures
            .iter()
            .any(|f| f.starts_with("SEALED_CAVITY") && f.contains("obstacle core")),
        "{:?}",
        x.failures
    );
    assert!(x.checks.a_closed_manifold);
    assert!(!x.checks.b_one_component);
}

/// A spec that does not parse must not leave the last run's part beside its error.
#[test]
fn unparsable_spec_clears_old_outputs() {
    let dir = fixture_dir("bad-spec");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("part.stl"), b"stale").unwrap();
    std::fs::write(dir.join("spec.json"), "{nope").unwrap();
    assert!(run::generate(&dir.join("spec.json"), &out, 1, false).is_err());
    assert!(!out.join("part.stl").exists());
}

/// Exact-only fields on a voxel run are named, not silently dropped.
#[test]
fn voxel_output_names_ignored_fields() {
    let dir = fixture_dir("voxel-ignored");
    let spec = json!({
        "name": "t", "voxel_mm": 2.0, "volume_fraction": 0.4,
        "optimizer": {"max_iterations": 3, "checkpoint_every": 0},
        "design_space": [{"name": "d", "min": [0, 0, 0], "max": [24, 8, 8]}],
        "preserve": [{"name": "l", "min": [0, 0, 0], "max": [2, 8, 8]},
                     {"name": "r", "min": [22, 0, 0], "max": [24, 8, 8]}],
        "regions": {"fix": {"min": [0, 0, 0], "max": [0, 8, 8]},
                    "load": {"min": [24, 0, 0], "max": [24, 8, 8]}},
        "interfaces": ["nope"], "chord_mm": -5.0,
        "load_cases": [{"name": "c", "loads": [{"region": "load", "force_n": [0, 0, -5]}],
                        "supports": [{"region": "fix", "dofs": "xyz"}]}]
    });
    std::fs::write(dir.join("spec.json"), spec.to_string()).unwrap();
    let out = dir.join("out");
    run::generate(&dir.join("spec.json"), &out, 1, false).unwrap();
    let report = report_of(&out);
    let w = report["warnings"].to_string();
    assert!(
        w.contains("EXACT_FIELDS_IGNORED: interfaces, chord_mm"),
        "{w}"
    );
}

/// boolmesh assembles faces through a randomly seeded HashMap, so its raw
/// output varies from run to run. The exact stage must not: every triangle
/// count and the written files stay identical across runs on fresh threads
/// (each draws new hash seeds). A wavy field cuts the flat design walls in
/// many places, which is where crease vertices are left.
#[test]
fn exact_stage_is_identical_across_runs() {
    let dir = fixture_dir("exact-repeat");
    let space = box_mesh([0.0, 0.0, 0.0], [40.0, 30.0, 20.0]).unwrap();
    let top = box_mesh([16.0, 11.0, 16.0], [24.0, 19.0, 20.0]).unwrap();
    let foot = box_mesh([4.0, 4.0, 0.0], [12.0, 12.0, 4.0]).unwrap();
    stl::write_binary_file(&space, "s", &dir.join("space.stl")).unwrap();
    stl::write_binary_file(&top, "t", &dir.join("top.stl")).unwrap();
    stl::write_binary_file(&foot, "f", &dir.join("foot.stl")).unwrap();
    let spec = json!({
        "name": "repeat",
        "mesh_design_space": [{"name": "space", "file": "space.stl"}],
        "mesh_preserve": [{"name": "top", "file": "top.stl"}, {"name": "foot", "file": "foot.stl"}],
        "regions": {
            "up": {"plane": {"point": [0, 0, 20], "normal": [0, 0, 1]}},
            "down": {"plane": {"point": [0, 0, 0], "normal": [0, 0, -1]}},
        },
        "load_cases": [{"name": "c", "loads": [{"region": "up", "force_n": [0, 0, -1]}],
                        "supports": [{"region": "down", "dofs": "xyz"}]}],
        "voxel_mm": 1.0,
        "volume_fraction": 0.5,
    });
    let spec: Spec = serde_json::from_value(spec).unwrap();
    let (mut p, _) = problem::build_in(&spec, &dir).unwrap();
    p.exact.as_mut().unwrap().interfaces.clear();
    let g = p.grid.clone();
    let rho: Vec<f64> = (0..g.cells())
        .map(|e| {
            let q = g.cell_center_mm(e);
            let w = (q[0] / 3.1).sin() * (q[1] / 2.3).cos() + (q[2] / 2.7 + q[0] / 5.0).sin();
            (0.5 + 0.6 * (w + 0.7)).clamp(0.0, 1.0)
        })
        .collect();
    let (p, spec, rho) = (
        std::sync::Arc::new(p),
        std::sync::Arc::new(spec),
        std::sync::Arc::new(rho),
    );
    let mut seen: Option<(String, Vec<u8>, Vec<u8>)> = None;
    for k in 0..4 {
        let out = dir.join(format!("run{k}"));
        let (p, spec, rho, o) = (p.clone(), spec.clone(), rho.clone(), out.clone());
        let r = std::thread::spawn(move || run_field(&p, &spec, &rho, &o))
            .join()
            .unwrap();
        assert!(r.written, "{:?}", r.report.failures);
        let now = (
            format!("{:?}", r.report.triangles),
            std::fs::read(out.join("part.stl")).unwrap(),
            std::fs::read(out.join("part.3mf")).unwrap(),
        );
        match &seen {
            None => {
                println!("{}", now.0);
                seen = Some(now);
            }
            Some(first) => assert!(*first == now, "run {k}: {} vs {}", first.0, now.0),
        }
    }
}
