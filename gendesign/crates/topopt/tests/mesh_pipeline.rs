//! T6 and the mesh-pipeline boundary conditions (Stage 3 M2).
#![allow(clippy::unwrap_used, clippy::expect_used)]
use gendesign_meshops::primitives::{box_mesh, circle_segments, cylinder, uv_sphere};
use gendesign_meshops::{Boolmesh, MeshBoolean, TriMesh, stl, threemf};
use gendesign_topopt::classify_mesh::{self, Lattice, MeshDomain, inside_mask};
use gendesign_topopt::exact::InterfacePatch;
use gendesign_topopt::grid::{CellClass, StructuredGrid};
use gendesign_topopt::problem::{self, Problem, Setup, Transform};
use gendesign_topopt::spec::Spec;
use serde_json::{Value, json};
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

fn fixture_dir(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write_stl(dir: &Path, file: &str, m: &TriMesh) {
    stl::write_binary_file(m, "fixture", &dir.join(file)).unwrap();
}

fn grid(n: [usize; 3], h: f64, origin: [f64; 3]) -> StructuredGrid {
    StructuredGrid {
        nx: n[0],
        ny: n[1],
        nz: n[2],
        h_mm: h,
        origin_mm: origin,
    }
}

/// Is the vertex in a Preserve cell (any cell whose closed box holds it)?
fn vertex_in_preserve(g: &StructuredGrid, classes: &[CellClass], p: [f64; 3]) -> bool {
    let tol = 1e-6 * g.h_mm;
    let dims = g.dims();
    let range = |a: usize| {
        let lo = ((p[a] - tol - g.origin_mm[a]) / g.h_mm).floor().max(0.0) as usize;
        let hi =
            (((p[a] + tol - g.origin_mm[a]) / g.h_mm).floor().max(0.0) as usize).min(dims[a] - 1);
        lo..=hi
    };
    range(2).any(|k| {
        range(1).any(|j| range(0).any(|i| classes[g.cell(i, j, k)] == CellClass::Preserve))
    })
}

fn count(classes: &[CellClass], c: CellClass) -> usize {
    classes.iter().filter(|k| **k == c).count()
}

fn classify_one(g: &StructuredGrid, role: &str, m: &TriMesh) -> Vec<CellClass> {
    let bodies = [m];
    let none: [&TriMesh; 0] = [];
    let d = if role == "design" {
        MeshDomain {
            design: &bodies,
            preserve: &none,
            obstacles: &none,
            dilation_mm: 0.0,
        }
    } else {
        MeshDomain {
            design: &none,
            preserve: &bodies,
            obstacles: &none,
            dilation_mm: 0.0,
        }
    };
    classify_mesh::classify(g, &d).unwrap().classes
}

#[test]
fn classify_sphere() {
    let g = grid([40, 40, 40], 1.0, [0.13, -0.21, 0.37]);
    let (r, c) = (15.0, [20.0, 20.0, 20.0]);
    let s = uv_sphere(c, r, 128, 64).unwrap();
    let exact = 4.0 / 3.0 * PI * r * r * r;

    let design = classify_one(&g, "design", &s);
    let v = count(&design, CellClass::Design) as f64;
    println!(
        "sphere design {v} mm3, analytic {exact:.1}, error {:.4}",
        v / exact - 1.0
    );
    assert!((v / exact - 1.0).abs() < 0.01);

    let preserve = classify_one(&g, "preserve", &s);
    let vp = count(&preserve, CellClass::Preserve) as f64;
    let area = 4.0 * PI * r * r;
    println!(
        "sphere preserve {vp} mm3, shell excess {:.2} x area*h",
        (vp - exact) / area
    );
    assert!(vp > exact && vp < exact + area);
    for p in &s.positions {
        assert!(vertex_in_preserve(&g, &preserve, *p), "{p:?}");
    }
    // Any corner strictly inside means Preserve, without testing corners. The
    // lattice sits about 1e-3 h off the node, so a node nearer the surface than
    // that can read inside although the corner itself is outside.
    let nodes = inside_mask(&g, &s, Lattice::Nodes).unwrap();
    let bvh = gendesign_meshops::spatial::TriBvh::new(&s);
    let (mut checked, mut grazing) = (0, 0);
    for (e, class) in preserve.iter().enumerate() {
        for n in g.cell_nodes(e) {
            if nodes[n] {
                if bvh.closest_within(g.node_mm(n), 2e-3).is_some() {
                    grazing += 1;
                    continue;
                }
                checked += 1;
                assert_eq!(*class, CellClass::Preserve, "cell {e}");
            }
        }
    }
    println!("corner check: {checked} corners, {grazing} within 2e-3 h of the surface");
    assert!(checked > 10_000);
}

#[test]
fn classify_cube_with_hole() {
    // Faces exactly on grid planes, the graze case the ray offset exists for.
    let g = grid([30, 30, 30], 1.0, [0.0; 3]);
    let block = box_mesh([0.0; 3], [30.0; 3]).unwrap();
    let hole = cylinder([15.0, 15.0, -1.0], [15.0, 15.0, 31.0], 6.2, 0.005).unwrap();
    let m = Boolmesh::default().subtract(&block, &hole).unwrap();
    let exact = 27000.0 - PI * 6.2 * 6.2 * 30.0;

    let design = classify_one(&g, "design", &m);
    let v = count(&design, CellClass::Design) as f64;
    println!(
        "cube-with-hole design {v} mm3, analytic {exact:.1}, error {:.4}",
        v / exact - 1.0
    );
    assert!((v / exact - 1.0).abs() < 0.01);

    let preserve = classify_one(&g, "preserve", &m);
    let vp = count(&preserve, CellClass::Preserve) as f64;
    println!("cube-with-hole preserve {vp} mm3");
    // Conservative only around the hole: no extra layer on the grid-plane faces.
    assert!(vp > exact && vp < exact + 2.0 * PI * 6.2 * 30.0 * 1.5);
    for p in &m.positions {
        assert!(vertex_in_preserve(&g, &preserve, *p), "{p:?}");
    }
    assert_eq!(preserve[g.cell(15, 15, 15)], CellClass::Outside);
    // A cube on the grid has no thickening at all.
    let exact_cube = classify_one(&g, "preserve", &box_mesh([5.0; 3], [12.0; 3]).unwrap());
    assert_eq!(count(&exact_cube, CellClass::Preserve), 343);
}

/// Block 40 x 30 x 10 with a vertical through hole r = 4 at (12, 15).
fn plate_with_hole() -> TriMesh {
    let block = box_mesh([0.0; 3], [40.0, 30.0, 10.0]).unwrap();
    let hole = cylinder([12.0, 15.0, -1.0], [12.0, 15.0, 11.0], 4.0, 0.005).unwrap();
    Boolmesh::default().subtract(&block, &hole).unwrap()
}

fn plate_spec(extra: Value) -> Value {
    let mut v = json!({
        "name": "plate",
        "mesh_preserve": [{"name": "plate", "file": "plate.stl"}],
        "design_space": [{"name": "space", "min": [0, 0, 0], "max": [40, 30, 30]}],
        "regions": {
            "top": {"plane": {"point": [0, 0, 10], "normal": [0, 0, 1]}},
            "bottom": {"plane": {"point": [0, 0, 0], "normal": [0, 0, -1]}},
            "wall": {"cylinder": {"point": [12, 15, 0], "axis": [0, 0, 1], "radius_mm": 4.0}},
        },
        "load_cases": [{
            "name": "c",
            "loads": [{"region": "top", "force_n": [3, -4, -20]}],
            "supports": [{"region": "bottom", "dofs": "xyz"}]
        }],
        "voxel_mm": 1.0,
        "grid_multiple": 1,
        "volume_fraction": 0.3,
        "output": "exact",
        "optimizer": {"max_iterations": 3, "checkpoint_every": 0}
    });
    if let (Some(a), Some(b)) = (v.as_object_mut(), extra.as_object()) {
        for (k, x) in b {
            a.insert(k.clone(), x.clone());
        }
    }
    v
}

fn build_plate(name: &str, spec: &Value) -> Result<(Problem, Setup), String> {
    let dir = fixture_dir(name);
    write_stl(&dir, "plate.stl", &plate_with_hole());
    let s: Spec = serde_json::from_value(spec.clone()).unwrap();
    problem::build_in(&s, &dir)
}

fn interface<'a>(p: &'a Problem, name: &str) -> &'a InterfacePatch {
    let x = p.exact.as_ref().unwrap();
    x.interfaces
        .iter()
        .find(|i| i.patch.region == name)
        .expect("interface")
}

