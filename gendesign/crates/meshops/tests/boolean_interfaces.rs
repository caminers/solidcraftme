//! T7: exact interfaces through the boolean, and the coplanar cases the pipeline
//! really produces: axis-aligned (exactly coplanar), rotated (coplanar only to
//! round-off) and float32-rounded (STL input).
#![allow(clippy::unwrap_used)]
use gendesign_analysis::geometry::inspect_3mf;
use gendesign_meshops::boolean::{overlap_volume, subtract_all, union_all};
use gendesign_meshops::decimate::float32_safe;
use gendesign_meshops::primitives::{box_mesh, cylinder, uv_sphere};
use gendesign_meshops::surface::{hausdorff_sampled, match_source_faces, submesh};
use gendesign_meshops::weld::{default_tolerance, weld_tolerance};
use gendesign_meshops::{Boolmesh, MeshBoolean, TriMesh, check, stl, threemf};

const CHORD: f64 = 0.005;

fn close(a: f64, b: f64, rel: f64, what: &str) {
    assert!(
        (a - b).abs() <= rel * b.abs().max(1e-9),
        "{what}: {a} vs {b} (rel {:.2e})",
        (a - b).abs() / b.abs().max(1e-9)
    );
}

/// A frame the bodies are carried through.
#[derive(Clone, Copy, Debug)]
enum Frame {
    /// As modelled: planes bit-identical, on axis planes.
    Exact,
    /// Rotated: coplanar only to round-off.
    Rotated(f64, [f64; 3]),
    /// Rotated, then rounded to f32 as an STL would be.
    RotatedF32(f64, [f64; 3]),
}

fn rotate(p: [f64; 3], deg: f64, axis: [f64; 3]) -> [f64; 3] {
    let l = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    let k = axis.map(|x| x / l);
    let (s, c) = deg.to_radians().sin_cos();
    let d = k[0] * p[0] + k[1] * p[1] + k[2] * p[2];
    let x = [
        k[1] * p[2] - k[2] * p[1],
        k[2] * p[0] - k[0] * p[2],
        k[0] * p[1] - k[1] * p[0],
    ];
    [0, 1, 2].map(|i| p[i] * c + x[i] * s + k[i] * d * (1.0 - c))
}

impl Frame {
    fn apply(self, m: &TriMesh) -> TriMesh {
        let mut o = m.clone();
        match self {
            Frame::Exact => {}
            Frame::Rotated(d, a) => {
                for p in &mut o.positions {
                    *p = rotate(*p, d, a);
                }
            }
            Frame::RotatedF32(d, a) => {
                for p in &mut o.positions {
                    *p = rotate(*p, d, a).map(|x| x as f32 as f64);
                }
            }
        }
        o
    }
}

const FRAMES: [Frame; 8] = [
    Frame::Exact,
    Frame::Rotated(90.0, [0.0, 0.0, 1.0]),
    Frame::Rotated(17.3, [0.0, 0.0, 1.0]),
    Frame::Rotated(45.0, [1.0, 0.0, 0.0]),
    Frame::Rotated(33.0, [1.0, 2.0, 3.0]),
    Frame::Rotated(1e-7, [0.0, 1.0, 1.0]),
    Frame::RotatedF32(17.3, [0.0, 0.0, 1.0]),
    Frame::RotatedF32(33.0, [1.0, 2.0, 3.0]),
];

/// The chord allowance plus what the frame's rounding and coplanar yield allow.
fn volume_slack(frame: Frame) -> f64 {
    match frame {
        Frame::Exact => 1e-10,
        _ => 1e-3,
    }
}

struct Plate {
    solid: TriMesh,
    volume: f64,
    area: f64,
}

/// `motor_plate` of the reference part: 42 x 42 x 5, with a 23 mm bore.
fn plate(b: &Boolmesh) -> Plate {
    let blank = box_mesh([-21.0, 0.0, 40.0], [21.0, 5.0, 82.0]).unwrap();
    let bore = cylinder([0.0, -1.0, 61.0], [0.0, 6.0, 61.0], 11.5, CHORD).unwrap();
    let solid = b.subtract(&blank, &bore).unwrap();
    let c = check(&solid);
    assert!(c.watertight, "{c:?}");
    Plate {
        solid,
        volume: c.volume,
        area: c.area,
    }
}

fn welded_clean(m: &TriMesh, what: &str) {
    let mut w = m.clone();
    w.weld_exact();
    let c = check(&w);
    assert!(c.watertight, "{what}: {c:?}");
    assert_eq!(c.components, 1, "{what}: {c:?}");
}

/// Part unchanged: same volume and area, closed, one component.
fn unchanged(m: &TriMesh, p: &Plate, frame: Frame, what: &str) {
    welded_clean(m, what);
    let c = check(m);
    assert!(
        (c.volume - p.volume).abs() <= volume_slack(frame),
        "{what}: volume {} vs {}",
        c.volume,
        p.volume
    );
    assert!(
        (c.area - p.area).abs() <= 2.0 * volume_slack(frame),
        "{what}: area {} vs {}",
        c.area,
        p.area
    );
}

#[test]
fn t7_block_hole_slab_sphere() {
    let b = Boolmesh::default();
    let r = 3.2;
    for frame in FRAMES {
        let block0 = frame.apply(&box_mesh([-10.0, -10.0, 0.0], [10.0, 10.0, 10.0]).unwrap());
        let hole_tool =
            frame.apply(&cylinder([0.0, 0.0, -1.0], [0.0, 0.0, 11.0], r, CHORD).unwrap());
        let block = b.subtract(&block0, &hole_tool).unwrap();
        welded_clean(&block, "block with hole");
        // Shares the block's top plane and its +x side plane.
        let slab = frame.apply(&box_mesh([0.0, -10.0, 10.0], [10.0, 10.0, 14.0]).unwrap());
        // Clear of the hole: it joins the slab and the block's top only.
        let sphere = frame.apply(&uv_sphere([12.0, 0.0, 14.0], 8.0, 128, 64).unwrap());
        // The keep-out has the same radius as the hole: walls coincide.
        let keep = frame.apply(&cylinder([0.0, 0.0, -1.0], [0.0, 0.0, 40.0], r, CHORD).unwrap());

        let preserve = union_all(&b, &[&block, &slab]).unwrap();
        welded_clean(&preserve, "preserve union");
        let part = b.union(&preserve, &sphere).unwrap();
        let part = b.subtract(&part, &keep).unwrap();
        welded_clean(&part, "part");

        // Faces that must survive, from the CAD bodies in this frame.
        let src = frame.apply(&box_mesh([-10.0, -10.0, 0.0], [10.0, 10.0, 10.0]).unwrap());
        let bottom_and_side: Vec<u32> = (0..src.triangles.len() as u32)
            .filter(|&t| src.tags[t as usize] == 0 || src.tags[t as usize] == 4)
            .collect();
        let faces = submesh(&src, &bottom_and_side);

        // Hole wall: the CAD block's own wall faces (their normals face the axis).
        let tol = 2e-3;
        let model = |p: [f64; 3]| match frame {
            Frame::Exact => p,
            Frame::Rotated(d, a) | Frame::RotatedF32(d, a) => rotate(p, -d, a),
        };
        let wall_ids: Vec<u32> = (0..block.triangles.len() as u32)
            .filter(|&t| {
                block.triangles[t as usize].iter().all(|&v| {
                    let q = model(block.positions[v as usize]);
                    ((q[0] * q[0] + q[1] * q[1]).sqrt() - r).abs() < 0.01
                })
            })
            .collect();
        let wall_src = submesh(&block, &wall_ids);
        let tagged: Vec<u32> = match_source_faces(&part, &wall_src, tol)
            .iter()
            .enumerate()
            .filter(|(_, h)| h.is_some())
            .map(|(t, _)| t as u32)
            .collect();
        let wall_out = submesh(&part, &tagged);
        let area_cad: f64 = (0..wall_src.triangles.len())
            .map(|t| wall_src.triangle_area(t))
            .sum();
        let area_out: f64 = (0..wall_out.triangles.len())
            .map(|t| wall_out.triangle_area(t))
            .sum();
        close(area_out, area_cad, 1e-4, "hole wall area");
        let wall_h = hausdorff_sampled(&wall_out, &wall_src, 0.2).unwrap();
        assert!(wall_h.max() <= CHORD, "{frame:?} hole deviation {wall_h:?}");

        // Hole deviation from the nominal cylinder, in the modelling frame.
        let mut worst: f64 = 0.0;
        for p in &wall_out.positions {
            let q = model(*p);
            worst = worst.max(((q[0] * q[0] + q[1] * q[1]).sqrt() - r).abs());
        }
        assert!(worst <= CHORD, "{frame:?} |r-nominal| = {worst}");

        // Bottom and -x faces: kept at full area (the bottom less the hole).
        let tagged: Vec<u32> = match_source_faces(&part, &faces, 1e-3)
            .iter()
            .enumerate()
            .filter(|(_, h)| h.is_some())
            .map(|(t, _)| t as u32)
            .collect();
        let out = submesh(&part, &tagged);
        let area: f64 = (0..out.triangles.len()).map(|t| out.triangle_area(t)).sum();
        let hole = check(&b.intersect(&block0, &hole_tool).unwrap()).volume / 10.0;
        close(area, 200.0 + (400.0 - hole), 1e-4, "bottom and side area");
        let h = hausdorff_sampled(&out, &faces, 2.0).unwrap();
        // One way only: the source's bottom spans the hole, the output does not.
        assert!(h.a_to_b <= 1e-3, "{frame:?} faces {h:?}");

        let overlap = overlap_volume(&b, &part, &keep).unwrap();
        assert!(overlap <= 1e-3, "{frame:?} overlap {overlap}");
        println!(
            "{frame:?}: tris={} vol={:.6} wall_dev={:.3e} |r-nom|={worst:.3e} overlap={overlap:.3e}",
            part.triangles.len(),
            part.signed_volume(),
            wall_h.max()
        );
    }
}