#[test]
fn selectors_resolve_near_analytic() {
    let spec = plate_spec(json!({"interfaces": ["wall"]}));
    let (p, _) = build_plate("selectors", &spec).unwrap();
    let top = interface(&p, "top").patch.area_mm2;
    let wall = interface(&p, "wall").patch.area_mm2;
    // Against the true circle, and exactly against the inscribed polygon that a
    // 0.005 chord gives: the polygon is about 4e-4 short on a 4 mm radius.
    let top_exact = 1200.0 - PI * 16.0;
    let wall_exact = 2.0 * PI * 4.0 * 10.0;
    let n = circle_segments(4.0, 0.005).unwrap() as f64;
    let top_polygon = 1200.0 - 0.5 * n * 16.0 * (2.0 * PI / n).sin();
    let wall_polygon = n * 2.0 * 4.0 * (PI / n).sin() * 10.0;
    println!(
        "top {top} vs circle {top_exact} ({:.2e}), polygon ({:.2e}); wall {wall} vs circle \
         {wall_exact} ({:.2e}), polygon ({:.2e})",
        top / top_exact - 1.0,
        top / top_polygon - 1.0,
        wall / wall_exact - 1.0,
        wall / wall_polygon - 1.0
    );
    assert!((top / top_exact - 1.0).abs() < 1e-3);
    assert!((wall / wall_exact - 1.0).abs() < 1e-3);
    assert!((top / top_polygon - 1.0).abs() < 1e-5);
    assert!((wall / wall_polygon - 1.0).abs() < 1e-5);
    assert!(interface(&p, "wall").is_listed);
    assert!(interface(&p, "top").is_load);
    assert!(interface(&p, "bottom").is_support);

    // `within` cuts exactly; a sub-rectangle away from the hole has its area.
    let mut s = spec.clone();
    s["regions"]["sub"] = json!({"plane": {"point": [0, 0, 10], "normal": [0, 0, 1]},
               "within": {"min": [20, 5, 9], "max": [35, 25, 11]}, "body": "plate"});
    s["interfaces"] = json!(["sub"]);
    let (p, _) = build_plate("selectors", &s).unwrap();
    let sub = &interface(&p, "sub").patch;
    assert!((sub.area_mm2 - 300.0).abs() < 1e-9, "{}", sub.area_mm2);
    assert!(sub.clipped);

    // An M1 plane box still works, and matches the plane selector on a face.
    let mut s = spec.clone();
    s["regions"]["top"] = json!({"min": [0, 0, 10], "max": [40, 30, 10]});
    let (p, _) = build_plate("selectors", &s).unwrap();
    assert!((interface(&p, "top").patch.area_mm2 / top_polygon - 1.0).abs() < 1e-5);

    // Facing matters: the top plane with a downward normal matches nothing.
    for (region, code) in [
        (
            json!({"plane": {"point": [0, 0, 10], "normal": [0, 0, -1]}}),
            "REGION_EMPTY [ghost]",
        ),
        (
            json!({"plane": {"point": [0, 0, 5], "normal": [0, 0, 1]}}),
            "REGION_EMPTY [ghost]",
        ),
        (
            json!({"cylinder": {"point": [12, 15, 0], "axis": [0, 0, 1], "radius_mm": 4.2}}),
            "REGION_EMPTY [ghost]",
        ),
        (
            json!({"plane": {"point": [0, 0, 10], "normal": [0, 0, 1]}, "body": "nope"}),
            "REGION_BODY_UNKNOWN [ghost]",
        ),
    ] {
        let mut s = spec.clone();
        s["regions"]["ghost"] = region;
        let e = build_plate("selectors", &s).err().unwrap();
        assert!(e.contains(code), "{e}");
    }
}

fn err_norm(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt()
}