/// TO material that fills the hole's upper part and is cut back by a keep-out of
/// the hole's own radius. The re-cut wall runs on above the block, so its faces
/// are checked against the keep-out rather than the block's wall.
#[test]
fn t7_material_in_hole_is_cut_back() {
    let b = Boolmesh::default();
    let r = 3.2;
    for frame in FRAMES {
        let block0 = frame.apply(&box_mesh([-10.0, -10.0, 0.0], [10.0, 10.0, 10.0]).unwrap());
        let tool = frame.apply(&cylinder([0.0, 0.0, -1.0], [0.0, 0.0, 11.0], r, CHORD).unwrap());
        let block = b.subtract(&block0, &tool).unwrap();
        let sphere = frame.apply(&uv_sphere([4.0, 0.0, 12.0], 8.0, 128, 64).unwrap());
        let keep_model = cylinder([0.0, 0.0, -1.0], [0.0, 0.0, 40.0], r, CHORD).unwrap();
        let keep = frame.apply(&keep_model);
        let part = b
            .subtract(&b.union(&block, &sphere).unwrap(), &keep)
            .unwrap();
        welded_clean(&part, "part");
        let wall_ids: Vec<u32> = (0..keep.triangles.len() as u32)
            .filter(|&t| keep.tags[t as usize] == 0)
            .collect();
        let mut wall = submesh(&keep, &wall_ids);
        wall.flip();
        let tagged: Vec<u32> = match_source_faces(&part, &wall, 2e-3)
            .iter()
            .enumerate()
            .filter(|(_, h)| h.is_some())
            .map(|(t, _)| t as u32)
            .collect();
        let out = submesh(&part, &tagged);
        // Down to z = 0 it must be open at least over the block's whole height.
        let n = (0..wall.triangles.len())
            .map(|t| wall.triangle_area(t))
            .sum::<f64>()
            / 41.0;
        let area: f64 = (0..out.triangles.len()).map(|t| out.triangle_area(t)).sum();
        assert!(
            area >= 10.0 * n * (1.0 - 1e-4),
            "{frame:?} wall {area} vs {}",
            10.0 * n
        );
        let h = hausdorff_sampled(&out, &wall, 0.5).unwrap();
        assert!(h.a_to_b <= CHORD, "{frame:?} {h:?}");
        let overlap = overlap_volume(&b, &part, &keep).unwrap();
        assert!(overlap <= 1e-3, "{frame:?} overlap {overlap}");
    }
}

#[test]
fn obstacle_cap_coplanar_with_preserve_face() {
    let b = Boolmesh::default();
    let p0 = plate(&b);
    for frame in FRAMES {
        let solid = frame.apply(&p0.solid);
        let access =
            frame.apply(&cylinder([15.5, 5.0, 76.5], [15.5, 40.0, 76.5], 3.5, CHORD).unwrap());
        let overlap = b.intersect(&solid, &access).unwrap();
        assert!(
            overlap.triangles.is_empty(),
            "{frame:?} {:?}",
            check(&overlap)
        );
        let cut = b.subtract(&solid, &access).unwrap();
        unchanged(&cut, &p0, frame, "plate - access");
    }
}

#[test]
fn obstacle_inside_a_slightly_larger_hole() {
    let b = Boolmesh::default();
    let p0 = plate(&b);
    for frame in FRAMES {
        let solid = frame.apply(&p0.solid);
        let core =
            frame.apply(&cylinder([0.0, 0.0, 61.0], [0.0, 5.0, 61.0], 11.45, CHORD).unwrap());
        assert!(b.intersect(&solid, &core).unwrap().triangles.is_empty());
        let cut = b.subtract(&solid, &core).unwrap();
        unchanged(&cut, &p0, frame, "plate - core");
    }
}

#[test]
fn bodies_touching_along_a_plane() {
    let b = Boolmesh::default();
    let p0 = plate(&b);
    for frame in FRAMES {
        let solid = frame.apply(&p0.solid);
        // Larger than the plate: its face covers the plate's, and no plate-face
        // vertex meets a motor vertex.
        let motor = frame.apply(&box_mesh([-21.5, -40.0, 39.5], [21.5, 0.0, 82.5]).unwrap());
        let overlap = b.intersect(&solid, &motor).unwrap();
        assert!(
            overlap.triangles.is_empty(),
            "{frame:?} {:?}",
            check(&overlap)
        );
        let cut = b.subtract(&solid, &motor).unwrap();
        unchanged(&cut, &p0, frame, "plate - motor");
        // Connected through the shared plane. The bore stays open on +y.
        let joined = b.union(&solid, &motor).unwrap();
        welded_clean(&joined, "plate + motor");
        let expect = p0.volume + 43.0 * 40.0 * 43.0;
        let v = joined.signed_volume();
        // Union sinks `b` into `a` by the sub-micron yield, removing that skin
        // of the motor's face (2 x 3.9e-5 mm over 1849 mm2 = 0.15 mm3).
        let slack = if matches!(frame, Frame::Exact) {
            1e-9
        } else {
            0.3
        };
        assert!(
            (v - expect).abs() <= slack,
            "{frame:?} union volume {v} vs {expect}"
        );
    }
}

#[test]
fn flush_cut_from_inside_leaves_clean_plane() {
    let b = Boolmesh::default();
    let p0 = plate(&b);
    for frame in FRAMES {
        let blank = frame.apply(&box_mesh([-21.0, 0.0, 40.0], [21.0, 5.0, 82.0]).unwrap());
        // Both caps exactly on the blank's faces.
        let flush =
            frame.apply(&cylinder([0.0, 0.0, 61.0], [0.0, 5.0, 61.0], 11.5, CHORD).unwrap());
        let cut = b.subtract(&blank, &flush).unwrap();
        welded_clean(&cut, "flush cut");
        close(cut.signed_volume(), p0.volume, 1e-6, "flush volume");
        close(check(&cut).area, p0.area, 1e-6, "flush area");
    }
}