#[test]
fn load_deposit_force_and_moment() {
    // Force on a plane patch and on a cylinder wall.
    let mut s = plate_spec(json!({}));
    s["load_cases"][0]["loads"] = json!([
        {"region": "top", "force_n": [3, -4, -20]},
        {"region": "wall", "force_n": [10, 0, 0]},
    ]);
    // Clear of both patches, or the supports would absorb some of the load.
    s["regions"]["pin"] = json!({"min": [36, 26, 3], "max": [40, 30, 7]});
    s["load_cases"][0]["supports"] = json!([{"region": "pin"}]);
    let (p, setup) = build_plate("loads", &s).unwrap();
    for (l, f) in setup
        .loads
        .iter()
        .zip([[3.0, -4.0, -20.0], [10.0, 0.0, 0.0]])
    {
        println!(
            "{}: force {:?} err {:.2e} N, moment err {:.2e} N*m, {} samples, {} nodes, renorm {}",
            l.region,
            l.deposited_force_n,
            l.force_error_n,
            l.moment_error_nm,
            l.sample_points,
            l.nodes,
            l.renormalized_points
        );
        assert!(err_norm(l.deposited_force_n, f) < 1e-11);
        assert!(l.force_error_n < 1e-11);
        // A trilinear spread keeps the moment unless corners were missing.
        assert_eq!(l.renormalized_points, 0);
        assert!(l.moment_error_nm < 1e-11);
    }
    let mut total = [0.0; 3];
    for (i, v) in p.cases[0].rhs.iter().enumerate() {
        total[i % 3] += v;
    }
    assert!(err_norm(total, [13.0, -4.0, -20.0]) < 1e-11, "{total:?}");
    assert!(
        !setup
            .warnings
            .iter()
            .any(|w| w.starts_with("LOAD_ON_FIXED_DOFS"))
    );

    // A support on the loaded surface absorbs load, and says so.
    let mut s2 = s.clone();
    s2["load_cases"][0]["supports"] = json!([{"region": "bottom"}]);
    let (_, setup2) = build_plate("loads", &s2).unwrap();
    assert!(
        setup2
            .warnings
            .iter()
            .any(|w| w.starts_with("LOAD_ON_FIXED_DOFS"))
    );

    // Torque with zero net force on a plane patch and on a cylinder wall.
    for (region, m) in [
        ("top", [0.0, 0.0, 0.25]),
        ("bottom", [0.0, 0.0, -0.1]),
        ("wall", [0.0, 0.0, 0.25]),
    ] {
        let mut s = plate_spec(json!({}));
        s["load_cases"][0]["loads"] = json!([{"region": region, "moment_nm": m}]);
        // Support the far side only, so the loaded surface keeps every node.
        s["regions"]["pin"] = json!({"min": [36, 26, 3], "max": [40, 30, 7]});
        s["load_cases"][0]["supports"] = json!([{"region": "pin"}]);
        let (p, setup) = build_plate("loads", &s).unwrap();
        let l = &setup.loads[0];
        println!(
            "{region}: moment {:?} err {:.2e} N*m, net force {:?}",
            l.deposited_moment_nm, l.moment_error_nm, l.deposited_force_n
        );
        assert_eq!(l.kind, "moment");
        // Tens of newtons cancel over about 1e5 samples.
        assert!(err_norm(l.deposited_force_n, [0.0; 3]) < 1e-9);
        assert!(err_norm(l.deposited_moment_nm, m) < 1e-12, "{l:?}");
        let mut total = [0.0; 3];
        for (i, v) in p.cases[0].rhs.iter().enumerate() {
            total[i % 3] += v;
        }
        assert!(err_norm(total, [0.0; 3]) < 1e-9, "{total:?}");
    }

    // `at_mm` needs a force.
    let mut s = plate_spec(json!({}));
    s["load_cases"][0]["loads"] =
        json!([{"region": "top", "moment_nm": [0, 0, 1], "at_mm": [0, 0, 0]}]);
    let e = build_plate("loads", &s).err().unwrap();
    assert!(e.contains("LOAD_AT_NEEDS_FORCE"), "{e}");
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// M3: the rigid-patch deposit carries any force and moment (and a force at a
/// stated point) on a plane patch, a plane patch with a hole and a cylinder
/// wall, to round-off.
#[test]
fn rigid_patch_deposit_force_and_moment() {
    let regions = [
        // Plane, away from the hole.
        (
            "top_plain",
            json!({"plane": {"point": [0, 0, 10], "normal": [0, 0, 1]},
                   "within": {"min": [20, 2, 9], "max": [38, 28, 11]}}),
        ),
        // The top face with the hole through it.
        (
            "top",
            json!({"plane": {"point": [0, 0, 10], "normal": [0, 0, 1]}}),
        ),
        // The hole wall.
        (
            "wall",
            json!({"cylinder": {"point": [12, 15, 0], "axis": [0, 0, 1], "radius_mm": 4.0}}),
        ),
    ];
    let f = [12.0, -7.0, 30.0];
    let m = [0.4, -0.25, 0.15];
    let at = [5.0, 40.0, 61.0];
    for (region, sel) in regions {
        for (load, want_kind) in [
            (json!({"region": region, "moment_nm": m}), "moment"),
            (
                json!({"region": region, "force_n": f, "moment_nm": m}),
                "force_and_moment",
            ),
            (
                json!({"region": region, "force_n": f, "at_mm": at}),
                "force_at_point",
            ),
        ] {
            let mut s = plate_spec(json!({}));
            s["regions"][region] = sel.clone();
            s["load_cases"][0]["loads"] = json!([load.clone()]);
            s["regions"]["pin"] = json!({"min": [36, 26, 3], "max": [40, 30, 7]});
            s["load_cases"][0]["supports"] = json!([{"region": "pin"}]);
            let (p, setup) = build_plate("rigid", &s).unwrap();
            let l = &setup.loads[0];
            assert_eq!(l.kind, want_kind);
            let c = l.centroid_mm;
            let want_f = if load.get("force_n").is_some() {
                f
            } else {
                [0.0; 3]
            };
            let mut want_m = if load.get("moment_nm").is_some() {
                m
            } else {
                [0.0; 3]
            };
            if load.get("at_mm").is_some() {
                // The plate frame is the part frame; the transform only shifts.
                let t = &setup.transform;
                let atp = t.point(at);
                let arm = [0, 1, 2].map(|d| (atp[d] - c[d]) * 1e-3);
                let extra = cross(arm, f);
                for d in 0..3 {
                    want_m[d] += extra[d];
                }
                assert_eq!(l.at_mm, Some(atp));
            }
            let fe = err_norm(l.deposited_force_n, want_f);
            let me = err_norm(l.deposited_moment_nm, want_m);
            println!(
                "{region} {want_kind}: area {:.2}, {} samples, renorm {}, F err {fe:.2e} N, M err \
                 {me:.2e} N*m (|M| {:.3})",
                l.area_mm2,
                l.sample_points,
                l.renormalized_points,
                norm(want_m)
            );
            assert_eq!(l.renormalized_points, 0);
            assert!(fe < 1e-10 * norm(f).max(1.0), "{l:?}");
            assert!(me < 1e-12 * norm(want_m).max(1.0), "{l:?}");
            assert!(l.force_error_n < 1e-10 * norm(f) && l.moment_error_nm < 1e-12);
            // The right-hand side carries the same resultant.
            let mut total = [0.0; 3];
            for (i, v) in p.cases[0].rhs.iter().enumerate() {
                total[i % 3] += v;
            }
            assert!(err_norm(total, want_f) < 1e-10 * norm(f).max(1.0));
        }
    }
}

/// M3: support variants are validated and resolved; the optimizer's own
/// support set is unchanged by them.
#[test]
fn support_variants_validate_and_resolve() {
    let base = plate_spec(json!({}));
    let (p0, _) = build_plate("variants", &base).unwrap();
    let mut s = base.clone();
    s["support_variants"] = json!([{"name": "clamp", "description": "bolt",
        "supports": [{"region": "wall", "dofs": "xy"}, {"region": "bottom", "dofs": "z"}]}]);
    let (p, setup) = build_plate("variants", &s).unwrap();
    assert_eq!(p.fixed, p0.fixed);
    assert_eq!(p.cases[0].rhs, p0.cases[0].rhs);
    let v = &p.support_variants[0];
    assert_eq!(v.name, "clamp");
    assert!(v.patches[0].cylinder.is_some() && v.patches[1].cylinder.is_none());
    assert_eq!(v.patches[0].axes, vec![0, 1]);
    assert_eq!(setup.support_variants[0].supports[1].dofs, "z");
    // The variant's regions are interfaces (they must stay exposed).
    assert!(interface(&p, "wall").is_support);
    for (bad, code) in [
        (
            json!([{"name": "case", "supports": [{"region": "wall"}]}]),
            "SPEC_SUPPORT_VARIANT_INVALID",
        ),
        (
            json!([{"name": "a", "supports": []}]),
            "SPEC_SUPPORT_VARIANT_INVALID",
        ),
        (
            json!([{"name": "a", "supports": [{"region": "wall"}]}, {"name": "a", "supports": [{"region": "wall"}]}]),
            "SPEC_SUPPORT_VARIANT_INVALID",
        ),
        (
            json!([{"name": "a", "supports": [{"region": "nope"}]}]),
            "SPEC_REGION_UNKNOWN",
        ),
        (
            json!([{"name": "a", "supports": [{"region": "wall", "dofs": "q"}]}]),
            "SPEC_SUPPORT_DOFS_INVALID",
        ),
    ] {
        let mut s = base.clone();
        s["support_variants"] = bad;
        let e = build_plate("variants", &s).err().unwrap();
        assert!(e.contains(code), "{e}");
    }
}

/// M3: reactions K u on fixed DOFs (inactive nodes included) balance the
/// applied load, on the case supports and on a bolt-clamp variant.
#[test]
fn reactions_balance_small_exact_case() {
    use gendesign_topopt::reactions;
    use gendesign_topopt::solver::{JacobiPcg, SolverBackend};
    // Design space over the left half only: the right half above the plate
    // is Outside, so Emin cells tie active nodes to pinned inactive ones.
    let mut s = plate_spec(json!({
        "design_space": [{"name": "space", "min": [0, 0, 0], "max": [20, 30, 30]}]
    }));
    // Bonded underside left of the hole; clamp: hole wall in-plane plus a
    // bearing ring on the underside.
    s["regions"]["left_bottom"] = json!({"plane": {"point": [0, 0, 0], "normal": [0, 0, -1]},
        "within": {"min": [0, 0, -1], "max": [20, 30, 1]}});
    s["regions"]["ring"] = json!({"plane": {"point": [0, 0, 0], "normal": [0, 0, -1]},
        "within": {"min": [5, 8, -1], "max": [19, 22, 1]}});
    s["regions"]["load_face"] = json!({"plane": {"point": [40, 0, 0], "normal": [1, 0, 0]}});
    s["load_cases"] = json!([
        {"name": "pull", "loads": [{"region": "load_face", "force_n": [0, 8, -20], "at_mm": [50, 15, 5]}],
         "supports": [{"region": "left_bottom"}]},
        {"name": "twist", "loads": [{"region": "load_face", "moment_nm": [0.3, 0.1, -0.2]}],
         "supports": [{"region": "left_bottom"}]},
    ]);
    s["support_variants"] = json!([{"name": "clamp", "supports": [
        {"region": "wall", "dofs": "xy"}, {"region": "ring", "dofs": "z"}]}]);
    let (p, setup) = build_plate("reactions", &s).unwrap();
    assert_eq!(p.support_variants.len(), 1);
    assert_eq!(setup.support_variants[0].supports.len(), 2);
    // The optimizer grid's analysis: full density on non-void cells.
    let scale: Vec<f64> = p
        .classes
        .iter()
        .map(|c| if c.is_void() { 1e-6 } else { 1.0 })
        .collect();
    let solve = |fixed: &[bool], cases: &[problem::CaseRhs]| {
        let frozen: Vec<bool> = p.classes.iter().map(|c| c.is_void()).collect();
        let mut b = JacobiPcg::new();
        b.setup(&p.grid, &frozen, fixed, &p.ke0).unwrap();
        b.update(&scale).unwrap();
        cases
            .iter()
            .map(|c| {
                let mut u = vec![0.0; p.grid.dofs()];
                let st = b.solve(&c.rhs, &mut u, 1e-10, 50_000).unwrap();
                assert!(st.converged);
                u
            })
            .collect::<Vec<_>>()
    };
    let resolved = p.boundary.resolve(&p.grid, &p.classes).unwrap();
    assert_eq!(resolved.sets.len(), 2);
    assert_eq!(resolved.sets[0].fixed, p.fixed);
    for set in &resolved.sets {
        let u = solve(&set.fixed, &set.cases);
        let reps = reactions::case_reports(
            &p.grid,
            &setup.transform,
            &p.ke0.k,
            &scale,
            &set.supports,
            &set.fixed,
            &set.cases,
            &u,
        )
        .unwrap();
        for r in &reps {
            println!(
                "{}/{}: applied F {:?} M {:?}; reaction F {:?} M {:?}; inactive {:?}; \
                 imbalance {:.2e} N ({:.2e} rel), {:.2e} N*m ({:.2e} rel)",
                r.supports,
                r.case,
                r.applied_force_n,
                r.applied_moment_nm,
                r.reaction_force_n,
                r.reaction_moment_nm,
                r.inactive_force_n,
                r.force_imbalance_n,
                r.relative_force_imbalance,
                r.moment_imbalance_nm,
                r.relative_moment_imbalance
            );
            for pr in &r.patches {
                println!(
                    "  {} {}: {:?} {:?}",
                    pr.region, pr.dofs, pr.force_n, pr.bearing
                );
            }
            assert!(r.relative_force_imbalance < 1e-6, "{r:?}");
            assert!(r.relative_moment_imbalance < 1e-6, "{r:?}");
            // Inactive nodes carry a little through the Emin cells (0.2% of
            // the pull here); it is part of the balance.
            assert!(norm(r.inactive_force_n) > 0.0);
            if norm(r.applied_force_n) > 1e-6 {
                assert!(norm(r.inactive_force_n) < 1e-2 * norm(r.applied_force_n));
            }
        }
        if set.supports.name == "clamp" {
            let pull = &reps[0];
            let wall = &pull.patches[0];
            let b = wall.bearing.as_ref().expect("bearing on the hole wall");
            assert!((b.diameter_mm - 8.0).abs() < 1e-9 && (b.length_mm - 10.0).abs() < 1e-6);
            // The wall takes the in-plane load, 8 N along y, less what the
            // Emin cells pass to inactive nodes (about 2e-4 of it here).
            assert!((b.inplane_force_n - 8.0).abs() < 1e-2, "{b:?}");
            let want = b.inplane_force_n / (8e-3 * 10e-3);
            assert!((b.stress_pa / want - 1.0).abs() < 1e-6, "{b:?}");
        }
    }
}

#[test]
fn load_sample_in_void_relocates_or_fails() {
    // Cells only around one block; a patch far from any active node fails, and
    // one whose own cell lost its corners moves to the nearest active cell.
    use gendesign_topopt::bc::{self, PatchLoad};
    let g = grid([10, 4, 4], 1.0, [0.0; 3]);
    let mut classes = vec![CellClass::Outside; g.cells()];
    for k in 0..4 {
        for j in 0..4 {
            for i in 0..3 {
                classes[g.cell(i, j, k)] = CellClass::Preserve;
            }
        }
    }
    let masks = bc::node_masks(&g, &classes);
    let patch = |x: f64| {
        let mut m = TriMesh::new();
        for p in [[x, 1.0, 1.0], [x, 1.2, 1.0], [x, 1.0, 1.2]] {
            m.push_vertex(p).unwrap();
        }
        m.push_triangle([0, 1, 2], 0);
        m
    };
    let load = |m: &TriMesh| {
        bc::deposit_patch_load(
            &g,
            &masks,
            &PatchLoad {
                mesh: m,
                axis: [1.0, 0.0, 0.0],
                force_n: Some([0.0, 0.0, 5.0]),
                moment_nm: None,
                at_mm: None,
                case: "c",
                region: "r",
            },
        )
    };
    let near = load(&patch(4.5)).unwrap();
    assert!(near.report.relocated_points > 0);
    assert!(near.report.force_error_n < 1e-12);
    let far = load(&patch(8.5)).err().unwrap();
    assert!(
        far.contains("LOAD_POINT_WITHOUT_ACTIVE_NODE [c/r]"),
        "{far}"
    );
}

/// A cube fixture: every orientation gives the same grid up to axes.
fn cube_spec(up: &str, rotate: i32) -> Value {
    json!({
        "name": "cube",
        "design_space": [{"name": "space", "min": [0, 0, 0], "max": [20, 20, 20]}],
        "mesh_preserve": [{"name": "block", "file": "block.stl"}],
        "mesh_obstacles": [{"name": "bolt", "file": "bolt.stl"}],
        "regions": {
            "seat": {"plane": {"point": [0, 0, 0], "normal": [0, 0, -1]}},
            "bore": {"cylinder": {"point": [5.5, 6.5, 0], "axis": [0, 0, 1], "radius_mm": 2.0}},
            "side": {"plane": {"point": [0, 0, 0], "normal": [-1, 0, 0]}},
        },
        "load_cases": [{
            "name": "c",
            "loads": [{"region": "bore", "force_n": [1, 2, 3]},
                      {"region": "side", "force_n": [0, -7, 0]}],
            "supports": [{"region": "seat", "dofs": "xy"}]
        }],
        "orientation": {"up": up, "rotate_z_deg": rotate},
        "voxel_mm": 1.0,
        "grid_multiple": 1,
        "obstacle_dilation_mm": 1.5,
        "filter_radius_mm": 1.5,
        "volume_fraction": 0.3,
    })
}

fn cube_build(up: &str, rotate: i32) -> (Problem, Setup) {
    let dir = fixture_dir("cube");
    let block = box_mesh([0.0, 0.0, 0.0], [12.0, 13.0, 6.0]).unwrap();
    let hole = cylinder([5.5, 6.5, -1.0], [5.5, 6.5, 7.0], 2.0, 0.005).unwrap();
    let bolt = cylinder([5.5, 6.5, 0.0], [5.5, 6.5, 20.0], 1.9, 0.005).unwrap();
    write_stl(
        &dir,
        "block.stl",
        &Boolmesh::default().subtract(&block, &hole).unwrap(),
    );
    write_stl(&dir, "bolt.stl", &bolt);
    let s: Spec = serde_json::from_value(cube_spec(up, rotate)).unwrap();
    problem::build_in(&s, &dir).unwrap()
}

#[test]
fn six_orientations_consistent() {
    let (rp, rs) = cube_build("+Z", 0);
    let reference = (rs.counts.clone(), rs.fixed_dofs);
    println!("+Z: {:?}, fixed {}", rs.counts, rs.fixed_dofs);
    assert!(rs.counts.preserve > 0 && rs.counts.obstacle > 0 && rs.counts.design > 0);
    for up in ["+X", "-X", "+Y", "-Y", "+Z", "-Z"] {
        for rotate in [0, 90] {
            let (p, s) = cube_build(up, rotate);
            println!("{up} {rotate}: {:?}", s.counts);
            assert_eq!(p.grid.dims(), [20, 20, 20]);
            assert_eq!(s.counts, reference.0, "{up} {rotate}");
            assert_eq!(s.fixed_dofs, reference.1, "{up} {rotate}");
            // Cell by cell, through the transform.
            for e in 0..p.grid.cells() {
                let part = s.transform.point_to_part(p.grid.cell_center_mm(e));
                let back = rs.transform.point(part);
                let ijk = [0, 1, 2]
                    .map(|a| ((back[a] - rp.grid.origin_mm[a]) / rp.grid.h_mm).floor() as usize);
                assert_eq!(
                    p.classes[e],
                    rp.classes[rp.grid.cell(ijk[0], ijk[1], ijk[2])]
                );
            }
            // The force vector, rotated, and the same resultant in the part frame.
            let rot = Transform {
                rotation: s.transform.rotation,
                translation_mm: [0.0; 3],
            };
            for (l, f) in s.loads.iter().zip([[1.0, 2.0, 3.0], [0.0, -7.0, 0.0]]) {
                assert!(
                    err_norm(l.deposited_force_n, rot.vector(f)) < 1e-11,
                    "{l:?}"
                );
                assert!(err_norm(rot.vector_to_part(l.deposited_force_n), f) < 1e-11);
            }
            // Same patch and body geometry in the printer frame.
            let x = p.exact.as_ref().unwrap();
            let bbox = x.preserve[0].mesh.bbox().unwrap();
            assert!(bbox.0[2] >= 0.0);
            let bore = interface(&p, "bore");
            assert!((bore.patch.area_mm2 / (2.0 * PI * 2.0 * 6.0) - 1.0).abs() < 1e-3);
        }
    }
}

#[test]
fn intake_refuses_bad_bodies() {
    let dir = fixture_dir("intake");
    let good = plate_with_hole();
    write_stl(&dir, "plate.stl", &good);
    let run = |extra: Value| -> Result<(Problem, Setup), String> {
        let s: Spec = serde_json::from_value(plate_spec(extra)).unwrap();
        problem::build_in(&s, &dir)
    };

    // Open.
    let mut open = good.clone();
    open.triangles.pop();
    open.tags.pop();
    write_stl(&dir, "open.stl", &open);
    let e = run(json!({"mesh_preserve": [{"name": "plate", "file": "open.stl"}]}))
        .err()
        .unwrap();
    assert!(
        e.contains("MESH_BODY_NOT_CLOSED_SOLID [preserve/plate]"),
        "{e}"
    );

    // Misoriented.
    let mut bad = good.clone();
    bad.triangles[0].swap(1, 2);
    write_stl(&dir, "bad.stl", &bad);
    let e = run(json!({"mesh_preserve": [{"name": "plate", "file": "bad.stl"}]}))
        .err()
        .unwrap();
    assert!(e.contains("MESH_BODY_NOT_CLOSED_SOLID"), "{e}");

    // Inverted: flipped with a warning.
    let mut inv = good.clone();
    inv.flip();
    write_stl(&dir, "inv.stl", &inv);
    let (p, s) = run(json!({"mesh_preserve": [{"name": "plate", "file": "inv.stl"}]})).unwrap();
    assert!(
        s.warnings
            .iter()
            .any(|w| w.starts_with("MESH_BODY_INVERTED [preserve/plate]"))
    );
    assert!(p.exact.as_ref().unwrap().preserve[0].mesh.signed_volume() > 0.0);

    // A flipped shell in a body of several: refused with its box. A cavity, the
    // same flip nested inside a solid, is fine.
    let mut flipped = box_mesh([50.0, 0.0, 0.0], [52.0, 2.0, 2.0]).unwrap();
    flipped.flip();
    let mut two = good.clone();
    two.append(&flipped).unwrap();
    write_stl(&dir, "two.stl", &two);
    let e = run(json!({"mesh_preserve": [{"name": "plate", "file": "two.stl"}]}))
        .err()
        .unwrap();
    assert!(
        e.contains("MESH_BODY_SHELL_INVERTED [preserve/plate]"),
        "{e}"
    );
    let mut void = box_mesh([30.0, 10.0, 2.0], [32.0, 12.0, 4.0]).unwrap();
    void.flip();
    let mut hollow = good.clone();
    hollow.append(&void).unwrap();
    write_stl(&dir, "hollow.stl", &hollow);
    run(json!({"mesh_preserve": [{"name": "plate", "file": "hollow.stl"}]})).unwrap();

    // Vertices on the radius do not make a coarse polygon a cylinder.
    let eight = {
        let block = box_mesh([0.0; 3], [40.0, 30.0, 10.0]).unwrap();
        let tool = gendesign_meshops::primitives::cylinder_segments(
            [12.0, 15.0, -1.0],
            [12.0, 15.0, 11.0],
            4.0,
            8,
        )
        .unwrap();
        Boolmesh::default().subtract(&block, &tool).unwrap()
    };
    write_stl(&dir, "eight.stl", &eight);
    let e = run(json!({"mesh_preserve": [{"name": "plate", "file": "eight.stl"}]}))
        .err()
        .unwrap();
    assert!(e.contains("REGION_TESSELLATION_TOO_COARSE [wall]"), "{e}");

    // Overlap names both bodies and the volume; a shank in the hole passes.
    let shank = cylinder([12.0, 15.0, 0.0], [12.0, 15.0, 10.0], 3.9, 0.005).unwrap();
    let thick = cylinder([12.0, 15.0, 0.0], [12.0, 15.0, 10.0], 4.5, 0.005).unwrap();
    write_stl(&dir, "shank.stl", &shank);
    write_stl(&dir, "thick.stl", &thick);
    let (_, s) = run(json!({"mesh_obstacles": [{"name": "shank", "file": "shank.stl"}]})).unwrap();
    let rec = &s.exact.as_ref().unwrap().preserve_obstacle_overlaps;
    println!("shank overlap {rec:?}");
    assert!(rec[0].volume_mm3 <= rec[0].limit_mm3);
    let e = run(json!({"mesh_obstacles": [{"name": "fat", "file": "thick.stl"}]}))
        .err()
        .unwrap();
    println!("{e}");
    assert!(e.contains("PRESERVE_OBSTACLE_OVERLAP [plate / fat]"), "{e}");
    // pi (4.5^2 - 4^2) 10 = 133.5 mm3.
    assert!(e.contains("133."), "{e}");

    // 3MF: object_id required with several objects, and selects one.
    let spare = box_mesh([100.0; 3], [101.0; 3]).unwrap();
    let bytes = threemf::write_objects(&[(4, "spare", &spare), (9, "plate", &good)]).unwrap();
    std::fs::write(dir.join("two.3mf"), bytes).unwrap();
    let e = run(json!({"mesh_preserve": [{"name": "plate", "file": "two.3mf"}]}))
        .err()
        .unwrap();
    assert!(e.contains("3MF_OBJECT_ID_REQUIRED"), "{e}");
    let (p, _) =
        run(json!({"mesh_preserve": [{"name": "plate", "file": "two.3mf", "object_id": 9}]}))
            .unwrap();
    assert_eq!(
        p.exact.as_ref().unwrap().preserve[0].mesh.triangles.len(),
        good.triangles.len()
    );

    let e = run(json!({"mesh_preserve": [{"name": "plate", "file": "missing.stl"}]}))
        .err()
        .unwrap();
    assert!(
        e.contains("MESH_BODY_READ [preserve/plate] missing.stl"),
        "{e}"
    );
}

#[test]
fn generate_end_to_end_is_thread_independent() {
    let dir = fixture_dir("e2e");
    write_stl(&dir, "plate.stl", &plate_with_hole());
    let mut spec = plate_spec(json!({}));
    spec["optimizer"] = json!({"max_iterations": 6, "checkpoint_every": 0});
    spec["volume_fraction"] = json!(0.2);
    // The top face is inside the design space, so material may cover it.
    spec["load_cases"][0]["loads"][0]["region"] = json!("wall");
    std::fs::write(dir.join("spec.json"), spec.to_string()).unwrap();
    let mut files = Vec::new();
    for threads in [1, 3] {
        let out = dir.join(format!("out{threads}"));
        let r =
            gendesign_topopt::run::generate(&dir.join("spec.json"), &out, threads, false).unwrap();
        println!("{}", r.summary);
        assert!(
            r.part.written,
            "{:?}",
            r.exact_output.as_ref().map(|x| &x.failures)
        );
        files.push(
            ["part.stl", "part.3mf", "density.vti", "spec.resolved.json"]
                .map(|f| std::fs::read(out.join(f)).unwrap()),
        );
    }
    assert_eq!(files[0], files[1]);
}

#[test]
fn box_regions_still_parse_and_serialize_identically() {
    let v = json!({"min": [0.5, 1.0, 2.0], "max": [3.0, 4.0, 2.0], "tolerance_mm": 0.25});
    let r: gendesign_topopt::spec::Region = serde_json::from_value(v.clone()).unwrap();
    assert!(matches!(r, gendesign_topopt::spec::Region::Box(_)));
    assert_eq!(serde_json::to_value(&r).unwrap(), v);
    let bad = json!({"min": [0, 0, 0], "max": [1, 1, 1], "radius": 3});
    assert!(serde_json::from_value::<gendesign_topopt::spec::Region>(bad).is_err());
    let both = json!({"plane": {"point": [0, 0, 0], "normal": [0, 0, 1]},
                      "cylinder": {"point": [0, 0, 0], "axis": [0, 0, 1], "radius_mm": 1}});
    assert!(serde_json::from_value::<gendesign_topopt::spec::Region>(both).is_err());
}

fn cyl(a: [f64; 3], b: [f64; 3], d: f64) -> TriMesh {
    cylinder(a, b, 0.5 * d, 0.005).unwrap()
}

/// The brief's NEMA 17 mount, setup only: multi-shell obstacles, touching faces.
#[test]
fn nema17_setup() {
    let dir = fixture_dir("nema17");
    let b = Boolmesh::default();
    let m3 = [[-15.5, 45.5], [15.5, 45.5], [-15.5, 76.5], [15.5, 76.5]];
    let m5 = [[-20.0, 22.0], [20.0, 22.0]];
    let along_y = |p: [f64; 2], y: [f64; 2], d: f64| cyl([p[0], y[0], p[1]], [p[0], y[1], p[1]], d);
    let along_z = |p: [f64; 2], z: [f64; 2], d: f64| cyl([p[0], p[1], z[0]], [p[0], p[1], z[1]], d);
    let shells = |parts: Vec<TriMesh>| {
        let mut m = TriMesh::new();
        for x in &parts {
            m.append(x).unwrap();
        }
        m
    };
    let mut plate = box_mesh([-21.0, 0.0, 40.0], [21.0, 5.0, 82.0]).unwrap();
    plate = b
        .subtract(&plate, &along_y([0.0, 61.0], [-1.0, 6.0], 23.0))
        .unwrap();
    for p in m3 {
        plate = b.subtract(&plate, &along_y(p, [-1.0, 6.0], 3.4)).unwrap();
    }
    let mut foot = box_mesh([-30.0, 12.0, 0.0], [30.0, 32.0, 5.0]).unwrap();
    for p in m5 {
        foot = b.subtract(&foot, &along_z(p, [-1.0, 6.0], 5.5)).unwrap();
    }
    let files: Vec<(&str, TriMesh)> = vec![
        ("plate.stl", plate),
        ("foot.stl", foot),
        (
            "motor.stl",
            box_mesh([-21.5, -40.0, 39.5], [21.5, 0.0, 82.5]).unwrap(),
        ),
        ("pilot.stl", along_y([0.0, 61.0], [0.0, 5.0], 22.9)),
        ("pulley.stl", along_y([0.0, 61.0], [5.0, 30.0], 26.0)),
        (
            "m3s.stl",
            shells(m3.iter().map(|&p| along_y(p, [0.0, 5.0], 3.3)).collect()),
        ),
        (
            "m3a.stl",
            shells(m3.iter().map(|&p| along_y(p, [5.0, 40.0], 7.0)).collect()),
        ),
        (
            "m5s.stl",
            shells(m5.iter().map(|&p| along_z(p, [0.0, 5.0], 5.4)).collect()),
        ),
        (
            "m5a.stl",
            shells(m5.iter().map(|&p| along_z(p, [5.0, 45.0], 11.0)).collect()),
        ),
        (
            "rail.stl",
            box_mesh([-60.0, 12.0, -20.0], [60.0, 32.0, 0.0]).unwrap(),
        ),
    ];
    for (f, m) in &files {
        write_stl(&dir, f, m);
    }
    let obstacles: Vec<Value> = files[2..]
        .iter()
        .map(|(f, _)| json!({"name": f.trim_end_matches(".stl"), "file": f}))
        .collect();
    let mut regions = json!({
        "mate": {"plane": {"point": [0, 0, 0], "normal": [0, -1, 0]}, "body": "motor_plate"},
        "seat": {"plane": {"point": [0, 0, 0], "normal": [0, 0, -1]}, "body": "foot"},
        "pilot": {"cylinder": {"point": [0, 0, 61], "axis": [0, 1, 0], "radius_mm": 11.5}},
    });
    let mut listed = vec!["pilot".to_string()];
    for (i, p) in m3.iter().enumerate() {
        let n = format!("m3_{i}");
        regions[&n] =
            json!({"cylinder": {"point": [p[0], 0, p[1]], "axis": [0, 1, 0], "radius_mm": 1.7}});
        listed.push(n);
    }
    for (i, p) in m5.iter().enumerate() {
        let n = format!("m5_{i}");
        regions[&n] =
            json!({"cylinder": {"point": [p[0], p[1], 0], "axis": [0, 0, 1], "radius_mm": 2.75}});
        listed.push(n);
    }
    let support = json!([{"region": "seat", "dofs": "xyz"}]);
    let spec = json!({
        "name": "nema17",
        "design_space": [{"name": "space", "min": [-30, 0, 0], "max": [30, 40, 82]}],
        "mesh_preserve": [{"name": "motor_plate", "file": "plate.stl"}, {"name": "foot", "file": "foot.stl"}],
        "mesh_obstacles": obstacles,
        "regions": regions,
        "interfaces": listed,
        "load_cases": [
            {"name": "belt_x", "loads": [{"region": "mate", "force_n": [40, 0, 0]}], "supports": support},
            {"name": "belt_z", "loads": [{"region": "mate", "force_n": [0, 0, 40]}], "supports": support},
            {"name": "gravity", "weight": 0.5, "loads": [{"region": "mate", "force_n": [0, 0, -3.5]}], "supports": support},
            {"name": "torque", "weight": 0.5, "loads": [{"region": "mate", "moment_nm": [0, 0.45, 0]}], "supports": support},
        ],
        "orientation": {"up": "+Y"},
        "voxel_mm": 1.0,
        "obstacle_dilation_mm": 1.0,
        "volume_fraction": 0.15,
    });
    std::fs::write(dir.join("spec.json"), spec.to_string()).unwrap();
    let s: Spec = serde_json::from_value(spec).unwrap();
    let (p, setup) = problem::build_in(&s, &dir).unwrap();
    let x = p.exact.as_ref().unwrap();
    println!(
        "{:?} {:?} removed {} fixed {}; timing {:?}",
        p.grid.dims(),
        setup.counts,
        setup.dilation_removed_cells,
        setup.fixed_dofs,
        x.timing
    );
    println!("warnings {:?}", setup.warnings);
    for o in &setup.exact.as_ref().unwrap().preserve_obstacle_overlaps {
        println!(
            "overlap {} / {}: {:.3e} mm3",
            o.preserve, o.obstacle, o.volume_mm3
        );
        assert!(o.volume_mm3 <= o.limit_mm3);
    }
    for l in &setup.loads {
        println!(
            "{}: {} force err {:.2e}, moment err {:.2e} (N*m), renorm {} relocated {}",
            l.case,
            l.region,
            l.force_error_n,
            l.moment_error_nm,
            l.renormalized_points,
            l.relocated_points
        );
        assert!(l.force_error_n < 1e-9);
    }
    assert_eq!(x.interfaces.len(), 9);
    let area = |n: &str| interface(&p, n).patch.area_mm2;
    let circle = |d: f64| 0.25 * PI * d * d;
    let mate = 42.0 * 42.0 - circle(23.0) - 4.0 * circle(3.4);
    println!(
        "mate {} vs {mate}, seat {}, pilot {}",
        area("mate"),
        area("seat"),
        area("pilot")
    );
    assert!((area("mate") / mate - 1.0).abs() < 1e-3);
    assert!((area("seat") / (60.0 * 20.0 - 2.0 * circle(5.5)) - 1.0).abs() < 1e-3);
    assert!((area("pilot") / (PI * 23.0 * 5.0) - 1.0).abs() < 1e-3);
    assert!((area("m3_0") / (PI * 3.4 * 5.0) - 1.0).abs() < 2e-3);
    assert!(setup.counts.design > 0 && setup.counts.obstacle > 0);
}

/// Timing, not a gate: `cargo test --release ... -- --ignored --nocapture`.
#[test]
#[ignore = "measurement"]
fn timing_250k_cells_100k_triangles() {
    let dir = fixture_dir("timing");
    let pad = box_mesh([0.0, 0.0, 0.0], [100.0, 50.0, 4.0]).unwrap();
    let s1 = uv_sphere([28.0, 25.0, 27.0], 18.0, 320, 160).unwrap();
    let s2 = uv_sphere([74.0, 25.0, 27.0], 18.0, 320, 160).unwrap();
    println!(
        "preserve sphere {} triangles, obstacle sphere {}",
        s1.triangles.len(),
        s2.triangles.len()
    );
    write_stl(&dir, "pad.stl", &pad);
    write_stl(&dir, "s1.stl", &s1);
    write_stl(&dir, "s2.stl", &s2);
    let spec = json!({
        "name": "timing",
        "design_space": [{"name": "space", "min": [0, 0, 0], "max": [100, 50, 50]}],
        "mesh_preserve": [{"name": "pad", "file": "pad.stl"}, {"name": "ball", "file": "s1.stl"}],
        "mesh_obstacles": [{"name": "keepout", "file": "s2.stl"}],
        "regions": {
            "top": {"plane": {"point": [0, 0, 4], "normal": [0, 0, 1]}},
            "bottom": {"plane": {"point": [0, 0, 0], "normal": [0, 0, -1]}},
        },
        "load_cases": [{"name": "c", "loads": [{"region": "top", "force_n": [0, 0, -5]}],
                        "supports": [{"region": "bottom"}]}],
        "voxel_mm": 1.0,
        "grid_multiple": 1,
        "obstacle_dilation_mm": 2.0,
        "volume_fraction": 0.2,
    });
    let s: Spec = serde_json::from_value(spec).unwrap();
    for threads in [1, 8] {
        let pool = gendesign_topopt::thread_pool(threads).unwrap();
        let t = std::time::Instant::now();
        let (p, setup) = pool.install(|| problem::build_in(&s, &dir)).unwrap();
        let x = p.exact.as_ref().unwrap();
        println!(
            "{threads} threads: {} cells, {:?}; build {:.3} s; intake {:.3}, overlap {:.3}, selectors {:.3}, classify {:.3} (scan {:.3}, tri {:.3}, dist {:.3}), bc {:.3}",
            p.grid.cells(),
            setup.counts,
            t.elapsed().as_secs_f64(),
            x.timing.intake_s,
            x.timing.overlap_s,
            x.timing.selectors_s,
            x.timing.classify.total_s,
            x.timing.classify.scanline_s,
            x.timing.classify.triangle_s,
            x.timing.classify.distance_s,
            x.timing.bc_s
        );
    }
}