/// `((sphere ∩ design) ∪ preserve) − obstacles`, the real order, on the
/// reference part's plate, foot and obstacles.
fn reference_like(b: &Boolmesh, frame: Frame) -> (TriMesh, Vec<TriMesh>) {
    let a = |m: TriMesh| frame.apply(&m);
    let design = a(box_mesh([-30.0, 0.0, 0.0], [30.0, 40.0, 82.0]).unwrap());
    let to = a(uv_sphere([0.0, 18.0, 40.0], 42.0, 192, 96).unwrap());
    let mut plate = a(box_mesh([-21.0, 0.0, 40.0], [21.0, 5.0, 82.0]).unwrap());
    let shaft = [0.0, 61.0];
    let cyl_y = |x: f64, z: f64, y0: f64, y1: f64, d: f64| {
        cylinder([x, y0, z], [x, y1, z], d / 2.0, CHORD).unwrap()
    };
    plate = b
        .subtract(&plate, &a(cyl_y(shaft[0], shaft[1], -1.0, 6.0, 23.0)))
        .unwrap();
    let mut obstacles = vec![
        a(box_mesh([-21.5, -40.0, 39.5], [21.5, 0.0, 82.5]).unwrap()),
        a(cyl_y(shaft[0], shaft[1], 0.0, 5.0, 22.9)),
        a(cyl_y(shaft[0], shaft[1], 5.0, 30.0, 26.0)),
    ];
    for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let (x, z) = (15.5 * sx, 61.0 + 15.5 * sz);
        plate = b.subtract(&plate, &a(cyl_y(x, z, -1.0, 6.0, 3.4))).unwrap();
        obstacles.push(a(cyl_y(x, z, 0.0, 5.0, 3.3)));
        obstacles.push(a(cyl_y(x, z, 5.0, 40.0, 7.0)));
    }
    let mut foot = a(box_mesh([-30.0, 12.0, 0.0], [30.0, 32.0, 5.0]).unwrap());
    for x in [-20.0, 20.0] {
        let z_cyl = |z0: f64, z1: f64, d: f64| {
            cylinder([x, 22.0, z0], [x, 22.0, z1], d / 2.0, CHORD).unwrap()
        };
        foot = b.subtract(&foot, &a(z_cyl(-1.0, 6.0, 5.5))).unwrap();
        obstacles.push(a(z_cyl(0.0, 5.0, 5.4)));
        obstacles.push(a(z_cyl(5.0, 45.0, 11.0)));
    }
    obstacles.push(a(box_mesh([-60.0, 12.0, -20.0], [60.0, 32.0, 0.0]).unwrap()));

    let trimmed = b.intersect(&design, &to).unwrap();
    let preserve = union_all(b, &[&plate, &foot]).unwrap();
    let joined = b.union(&preserve, &trimmed).unwrap();
    let refs: Vec<&TriMesh> = obstacles.iter().collect();
    (subtract_all(b, &joined, &refs).unwrap(), obstacles)
}

#[test]
fn reference_part_order_of_operations() {
    let b = Boolmesh::default();
    let (exact, _) = reference_like(&b, Frame::Exact);
    let base = exact.signed_volume();
    for frame in FRAMES {
        let start = std::time::Instant::now();
        let (part, obstacles) = reference_like(&b, frame);
        let elapsed = start.elapsed();
        let c = check(&part);
        // The obstacles leave the sphere's rim in pieces: only fragments may
        // differ. Count the components honestly and require closure.
        let mut w = part.clone();
        w.weld_exact();
        let cw = check(&w);
        assert_eq!(
            cw.boundary_edges + cw.nonmanifold_edges + cw.misoriented_edges,
            0,
            "{frame:?} {cw:?}"
        );
        close(
            c.volume,
            base,
            1e-4,
            "reference volume against the exact frame",
        );
        let mut worst: f64 = 0.0;
        for o in &obstacles {
            worst = worst.max(overlap_volume(&b, &part, o).unwrap());
        }
        assert!(worst <= 1e-3, "{frame:?} obstacle overlap {worst}");
        let parts = gendesign_meshops::surface::split_components(&part);
        let vols: Vec<f64> = parts.iter().map(TriMesh::signed_volume).collect();
        println!(
            "{frame:?}: tris={} comps={} vol={:.5} worst_overlap={worst:.2e} in {elapsed:.2?} components {vols:?}",
            c.triangles, c.components, c.volume
        );
    }
}

#[test]
fn result_is_bit_identical_across_runs_and_threads() {
    let run = |frame: Frame| {
        let b = Boolmesh::default();
        reference_like(&b, frame).0
    };
    for frame in [FRAMES[0], FRAMES[4], FRAMES[7]] {
        let first = run(frame);
        // std's HashMap draws fresh seeds in every thread and every map.
        for _ in 0..5 {
            let other = std::thread::spawn(move || run(frame)).join().unwrap();
            assert_eq!(first, other, "{frame:?}");
        }
    }
}

#[test]
fn input_vertices_survive_bit_exact() {
    let b = Boolmesh::default();
    let block = box_mesh([-10.1, -10.3, 0.7], [10.9, 10.7, 10.1]).unwrap();
    let hole = cylinder([0.1, 0.2, -1.3], [0.1, 0.2, 11.7], 3.2, CHORD).unwrap();
    let cut = b.subtract(&block, &hole).unwrap();
    let kept = block
        .positions
        .iter()
        .filter(|p| cut.positions.contains(p))
        .count();
    assert_eq!(kept, block.positions.len());

    // A sphere vertex that stays outside the block is carried through untouched,
    // and every new vertex lies on the block's planes to round-off.
    let sphere = uv_sphere([0.0, 0.0, 8.0], 7.7, 64, 32).unwrap();
    let joined = b.union(&block, &sphere).unwrap();
    let inside = |p: &[f64; 3]| {
        p[0] > -10.1 && p[0] < 10.9 && p[1] > -10.3 && p[1] < 10.7 && p[2] > 0.7 && p[2] < 10.1
    };
    let outer: Vec<_> = sphere.positions.iter().filter(|p| !inside(p)).collect();
    assert!(!outer.is_empty());
    let carried = outer
        .iter()
        .filter(|p| joined.positions.contains(p))
        .count();
    assert_eq!(carried, outer.len());
    let fresh: Vec<_> = joined
        .positions
        .iter()
        .filter(|p| !sphere.positions.contains(p) && !block.positions.contains(p))
        .collect();
    assert!(!fresh.is_empty());
    let mut off = 0.0f64;
    for p in &fresh {
        let d = [
            (p[0] + 10.1).abs(),
            (p[0] - 10.9).abs(),
            (p[1] + 10.3).abs(),
            (p[1] - 10.7).abs(),
            (p[2] - 0.7).abs(),
            (p[2] - 10.1).abs(),
        ]
        .into_iter()
        .fold(f64::INFINITY, f64::min);
        off = off.max(d);
    }
    println!(
        "kept {kept}/{} block, {carried}/{} outer sphere; {} new, worst off-plane {off:.2e}",
        block.positions.len(),
        outer.len(),
        fresh.len()
    );
    assert!(off < 1e-12, "{off}");
}

#[test]
fn stl_and_3mf_round_trip_after_cleanup() {
    let b = Boolmesh::default();
    for frame in [FRAMES[0], FRAMES[4], FRAMES[6]] {
        let (part, _) = reference_like(&b, frame);
        // Largest component, as the pipeline would keep.
        let keep = gendesign_meshops::surface::split_components(&part)
            .into_iter()
            .max_by(|x, y| x.signed_volume().total_cmp(&y.signed_volume()))
            .unwrap();
        let before_tris = keep.triangles.len();
        let (clean, report) = float32_safe(&keep, 1e-5, 1e-5).unwrap();

        let mut bytes = vec![];
        stl::write_binary(&clean, "part", &mut bytes).unwrap();
        let mut back = stl::read_any(&bytes).unwrap();
        back.weld_exact();
        let c = check(&back);
        println!("{frame:?}: {before_tris} tris, {report:?}, STL readback {c:?}");
        assert!(c.watertight, "{frame:?} STL readback {c:?}");
        assert_eq!(c.components, 1);
        let mut w = back.clone();
        let wr = weld_tolerance(&mut w, default_tolerance(&back)).unwrap();
        println!("  tolerance weld of readback: {wr:?}");

        let file = threemf::write(&clean, "part").unwrap();
        let inspection = inspect_3mf(&file, 1, 1e-9).unwrap();
        close(
            inspection.signed_volume_m3 * 1e9,
            clean.signed_volume(),
            1e-9,
            "3MF volume",
        );
        assert_eq!(inspection.triangles.len(), clean.triangles.len());
    }
}

/// Size and time for the record: `cargo test --release -- --ignored --nocapture`.
#[test]
#[ignore]
fn timing_large_input() {
    let b = Boolmesh::default();
    let plate = box_mesh([-21.0, 0.0, 40.0], [21.0, 5.0, 82.0]).unwrap();
    for (nu, nv) in [(512, 256), (1024, 512)] {
        let sphere = uv_sphere([0.0, 18.0, 40.0], 42.0, nu, nv).unwrap();
        let t = std::time::Instant::now();
        let u = b.union(&plate, &sphere).unwrap();
        println!(
            "union input {} tris -> {} in {:.2?}",
            sphere.triangles.len(),
            u.triangles.len(),
            t.elapsed()
        );
    }
}
