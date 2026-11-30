use super::OrthotropicElastic;
use super::fem::*;

fn material() -> OrthotropicElastic {
    let e = 2.0e9;
    let n = 0.25;
    OrthotropicElastic {
        young_moduli_pa: [e; 3],
        shear_moduli_pa: [e / (2.0 * (1.0 + n)); 3],
        poisson_ratios: [n; 3],
        material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
    }
}
fn mesh(nx: usize, ny: usize, nz: usize) -> HexMesh {
    let mut nodes = Vec::new();
    for k in 0..=nz {
        for j in 0..=ny {
            for i in 0..=nx {
                nodes.push([
                    i as f64 / nx as f64,
                    j as f64 / ny as f64,
                    k as f64 / nz as f64,
                ]);
            }
        }
    }
    let index = |i: usize, j: usize, k: usize| k * (ny + 1) * (nx + 1) + j * (nx + 1) + i;
    let mut cells = Vec::new();
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                cells.push([
                    index(i, j, k),
                    index(i + 1, j, k),
                    index(i + 1, j + 1, k),
                    index(i, j + 1, k),
                    index(i, j, k + 1),
                    index(i + 1, j, k + 1),
                    index(i + 1, j + 1, k + 1),
                    index(i, j + 1, k + 1),
                ]);
            }
        }
    }
    HexMesh {
        nodes_m: nodes,
        cells,
    }
}
fn case(mesh: HexMesh) -> ElasticCase {
    ElasticCase {
        mesh,
        material: material(),
        constraints: vec![],
        forces: vec![],
    }
}
fn near(a: f64, b: f64, absolute: f64) {
    assert!((a - b).abs() <= absolute + 1e-8 * b.abs(), "{a} != {b}");
}

#[test]
fn solver_refuses_distinct_exactly_coincident_nodes_in_both_paths() {
    let mut m = mesh(2, 1, 1);
    // Both nodes are referenced by cells; signed zero must compare equal.
    m.nodes_m[2] = m.nodes_m[0].map(|v| if v == 0.0 { -0.0 } else { v });
    let input = case(m);
    assert_eq!(solve(&input).unwrap_err(), "MESH_COINCIDENT_NODES");
    assert_eq!(solve_block(&input).unwrap_err(), "MESH_COINCIDENT_NODES");
}

#[test]
fn solver_refuses_face_connected_mesh_with_pinched_boundary() {
    // Removing diagonally adjacent cells leaves a face-connected volume with
    // two exterior surface fans meeting along an edge.
    let mut m = mesh(3, 3, 1);
    m.cells = m
        .cells
        .into_iter()
        .enumerate()
        .filter_map(|(i, c)| (i != 0 && i != 4).then_some(c))
        .collect();
    let mut used = vec![false; m.nodes_m.len()];
    for cell in &m.cells {
        for &node in cell {
            used[node] = true;
        }
    }
    let mut remap = vec![0; used.len()];
    let mut nodes = Vec::new();
    for (i, &present) in used.iter().enumerate() {
        if present {
            remap[i] = nodes.len();
            nodes.push(m.nodes_m[i]);
        }
    }
    for cell in &mut m.cells {
        for node in cell {
            *node = remap[*node];
        }
    }
    m.nodes_m = nodes;
    let report = crate::mesh_topology::inspect(&m).unwrap();
    assert_eq!(report.face_connected_components, 1);
    assert!(report.exterior_edges_with_incidence_not_two > 0);
    let mut c = case(m);
    for n in 0..c.mesh.nodes_m.len() {
        for axis in 0..3 {
            c.constraints.push(Constraint {
                node: n,
                axis,
                displacement_m: 0.0,
            });
        }
    }
    assert_eq!(solve(&c).unwrap_err(), "MESH_TOPOLOGY_INVALID");
    assert_eq!(solve_block(&c).unwrap_err(), "MESH_TOPOLOGY_INVALID");
}
#[test]
fn analytic_bar_traction_displacement_reactions_and_energy() {
    let mut c = case(mesh(2, 2, 2));
    for (n, p) in c.mesh.nodes_m.iter().enumerate() {
        for (axis, coordinate) in p.iter().enumerate() {
            if *coordinate == 0.0 {
                c.constraints.push(Constraint {
                    node: n,
                    axis,
                    displacement_m: 0.0,
                });
            }
        }
        if p[0] == 1.0 {
            let weight = if p[1] == 0.5 { 2.0 } else { 1.0 } * if p[2] == 0.5 { 2.0 } else { 1.0 };
            c.forces.push(NodalForce {
                node: n,
                force_n: [1000.0 * weight / 16.0, 0.0, 0.0],
            });
        }
    }
    let s = solve(&c).unwrap();
    let strain = 1000.0 / 2e9;
    for (node, p) in c.mesh.nodes_m.iter().enumerate() {
        near(s.displacement_m[node][0], strain * p[0], 1e-15);
        near(s.displacement_m[node][1], -0.25 * strain * p[1], 1e-15);
        near(s.displacement_m[node][2], -0.25 * strain * p[2], 1e-15);
    }
    for field in &s.fields {
        near(field.stress_pa[0], 1000., 1e-6);
        for i in 1..6 {
            near(field.stress_pa[i], 0., 1e-6);
        }
    }
    near(s.reactions_n.iter().map(|r| r[0]).sum(), -1000., 1e-6);
    near(s.strain_energy_j, 0.5 * 1000.0 * strain, 1e-12);
    near(s.applied_work_j, 2.0 * s.strain_energy_j, 1e-12);
    near(s.constraint_work_j, 0.0, 1e-12);
    near(s.energy_balance_error_j, 0.0, 1e-12);
    assert!(s.free_relative_residual < 1e-8);
}
#[test]
fn hex_element_response_is_stable_under_translation() {
    let mut c = case(mesh(1, 1, 1));
    for point in &mut c.mesh.nodes_m {
        for x in point {
            *x *= 0.001;
        }
    }
    for (n, p) in c.mesh.nodes_m.iter().enumerate() {
        for (axis, coordinate) in p.iter().enumerate() {
            if *coordinate == 0. {
                c.constraints.push(Constraint {
                    node: n,
                    axis,
                    displacement_m: 0.,
                });
            }
        }
        if p[0] == 0.001 {
            c.forces.push(NodalForce {
                node: n,
                force_n: [250., 0., 0.],
            });
        }
    }
    for point in &mut c.mesh.nodes_m {
        for x in point {
            *x += 999_000.;
        }
    }
    let mut centered = c.clone();
    for point in &mut centered.mesh.nodes_m {
        for x in point {
            *x -= 999_000.;
        }
    }
    let reference = solve_block(&centered).unwrap();
    let translated = solve_block(&c).unwrap();
    for (a, b) in translated
        .displacement_m
        .iter()
        .zip(&reference.displacement_m)
    {
        for (x, y) in a.iter().zip(b) {
            near(*x, *y, 1e-13);
        }
    }
    for (a, b) in translated.fields.iter().zip(&reference.fields) {
        for (x, y) in a.stress_pa.iter().zip(b.stress_pa) {
            near(*x, y, 100.);
        }
    }
    let reference_scalar = solve(&centered).unwrap();
    let translated_scalar = solve(&c).unwrap();
    for (a, b) in translated_scalar
        .displacement_m
        .iter()
        .zip(&reference_scalar.displacement_m)
    {
        for (x, y) in a.iter().zip(b) {
            near(*x, *y, 1e-13);
        }
    }
}
#[test]
fn constant_strain_patch_and_shear_energy() {
    let mut c = case(mesh(1, 1, 1));
    let gamma = 0.002;
    for (n, p) in c.mesh.nodes_m.iter().enumerate() {
        let u = [gamma * p[1], 0., 0.];
        for (axis, v) in u.iter().enumerate() {
            c.constraints.push(Constraint {
                node: n,
                axis,
                displacement_m: *v,
            });
        }
    }
    let s = solve(&c).unwrap();
    for field in &s.fields {
        near(field.strain[3], gamma, 1e-14);
        near(field.stress_pa[3], 0.8e9 * gamma, 1e-6);
        for i in [0, 1, 2, 4, 5] {
            near(field.strain[i], 0., 1e-14);
        }
    }
    near(s.strain_energy_j, 0.5 * 0.8e9 * gamma * gamma, 1e-8);
    near(s.applied_work_j, 0.0, 1e-12);
    near(s.constraint_work_j, 2.0 * s.strain_energy_j, 1e-8);
    near(s.energy_balance_error_j, 0.0, 1e-8);
    let block = solve_block(&c).unwrap();
    near(block.constraint_work_j, 2.0 * block.strain_energy_j, 1e-8);
    near(block.energy_balance_error_j, 0.0, 1e-8);
}
#[test]
fn rigid_mode_invalid_jacobian_duplicate_and_nonfinite_are_refused() {
    let mut c = case(mesh(1, 1, 1));
    assert!(solve(&c).unwrap_err().contains("RIGID_MODE"));
    for n in 0..8 {
        for axis in 0..3 {
            c.constraints.push(Constraint {
                node: n,
                axis,
                displacement_m: 0.0,
            });
        }
    }
    c.constraints.push(c.constraints[0].clone());
    assert!(solve(&c).unwrap_err().contains("DUPLICATE"));
    c.constraints.pop();
    c.mesh.cells[0].swap(1, 3);
    assert!(solve(&c).unwrap_err().contains("JACOBIAN"));
    c = case(mesh(1, 1, 1));
    c.mesh.nodes_m[0][0] = f64::NAN;
    assert!(solve(&c).unwrap_err().contains("COORDINATE"));
}
#[test]
fn cancelling_nodal_loads_preserve_small_reaction_in_both_element_paths() {
    use super::tetra::{TetraCase, TetraMesh};
    let constraints = |count| {
        (0..count)
            .flat_map(|node| {
                (0..3).map(move |axis| Constraint {
                    node,
                    axis,
                    displacement_m: 0.0,
                })
            })
            .collect::<Vec<_>>()
    };
    let loads = [1e12, 1e-5, -1e12]
        .into_iter()
        .map(|x| NodalForce {
            node: 0,
            force_n: [x, 0., 0.],
        })
        .collect::<Vec<_>>();
    let mut hex = case(mesh(1, 1, 1));
    hex.constraints = constraints(hex.mesh.nodes_m.len());
    hex.forces = loads.clone();
    for result in [solve(&hex).unwrap(), solve_block(&hex).unwrap()] {
        assert!((result.reactions_n[0][0] + 1e-5).abs() < 1e-18);
        assert!(result.force_imbalance_n[0].abs() < 1e-18);
    }
    let tetra = TetraCase {
        mesh: TetraMesh {
            nodes_m: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            cells: vec![[0, 1, 2, 3]],
        },
        material: material(),
        constraints: constraints(4),
        forces: loads,
    };
    let result = super::tetra::solve(&tetra).unwrap();
    assert!((result.reactions_n[0][0] + 1e-5).abs() < 1e-18);
    assert!(result.force_imbalance_n[0].abs() < 1e-18);
}
#[test]
fn tiny_nonzero_load_does_not_succeed_as_zero_response() {
    use super::tetra::{TetraCase, TetraMesh};
    let mut h = case(mesh(1, 1, 1));
    for (node, p) in h.mesh.nodes_m.iter().enumerate() {
        if p[0] == 0.0 {
            for axis in 0..3 {
                h.constraints.push(Constraint {
                    node,
                    axis,
                    displacement_m: 0.0,
                });
            }
        }
    }
    h.forces.push(NodalForce {
        node: 1,
        force_n: [1e-200, 0., 0.],
    });
    for result in [solve(&h), solve_block(&h)] {
        match result {
            Ok(s) => assert!(s.displacement_m.iter().flatten().any(|x| *x != 0.0)),
            Err(e) => assert!(e.starts_with("SOLVE_")),
        }
    }
    let t = TetraCase {
        mesh: TetraMesh {
            nodes_m: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            cells: vec![[0, 1, 2, 3]],
        },
        material: material(),
        constraints: (0..3)
            .flat_map(|node| {
                (0..3).map(move |axis| Constraint {
                    node,
                    axis,
                    displacement_m: 0.0,
                })
            })
            .collect(),
        forces: vec![NodalForce {
            node: 3,
            force_n: [1e-200, 0., 0.],
        }],
    };
    match super::tetra::solve(&t) {
        Ok(s) => assert!(s.displacement_m.iter().flatten().any(|x| *x != 0.0)),
        Err(e) => assert!(e.starts_with("SOLVE_")),
    }
}
#[test]
fn affine_orthotropic_rotated_patch() {
    let mut c = case(mesh(1, 1, 1));
    c.material = OrthotropicElastic {
        young_moduli_pa: [10e9, 5e9, 3e9],
        shear_moduli_pa: [2e9, 1.2e9, 1.5e9],
        poisson_ratios: [0.2, 0.15, 0.1],
        material_to_part: [[0., -1., 0.], [1., 0., 0.], [0., 0., 1.]],
    };
    let target = [0.0001, -0.0002, 0.00005, 0.0003, 0.0001, -0.0001];
    for (n, p) in c.mesh.nodes_m.iter().enumerate() {
        let u = [
            target[0] * p[0] + 0.5 * target[3] * p[1] + 0.5 * target[5] * p[2],
            0.5 * target[3] * p[0] + target[1] * p[1] + 0.5 * target[4] * p[2],
            0.5 * target[5] * p[0] + 0.5 * target[4] * p[1] + target[2] * p[2],
        ];
        for (axis, v) in u.iter().enumerate() {
            c.constraints.push(Constraint {
                node: n,
                axis,
                displacement_m: *v,
            });
        }
    }
    let s = solve(&c).unwrap();
    let stiffness = c.material.part_stiffness().unwrap();
    for field in &s.fields {
        for i in 0..6 {
            near(field.strain[i], target[i], 1e-15);
            near(
                field.stress_pa[i],
                (0..6).map(|j| stiffness[i][j] * target[j]).sum(),
                1e-6,
            );
        }
    }
    let net: [f64; 3] = std::array::from_fn(|i| s.reactions_n.iter().map(|v| v[i]).sum());
    for v in net {
        near(v, 0., 1e-6);
    }
}
#[test]
fn surface_force_and_moment_match_analytic_patch() {
    use super::surface::{SurfaceLoad, integrate};
    let m = mesh(2, 2, 2);
    // y=1, subdivided into four exterior faces. x,z coordinates go from 0 to 1.
    let stride = 3;
    let slab = 9;
    let n = |i: usize, k: usize| k * slab + 2 * stride + i;
    let faces = vec![
        [n(0, 0), n(1, 0), n(1, 1), n(0, 1)],
        [n(1, 0), n(2, 0), n(2, 1), n(1, 1)],
        [n(0, 1), n(1, 1), n(1, 2), n(0, 2)],
        [n(1, 1), n(2, 1), n(2, 2), n(1, 2)],
    ];
    let load = SurfaceLoad {
        faces: faces.clone(),
        resultant_n: [10., 20., 30.],
        moment_origin_m: [0., 0., 0.],
    };
    let r = integrate(&m, &load).unwrap();
    near(r.area_m2, 1., 1e-12);
    near(r.centroid_m[0], 0.5, 1e-12);
    near(r.centroid_m[1], 1., 1e-12);
    near(r.centroid_m[2], 0.5, 1e-12);
    for (a, b) in r.total_force_n.iter().zip([10., 20., 30.]) {
        near(*a, b, 1e-12);
    }
    for (a, b) in r.total_moment_nm.iter().zip([20., -10., 0.]) {
        near(*a, b, 1e-12);
    }
    let mut duplicate = load.clone();
    duplicate.faces.push(faces[0]);
    assert!(integrate(&m, &duplicate).unwrap_err().contains("DUPLICATE"));
    let mut bad = load.clone();
    bad.faces[0].swap(1, 2);
    assert!(integrate(&m, &bad).unwrap_err().contains("ORDER"));
    let mut interior = load;
    interior.faces = vec![[
        n(0, 1) - slab,
        n(1, 1) - slab,
        n(1, 1) - slab + stride,
        n(0, 1) - slab + stride,
    ]];
    assert!(integrate(&m, &interior).is_err());
}
#[test]
fn uniform_surface_transfer_is_stable_under_translation() {
    use super::surface::{SurfaceLoad, integrate};
    let mut m = mesh(1, 1, 1);
    let face = m.cells[0].map(|i| i);
    let mut load = SurfaceLoad {
        faces: vec![[face[4], face[5], face[6], face[7]]],
        resultant_n: [0., -10., 0.],
        moment_origin_m: [0.; 3],
    };
    let reference = integrate(&m, &load).unwrap();
    let shift = [1_000_000_000_000., -1_000_000_000_000., 1_000_000_000_000.];
    for node in &mut m.nodes_m {
        for (x, delta) in node.iter_mut().zip(shift) {
            *x += delta;
        }
    }
    load.moment_origin_m = shift;
    let translated = integrate(&m, &load).unwrap();
    near(translated.area_m2, reference.area_m2, 1e-10);
    for (a, b) in translated
        .total_moment_nm
        .iter()
        .zip(reference.total_moment_nm)
    {
        near(*a, b, 1e-9);
    }
    for (a, b) in translated.forces.iter().zip(&reference.forces) {
        for (x, y) in a.force_n.iter().zip(b.force_n) {
            near(*x, y, 1e-9);
        }
    }
}
#[test]
fn profile_uses_card_and_refuses_unverified_or_incompatible_data() {
    use super::profile::{AnalysisProfile, CalibrationProvenance};
    use sha2::{Digest, Sha256};
    let hash = |v: &[u8]| format!("{:x}", Sha256::digest(v));
    let process = br#"{"printer":"fixture"}"#;
    let raw = b"recorded measurement bytes";
    let mut p = AnalysisProfile {
        schema_version: 1,
        material_card: serde_json::json!({"schema_version":1,"designation":"synthetic verification card","family":"other","sources":[{"id":"test"}],"properties":[{"data":{"kind":"elasticity","model":{"symmetry":"isotropic","young_modulus_pa":2e9,"poisson_ratio":0.25}},"source_id":"test"}]}),
        material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        process_sha256: hash(process),
        calibration: None,
    };
    let result = p.assess(process, None, 293., 60.).unwrap();
    assert_eq!(result.calibration_applicability, "provisional");
    assert_eq!(result.material.shear_moduli_pa[0], 0.8e9);
    assert!(
        result
            .reasons
            .contains(&"isotropic_symmetry_assumed".to_string())
    );
    assert!(
        result
            .reasons
            .contains(&"shear_modulus_derived_from_young_and_poisson".to_string())
    );
    assert!(p.assess(b"different", None, 293., 60.).is_err());
    p.calibration = Some(CalibrationProvenance {
        process_sha256: hash(process),
        raw_sha256: hash(raw),
        temperature_min_k: 290.,
        temperature_max_k: 300.,
        max_load_duration_s: 100.,
        inferred_constants: vec!["G12".into()],
        review_id: Some("review-001".into()),
    });
    let result = p.assess(process, Some(raw), 293., 60.).unwrap();
    assert_eq!(result.calibration_applicability, "provisional");
    assert!(result.reasons.contains(&"constants_inferred".to_string()));
    assert!(
        result
            .reasons
            .contains(&"raw_measurement_provenance_not_verified".to_string())
    );
    for labels in [
        vec!["   ".to_string()],
        vec!["G12\n".to_string()],
        vec![" G12".to_string()],
        vec!["G12".to_string(), "G12".to_string()],
    ] {
        p.calibration.as_mut().unwrap().inferred_constants = labels;
        assert_eq!(
            p.assess(process, Some(raw), 293., 60.).unwrap_err(),
            "CALIBRATION_RECORD_INVALID"
        );
    }
    p.calibration.as_mut().unwrap().inferred_constants.clear();
    p.material_card["properties"][0]["conditions"] =
        serde_json::json!({"temperature_k":293.0,"state":"as_printed"});
    let hash_only = p.assess(process, Some(raw), 293., 60.).unwrap();
    assert_eq!(hash_only.calibration_applicability, "provisional");
    assert!(
        hash_only
            .reasons
            .contains(&"raw_measurement_provenance_not_verified".to_string())
    );
    assert!(
        hash_only
            .reasons
            .contains(&"shear_modulus_derived_from_young_and_poisson".to_string())
    );
    p.material_card["family"] = serde_json::Value::Null;
    p.material_card["properties"][0]["conditions"]["temperature_k"] = serde_json::json!(-1.0);
    let incomplete = p.assess(process, Some(raw), 293., 60.).unwrap();
    assert!(
        incomplete
            .reasons
            .contains(&"material_family_unknown".to_string())
    );
    assert!(
        incomplete
            .reasons
            .contains(&"material_test_temperature_unknown".to_string())
    );
    p.calibration.as_mut().unwrap().raw_sha256 = hash(b"");
    assert_eq!(
        p.assess(process, Some(b""), 293., 60.).unwrap_err(),
        "CALIBRATION_RAW_EMPTY"
    );
    p.calibration.as_mut().unwrap().raw_sha256 = hash(raw);
    assert!(
        p.assess(process, Some(b"corrupt"), 293., 60.)
            .unwrap_err()
            .contains("DIGEST")
    );
    let result = p.assess(process, None, 310., 60.).unwrap();
    assert_eq!(result.calibration_applicability, "outside_envelope");
    assert!(
        result
            .reasons
            .contains(&"raw_data_not_available".to_string())
    );
    p.material_card["properties"] = serde_json::json!([]);
    assert!(p.assess(process, None, 293., 60.).is_err());
}
fn surface_zip(broken: bool) -> Vec<u8> {
    surface_zip_with_build(broken, r#"<build><item objectid="2"/></build>"#)
}
#[test]
fn cuboid_explicit_nonuniform_planes_and_refusals() {
    let surface = surface_zip(false);
    let fractions = [
        vec![0., 0.1, 0.4, 1.],
        vec![0., 0.25, 1.],
        vec![0., 0.05, 0.2, 1.],
    ];
    let mesh = super::rectilinear::generate_cuboid_with_fractions(&surface, 2, &fractions).unwrap();
    assert_eq!(
        super::rectilinear::inspect(&mesh).unwrap().grid_cells,
        [3, 2, 3]
    );
    assert_eq!(mesh.nodes_m.len(), 48);
    assert_eq!(mesh.cells.len(), 18);
    assert_eq!(mesh.nodes_m[1][0], 0.001);
    assert_eq!(
        super::rectilinear::tagged_boundary(&mesh, &surface, 2, 0)
            .unwrap()
            .mesh_faces
            .len(),
        6
    );
    for bad in [
        vec![0., 0.5, 0.5, 1.],
        vec![0., 0.8, 0.4, 1.],
        vec![0., f64::NAN, 1.],
        vec![0.1, 1.],
        vec![0., 0.9],
        vec![0., 1.1, 1.],
    ] {
        let mut changed = fractions.clone();
        changed[0] = bad;
        assert!(super::rectilinear::generate_cuboid_with_fractions(&surface, 2, &changed).is_err());
    }
    assert!(super::rectilinear::generate_cuboid_with_fractions(&surface, 3, &fractions).is_err());
}
#[test]
fn rectilinear_mesh_matches_only_exact_cuboid_tessellation() {
    let surface = surface_zip(false);
    let generated = super::rectilinear::generate_cuboid(&surface, 2, [2, 3, 4]).unwrap();
    assert_eq!(generated.cells.len(), 24);
    assert_eq!(generated.nodes_m.len(), 60);
    assert_eq!(
        super::rectilinear::inspect(&generated).unwrap().grid_cells,
        [2, 3, 4]
    );
    assert_eq!(
        super::rectilinear::tagged_boundary(&generated, &surface, 2, 0)
            .unwrap()
            .mesh_faces
            .len(),
        6
    );
    assert!(super::rectilinear::generate_cuboid(&surface, 2, [0, 1, 1]).is_err());
    assert!(super::rectilinear::generate_cuboid(&surface, 2, [1000, 1000, 1000]).is_err());
    assert!(super::rectilinear::generate_cuboid(&surface_zip(true), 2, [1, 1, 1]).is_err());
    assert!(super::rectilinear::generate_cuboid(&surface, 3, [1, 1, 1]).is_err());
    let mut mesh = HexMesh {
        nodes_m: vec![
            [0., 0., 0.],
            [0.01, 0., 0.],
            [0.01, 0.01, 0.],
            [0., 0.01, 0.],
            [0., 0., 0.01],
            [0.01, 0., 0.01],
            [0.01, 0.01, 0.01],
            [0., 0.01, 0.01],
        ],
        cells: vec![[0, 1, 2, 3, 4, 5, 6, 7]],
    };
    let result = super::rectilinear::match_cuboid_surface(&mesh, &surface, 2).unwrap();
    assert!(!result.analysis_ready);
    assert_eq!(
        result.tessellation_partition,
        super::rectilinear::CUBOID_TESSELLATION_PARTITION
    );
    let bottom = super::rectilinear::tagged_boundary(&mesh, &surface, 2, 0).unwrap();
    assert_eq!(bottom.mesh_faces, vec![[0, 3, 2, 1]]);
    assert_eq!((bottom.axis, bottom.positive_side), (2, false));
    assert!(super::rectilinear::tagged_boundary(&mesh, &surface, 2, 999).is_err());
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&surface)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut archive.by_name("3D/3dmodel.model").unwrap(), &mut xml)
        .unwrap();
    let changed = xml.replacen("ft:face=\"0\"", "ft:face=\"1\"", 1);
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    writer
        .start_file("3D/3dmodel.model", zip::write::SimpleFileOptions::default())
        .unwrap();
    std::io::Write::write_all(&mut writer, changed.as_bytes()).unwrap();
    let mixed = writer.finish().unwrap().into_inner();
    assert!(super::rectilinear::tagged_boundary(&mesh, &mixed, 2, 0).is_err());
    assert!(super::rectilinear::tagged_boundary(&mesh, &mixed, 2, 1).is_err());
    assert_eq!(
        result.source_surface_sha256,
        gendesign_contracts::digest(&surface)
    );
    let mut refined_nodes = Vec::new();
    for z in [0., 0.01] {
        for y in [0., 0.01] {
            for x in [0., 0.005, 0.01] {
                refined_nodes.push([x, y, z]);
            }
        }
    }
    let refined = HexMesh {
        nodes_m: refined_nodes,
        cells: vec![[0, 1, 4, 3, 6, 7, 10, 9], [1, 2, 5, 4, 7, 8, 11, 10]],
    };
    assert_eq!(
        super::rectilinear::match_cuboid_surface(&refined, &surface, 2)
            .unwrap()
            .grid
            .grid_cells,
        [2, 1, 1]
    );
    let bottom = super::rectilinear::tagged_boundary(&refined, &surface, 2, 0).unwrap();
    assert_eq!(bottom.mesh_faces, vec![[0, 3, 4, 1], [1, 4, 5, 2]]);
    for p in &mut mesh.nodes_m {
        p[0] += 0.01;
    }
    assert!(super::rectilinear::match_cuboid_surface(&mesh, &surface, 2).is_err());
    assert!(super::rectilinear::match_cuboid_surface(&mesh, &surface_zip(true), 2).is_err());
    assert!(super::rectilinear::match_cuboid_surface(&mesh, &surface, 4).is_err());
}

#[test]
fn cuboid_partition_accepts_all_six_face_diagonals_and_refuses_reversed_triangle() {
    use std::io::{Cursor, Read, Write};
    let original = surface_zip(false);
    let mut archive = zip::ZipArchive::new(Cursor::new(&original)).unwrap();
    let mut template = String::new();
    archive
        .by_name("3D/3dmodel.model")
        .unwrap()
        .read_to_string(&mut template)
        .unwrap();
    let triangles = [
        [[0, 2, 1], [0, 3, 2]],
        [[4, 5, 6], [4, 6, 7]],
        [[0, 1, 5], [0, 5, 4]],
        [[1, 2, 6], [1, 6, 5]],
        [[2, 3, 7], [2, 7, 6]],
        [[3, 0, 4], [3, 4, 7]],
    ];
    let tag = |t: [usize; 3], face: usize| {
        format!(
            r#"<triangle v1="{}" v2="{}" v3="{}" ft:face="{}"/>"#,
            t[0], t[1], t[2], face
        )
    };
    let zip = |xml: &str| {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        w.start_file("3D/3dmodel.model", zip::write::SimpleFileOptions::default())
            .unwrap();
        w.write_all(xml.as_bytes()).unwrap();
        w.finish().unwrap().into_inner()
    };
    for choices in 0..64 {
        let mut xml = template.clone();
        for (face, pair) in triangles.iter().enumerate() {
            if choices & (1 << face) == 0 {
                continue;
            }
            let [t0, t1] = *pair;
            let quad = if t0[1] == t1[2] {
                [t0[0], t1[1], t0[1], t0[2]]
            } else {
                [t0[0], t0[1], t0[2], t1[2]]
            };
            let before = format!("{}{}", tag(t0, face), tag(t1, face));
            let after = format!(
                "{}{}",
                tag([quad[0], quad[1], quad[3]], face),
                tag([quad[1], quad[2], quad[3]], face)
            );
            assert!(xml.contains(&before));
            xml = xml.replacen(&before, &after, 1);
        }
        let surface = zip(&xml);
        let mesh = super::rectilinear::generate_cuboid(&surface, 2, [1, 1, 1]).unwrap();
        let matched = super::rectilinear::match_cuboid_surface(&mesh, &surface, 2).unwrap();
        assert_eq!(
            matched.tessellation_partition,
            super::rectilinear::CUBOID_TESSELLATION_PARTITION
        );
        assert!(!matched.analysis_ready);
    }
    let reversed = template.replacen(&tag([0, 2, 1], 0), &tag([0, 1, 2], 0), 1);
    assert!(super::rectilinear::generate_cuboid(&zip(&reversed), 2, [1, 1, 1]).is_err());
}
fn surface_zip_with_build(broken: bool, build: &str) -> Vec<u8> {
    surface_zip_offset(broken, build, 0)
}
fn surface_zip_offset(broken: bool, build: &str, offset_mm: i32) -> Vec<u8> {
    use std::io::{Cursor, Write};
    let mut model = String::from(
        r#"<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:ft="https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10"><resources><object id="2" ft:faces="6"><mesh><vertices>"#,
    );
    for p in [
        [0, 0, 0],
        [10, 0, 0],
        [10, 10, 0],
        [0, 10, 0],
        [0, 0, 10],
        [10, 0, 10],
        [10, 10, 10],
        [0, 10, 10],
    ] {
        model += &format!(
            r#"<vertex x="{}" y="{}" z="{}"/>"#,
            p[0] + offset_mm,
            p[1] + offset_mm,
            p[2] + offset_mm
        );
    }
    model += "</vertices><triangles>";
    let triangles = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    for (i, t) in triangles.iter().enumerate() {
        if broken && i == 0 {
            continue;
        }
        model += &format!(
            r#"<triangle v1="{}" v2="{}" v3="{}" ft:face="{}"/>"#,
            t[0],
            t[1],
            t[2],
            i / 2
        );
    }
    model += "</triangles></mesh></object></resources>";
    model += build;
    model += "</model>";
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("3D/3dmodel.model", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(model.as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}
#[test]
fn surface_volume_is_stable_under_large_translation() {
    let build = r#"<build><item objectid="2"/></build>"#;
    let s = super::geometry::inspect_3mf(&surface_zip_offset(false, build, 100_000_000), 2, 1e-9)
        .unwrap();
    assert!(
        (s.signed_volume_m3 - 1e-6).abs() < 1e-14,
        "{}",
        s.signed_volume_m3
    );
}
#[test]
fn surface_inspection_requires_one_untransformed_selected_build_item() {
    use super::geometry::inspect_3mf;
    for build in [
        "",
        r#"<build><item objectid="3"/></build>"#,
        r#"<build><item objectid="2"/><item objectid="2"/></build>"#,
    ] {
        assert_eq!(
            inspect_3mf(&surface_zip_with_build(false, build), 2, 1e-9).unwrap_err(),
            "SURFACE_BUILD_OBJECT_NOT_UNIQUE"
        );
    }
    let transformed = r#"<build><item objectid="2" transform="1 0 0 0 1 0 0 0 1 1 0 0"/></build>"#;
    assert_eq!(
        inspect_3mf(&surface_zip_with_build(false, transformed), 2, 1e-9).unwrap_err(),
        "SURFACE_BUILD_TRANSFORM_UNSUPPORTED"
    );
    let misplaced = r#"<resources><item objectid="2"/></resources>"#;
    assert_eq!(
        inspect_3mf(&surface_zip_with_build(false, misplaced), 2, 1e-9).unwrap_err(),
        "SURFACE_BUILD_ITEM_LOCATION_INVALID"
    );
}
#[test]
fn surface_inspection_rejects_ambiguous_xml_structure_and_namespace() {
    use std::io::{Cursor, Read, Write};
    let original = surface_zip(false);
    let mut archive = zip::ZipArchive::new(Cursor::new(original)).unwrap();
    let mut xml = String::new();
    archive
        .by_name("3D/3dmodel.model")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    for (old, new) in [
        ("<resources><object", "<object"),
        (
            "<mesh><vertices>",
            "<mesh><vertices xmlns:ft=\"urn:other\">",
        ),
        ("<mesh><vertices>", "<mesh><vertices xmlns=\"urn:other\">"),
        ("<mesh><vertices>", "<mesh><other><vertices>"),
        ("<mesh><vertices>", "<mesh><vertices></vertices><vertices>"),
        (
            "xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"",
            "xmlns=\"urn:wrong\"",
        ),
        ("<vertex x=", "<evil:vertex x="),
        ("</model>", ""),
        ("</model>", "</model><extra/>"),
    ] {
        assert!(xml.contains(old));
        let altered = xml.replacen(old, new, 1);
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("3D/3dmodel.model", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(altered.as_bytes()).unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        assert!(
            super::geometry::inspect_3mf(&bytes, 2, 1e-9).is_err(),
            "accepted mutation {old} -> {new}"
        );
    }
}
#[test]
fn surface_inspection_rejects_closed_shells_touching_at_one_vertex() {
    use std::collections::BTreeMap;
    use std::io::{Cursor, Write};
    let points = [
        [0, 0, 0],
        [10, 0, 0],
        [0, 10, 0],
        [0, 0, 10],
        [-10, 0, 0],
        [0, -10, 0],
        [0, 0, -10],
    ];
    let faces = [
        [0, 2, 1],
        [0, 1, 3],
        [0, 3, 2],
        [1, 2, 3],
        [0, 6, 4],
        [0, 4, 5],
        [0, 5, 6],
        [4, 6, 5],
    ];
    let mut incidence = BTreeMap::new();
    for face in faces {
        for (a, b) in [(face[0], face[1]), (face[1], face[2]), (face[2], face[0])] {
            let entry = incidence.entry((a.min(b), a.max(b))).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += if a < b { 1 } else { -1 };
        }
    }
    assert!(incidence.values().all(|entry| *entry == (2, 0)));
    let mut xml = String::from(
        r#"<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:ft="https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10"><resources><object id="2" ft:faces="1"><mesh><vertices>"#,
    );
    for p in points {
        xml += &format!(r#"<vertex x="{}" y="{}" z="{}"/>"#, p[0], p[1], p[2]);
    }
    xml += "</vertices><triangles>";
    for f in faces {
        xml += &format!(
            r#"<triangle v1="{}" v2="{}" v3="{}" ft:face="0"/>"#,
            f[0], f[1], f[2]
        );
    }
    xml += r#"</triangles></mesh></object></resources><build><item objectid="2"/></build></model>"#;
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("3D/3dmodel.model", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(xml.as_bytes()).unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    assert_eq!(
        super::geometry::inspect_3mf(&bytes, 2, 1e-9).unwrap_err(),
        "SURFACE_NONMANIFOLD_VERTEX"
    );
}
#[test]
fn surface_inspection_tracks_si_tags_and_refuses_open_mesh() {
    let closed = surface_zip(false);
    let s = super::geometry::inspect_3mf(&closed, 2, 1e-9).unwrap();
    near(s.signed_volume_m3, 1e-6, 1e-16);
    assert_eq!(s.triangles.len(), 12);
    assert_eq!(s.area_by_face_m2.len(), 6);
    for area in s.area_by_face_m2.values() {
        near(*area, 1e-4, 1e-16);
    }
    assert!(!s.self_intersections_checked);
    assert!(
        super::geometry::inspect_3mf(&surface_zip(true), 2, 1e-9)
            .unwrap_err()
            .contains("NONMANIFOLD")
    );
    assert!(super::geometry::inspect_3mf(&closed, 4, 1e-9).is_err());
}
#[test]
fn captured_planar_transfer_binds_source_hash_object_and_tag() {
    use super::planar_overlap::{CapturedPlanarRequest, integrate_captured_planar_overlap};
    use sha2::{Digest, Sha256};
    let bytes = surface_zip(false);
    let mut mesh = mesh(1, 1, 1);
    for point in &mut mesh.nodes_m {
        for x in point {
            *x *= 0.01;
        }
    }
    let c = mesh.cells[0];
    let mut request = CapturedPlanarRequest {
        expected_surface_sha256: format!("{:x}", Sha256::digest(&bytes)),
        source_object_id: 2,
        source_face_index: 0,
        surface_weld_tolerance_m: 1e-9,
        mesh_faces: vec![[c[0], c[3], c[2], c[1]]],
        plane_origin_m: [0.; 3],
        plane_u: [1., 0., 0.],
        plane_v: [0., 1., 0.],
        plane_tolerance_m: 1e-9,
        resultant_n: [0., 0., -10.],
        moment_origin_m: [0.; 3],
    };
    let result = integrate_captured_planar_overlap(&mesh, &bytes, &request).unwrap();
    assert_eq!(
        result.source_surface_sha256,
        request.expected_surface_sha256
    );
    assert_eq!(result.source_triangle_count, 2);
    assert!(!result.self_intersections_checked);
    near(result.transfer.transferred_force_n[2], -10., 1e-10);
    near(result.transfer.transferred_moment_nm[0], -0.05, 1e-12);
    request.expected_surface_sha256 = "0".repeat(64);
    assert!(
        integrate_captured_planar_overlap(&mesh, &bytes, &request)
            .unwrap_err()
            .contains("DIGEST")
    );
    request.expected_surface_sha256 = format!("{:x}", Sha256::digest(&bytes));
    request.source_object_id = 99;
    assert!(integrate_captured_planar_overlap(&mesh, &bytes, &request).is_err());
    request.source_object_id = 2;
    request.source_face_index = 99;
    assert!(
        integrate_captured_planar_overlap(&mesh, &bytes, &request)
            .unwrap_err()
            .contains("FACE_EMPTY")
    );
    request.source_face_index = 0;
    let broken = surface_zip(true);
    request.expected_surface_sha256 = format!("{:x}", Sha256::digest(&broken));
    assert!(
        integrate_captured_planar_overlap(&mesh, &broken, &request)
            .unwrap_err()
            .contains("NONMANIFOLD")
    );
}
#[test]
fn detailed_support_footprint_is_sorted_and_matches_summary() {
    use super::planar_overlap::{
        CapturedPlanarRequest, captured_planar_node_distances, captured_planar_node_footprint,
        integrate_captured_planar_overlap,
    };
    let bytes = surface_zip(false);
    let mut m = mesh(1, 1, 1);
    for point in &mut m.nodes_m {
        for x in point {
            *x *= 0.01;
        }
    }
    let cell = m.cells[0];
    let mut request = CapturedPlanarRequest {
        expected_surface_sha256: gendesign_contracts::digest(&bytes),
        source_object_id: 2,
        source_face_index: 0,
        surface_weld_tolerance_m: 1e-9,
        mesh_faces: vec![[cell[0], cell[3], cell[2], cell[1]]],
        plane_origin_m: [0.; 3],
        plane_u: [1., 0., 0.],
        plane_v: [0., 1., 0.],
        plane_tolerance_m: 1e-9,
        resultant_n: [1., 0., 0.],
        moment_origin_m: [0.; 3],
    };
    integrate_captured_planar_overlap(&m, &bytes, &request).unwrap();
    let detailed = captured_planar_node_distances(&m, &bytes, &request).unwrap();
    let summary = captured_planar_node_footprint(&m, &bytes, &request).unwrap();
    assert_eq!(detailed.summary.nodes_checked, 4);
    assert_eq!(detailed.summary.max_distance_m, 0.);
    assert_eq!(detailed.summary.worst_node, summary.worst_node);
    assert_eq!(
        detailed.nodes.iter().map(|v| v.node).collect::<Vec<_>>(),
        vec![0, 1, 2, 3]
    );
    assert!(detailed.nodes.iter().all(|v| v.distance_m == 0.));
    request.expected_surface_sha256 = "0".repeat(64);
    assert!(captured_planar_node_distances(&m, &bytes, &request).is_err());
}
#[test]
fn captured_transfer_refuses_disconnected_tag() {
    use super::planar_overlap::{
        CapturedPlanarRequest, captured_planar_node_footprint, integrate_captured_planar_overlap,
    };
    use sha2::{Digest, Sha256};
    use std::io::{Cursor, Read, Write};
    let mut archive = zip::ZipArchive::new(Cursor::new(surface_zip(false))).unwrap();
    let mut xml = String::new();
    archive
        .by_name("3D/3dmodel.model")
        .unwrap()
        .read_to_string(&mut xml)
        .unwrap();
    // The bottom and top faces share one tag but have no connecting tagged edge.
    let xml = xml.replace("ft:face=\"1\"", "ft:face=\"0\"");
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("3D/3dmodel.model", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(xml.as_bytes()).unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    let mut m = mesh(1, 1, 1);
    for point in &mut m.nodes_m {
        for x in point {
            *x *= 0.01;
        }
    }
    let cell = m.cells[0];
    let request = CapturedPlanarRequest {
        expected_surface_sha256: format!("{:x}", Sha256::digest(&bytes)),
        source_object_id: 2,
        source_face_index: 0,
        surface_weld_tolerance_m: 1e-9,
        mesh_faces: vec![[cell[0], cell[3], cell[2], cell[1]]],
        plane_origin_m: [0.; 3],
        plane_u: [1., 0., 0.],
        plane_v: [0., 1., 0.],
        plane_tolerance_m: 1e-9,
        resultant_n: [0., 0., -10.],
        moment_origin_m: [0.; 3],
    };
    assert_eq!(
        integrate_captured_planar_overlap(&m, &bytes, &request).unwrap_err(),
        "CAPTURED_FACE_DISCONNECTED"
    );
    assert_eq!(
        captured_planar_node_footprint(&m, &bytes, &request).unwrap_err(),
        "CAPTURED_FACE_DISCONNECTED"
    );
}
#[test]
fn captured_transfer_refuses_pinched_tag_boundary() {
    use super::planar_overlap::{
        CapturedPlanarRequest, captured_planar_node_footprint, integrate_captured_planar_overlap,
    };
    use sha2::{Digest, Sha256};
    use std::io::{Cursor, Read, Write};
    let mut archive = zip::ZipArchive::new(Cursor::new(surface_zip(false))).unwrap();
    let mut original = String::new();
    archive
        .by_name("3D/3dmodel.model")
        .unwrap()
        .read_to_string(&mut original)
        .unwrap();
    let mut parts = original.split("<triangle ");
    let mut xml = parts.next().unwrap().to_string();
    for (index, part) in parts.enumerate() {
        let tag = if [0, 2, 4, 5, 6].contains(&index) {
            0
        } else {
            1
        };
        xml.push_str("<triangle ");
        xml.push_str(&part.replacen(
            &format!("ft:face=\"{}\"", index / 2),
            &format!("ft:face=\"{tag}\""),
            1,
        ));
    }
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("3D/3dmodel.model", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(xml.as_bytes()).unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    let mut m = mesh(1, 1, 1);
    for point in &mut m.nodes_m {
        for x in point {
            *x *= 0.01;
        }
    }
    let cell = m.cells[0];
    let request = CapturedPlanarRequest {
        expected_surface_sha256: format!("{:x}", Sha256::digest(&bytes)),
        source_object_id: 2,
        source_face_index: 0,
        surface_weld_tolerance_m: 1e-9,
        mesh_faces: vec![[cell[0], cell[3], cell[2], cell[1]]],
        plane_origin_m: [0.; 3],
        plane_u: [1., 0., 0.],
        plane_v: [0., 1., 0.],
        plane_tolerance_m: 1e-9,
        resultant_n: [0., 0., -10.],
        moment_origin_m: [0.; 3],
    };
    assert_eq!(
        integrate_captured_planar_overlap(&m, &bytes, &request).unwrap_err(),
        "CAPTURED_FACE_PINCHED_VERTEX"
    );
    assert_eq!(
        captured_planar_node_footprint(&m, &bytes, &request).unwrap_err(),
        "CAPTURED_FACE_PINCHED_VERTEX"
    );
}
#[test]
fn region_plane_area_and_connectedness_are_checked() {
    use super::geometry::{inspect_3mf, inspect_planar_region};
    let s = inspect_3mf(&surface_zip(false), 2, 1e-9).unwrap();
    let r = inspect_planar_region(&s, 0, 1e-4, 1e-9, 1e-9).unwrap();
    near(r.area_m2, 1e-4, 1e-16);
    near(r.centroid_m[2], 0., 1e-16);
    near(r.normal[2], -1., 1e-12);
    assert!(r.max_plane_deviation_m < 1e-12);
    let mut pinched = s.clone();
    for (i, triangle) in pinched.triangles.iter_mut().enumerate() {
        triangle.face_index = if [0, 2, 4, 5, 6].contains(&i) { 0 } else { 1 };
    }
    assert_eq!(
        inspect_planar_region(&pinched, 0, 2.5e-4, 1e-9, 1.).unwrap_err(),
        "REGION_PINCHED_VERTEX"
    );
    assert!(
        inspect_planar_region(&s, 0, 2e-4, 0.01, 1e-9)
            .unwrap_err()
            .contains("AREA_MISMATCH")
    );
    assert!(
        inspect_planar_region(&s, 19, 1e-4, 0.01, 1e-9)
            .unwrap_err()
            .contains("EMPTY")
    );
    let mut distorted = s.clone();
    distorted.points_m[1][2] += 1e-3;
    assert!(
        inspect_planar_region(&distorted, 0, 1e-4, 0.1, 1e-6)
            .unwrap_err()
            .contains("NOT_PLANAR")
    );
}
#[test]
fn experimental_voxel_cube_recovers_volume_without_claiming_readiness() {
    let s = super::geometry::inspect_3mf(&surface_zip(false), 2, 1e-9).unwrap();
    let v = super::voxel::voxelize_experimental(&s, 0.0025).unwrap();
    assert_eq!(v.grid_dimensions, [4, 4, 4]);
    assert_eq!(v.mesh.cells.len(), 64);
    near(v.occupied_volume_m3, 1e-6, 1e-16);
    assert!(!v.analysis_ready);
    assert!(!v.self_intersections_checked);
    assert!(super::voxel::voxelize_experimental(&s, 0.0).is_err());
}
#[test]
fn indexed_voxel_matches_exhaustive_on_cube_and_is_unqualified() {
    let surface = super::geometry::inspect_3mf(&surface_zip(false), 2, 1e-9).unwrap();
    for spacing in [0.005, 0.0025, 0.002] {
        let reference = super::voxel::voxelize_experimental(&surface, spacing).unwrap();
        let (indexed, report) =
            super::voxel::voxelize_experimental_indexed(&surface, spacing).unwrap();
        assert_eq!(
            gendesign_contracts::canonical(&indexed).unwrap(),
            gendesign_contracts::canonical(&reference).unwrap()
        );
        assert!(
            !indexed.analysis_ready && !report.analysis_ready && !report.conservative_bound_proven
        );
        assert!(report.work <= report.work_limit && report.candidate_triangle_tests > 0);
    }
}
#[test]
fn indexed_explicit_grid_enforces_resolution_and_limits() {
    let surface = super::geometry::inspect_3mf(&surface_zip(false), 2, 1e-9).unwrap();
    let (automatic, _) = super::voxel::voxelize_experimental_indexed(&surface, 0.005).unwrap();
    let (same, _) =
        super::voxel::voxelize_experimental_indexed_with_dimensions(&surface, 0.005, [2, 2, 2])
            .unwrap();
    assert_eq!(
        gendesign_contracts::canonical(&automatic).unwrap(),
        gendesign_contracts::canonical(&same).unwrap()
    );
    let (refined, diagnostics) =
        super::voxel::voxelize_experimental_indexed_with_dimensions(&surface, 0.005, [3, 4, 5])
            .unwrap();
    assert_eq!(refined.grid_dimensions, [3, 4, 5]);
    assert_eq!(refined.mesh.cells.len(), 60);
    assert!(!diagnostics.conservative_bound_proven);
    for bad in [[0, 2, 2], [1, 2, 2], [201, 2, 2], [200, 200, 200]] {
        assert!(
            super::voxel::voxelize_experimental_indexed_with_dimensions(&surface, 0.005, bad)
                .is_err()
        );
    }
}
#[test]
fn indexed_voxel_larger_research_grid_remains_bounded_and_unqualified() {
    let surface = super::geometry::inspect_3mf(&surface_zip(false), 2, 1e-9).unwrap();
    let (mesh, diagnostics) =
        super::voxel::voxelize_experimental_indexed_with_dimensions(&surface, 0.001, [17, 17, 17])
            .unwrap();
    assert_eq!(mesh.mesh.cells.len(), 4913);
    assert_eq!(mesh.mesh.nodes_m.len(), 5832);
    assert!(!mesh.analysis_ready && !diagnostics.conservative_bound_proven);
    assert_eq!(
        super::voxel::voxelize_experimental(&surface, 0.00059).unwrap_err(),
        "VOXEL_CELL_LIMIT"
    );
    assert_eq!(
        super::voxel::voxelize_experimental_indexed_with_dimensions(&surface, 0.001, [23, 23, 23],)
            .unwrap_err(),
        "VOXEL_CELL_LIMIT"
    );
}
#[test]
fn indexed_ray_audit_reports_inside_and_surface_ambiguity() {
    let surface = super::geometry::inspect_3mf(&surface_zip(false), 2, 1e-9).unwrap();
    let result = super::voxel::audit_indexed_ray_points(
        &surface,
        &[[0.005, 0.005, 0.005], [0., 0.005, 0.005]],
    )
    .unwrap();
    assert_eq!(
        result["classifications"],
        serde_json::json!(["inside", "ambiguous"])
    );
    assert_eq!(result["missed_relevant_triangles"], 0);
    assert_eq!(result["ray_classification_mismatches"], 0);
    assert!(super::voxel::audit_indexed_ray_points(&surface, &[[f64::NAN, 0., 0.]]).is_err());
    assert!(super::voxel::audit_indexed_ray_points(&surface, &[[1., 0., 0.]]).is_err());
    assert!(super::voxel::audit_indexed_ray_points(&surface, &vec![[0.005; 3]; 513]).is_err());
}
#[test]
fn experimental_voxelization_refuses_excessive_ray_triangle_work() {
    let mut surface = super::geometry::inspect_3mf(&surface_zip(false), 2, 1e-9).unwrap();
    let original = surface.triangles.clone();
    for _ in 0..3 {
        surface.triangles.extend(original.iter().cloned());
    }
    // 50^3 centres x 48 triangles x 4 directions exceeds the work bound;
    // the existing grid and individual triangle limits do not catch this.
    assert_eq!(
        super::voxel::voxelize_experimental(&surface, 0.0002).unwrap_err(),
        "VOXEL_CLASSIFICATION_WORK_LIMIT"
    );
}
#[test]
fn experimental_voxel_transfer_preserves_cube_face_and_load() {
    use super::{
        geometry::{inspect_3mf, inspect_planar_region},
        surface::{SurfaceLoad, integrate},
        voxel::{map_planar_region_experimental, voxelize_experimental},
    };
    let s = inspect_3mf(&surface_zip(false), 2, 1e-9).unwrap();
    let p = inspect_planar_region(&s, 0, 1e-4, 1e-9, 1e-9).unwrap();
    let v = voxelize_experimental(&s, 0.0025).unwrap();
    let transfer = map_planar_region_experimental(&s, &p, &v, 1e-8).unwrap();
    assert_eq!(transfer.voxel_faces.len(), 16);
    near(transfer.transferred_area_m2, 1e-4, 1e-16);
    assert!(!transfer.analysis_ready);
    let f = integrate(
        &v.mesh,
        &SurfaceLoad {
            faces: transfer.voxel_faces,
            resultant_n: [0., 0., 10.],
            moment_origin_m: [0., 0., 0.],
        },
    )
    .unwrap();
    near(f.total_force_n[2], 10., 1e-10);
    near(f.total_moment_nm[0], 0.05, 1e-12);
    near(f.total_moment_nm[1], -0.05, 1e-12);
}

#[test]
fn experimental_voxel_transfer_refuses_malformed_inputs() {
    use super::{
        geometry::{inspect_3mf, inspect_planar_region},
        voxel::{map_planar_region_experimental, voxelize_experimental},
    };
    let surface = inspect_3mf(&surface_zip(false), 2, 1e-9).unwrap();
    let region = inspect_planar_region(&surface, 0, 1e-4, 1e-9, 1e-9).unwrap();
    let mesh = voxelize_experimental(&surface, 0.0025).unwrap();
    let round_trip = serde_json::from_slice(&serde_json::to_vec(&region).unwrap()).unwrap();
    assert!(map_planar_region_experimental(&surface, &round_trip, &mesh, 0.01).is_ok());
    let mut invalid = region.clone();
    invalid.area_m2 = f64::NAN;
    assert!(map_planar_region_experimental(&surface, &invalid, &mesh, 0.01).is_err());
    invalid = region.clone();
    invalid.area_m2 *= 1.01;
    assert_eq!(
        map_planar_region_experimental(&surface, &invalid, &mesh, 0.01).unwrap_err(),
        "TRANSFER_REGION_METADATA_MISMATCH"
    );
    invalid = region.clone();
    invalid.centroid_m[0] += 1e-5;
    assert_eq!(
        map_planar_region_experimental(&surface, &invalid, &mesh, 0.01).unwrap_err(),
        "TRANSFER_REGION_METADATA_MISMATCH"
    );
    invalid = region.clone();
    invalid.normal[0] = 0.1;
    assert!(map_planar_region_experimental(&surface, &invalid, &mesh, 0.01).is_err());
    invalid = region.clone();
    invalid.triangle_indices.push(invalid.triangle_indices[0]);
    assert!(map_planar_region_experimental(&surface, &invalid, &mesh, 0.01).is_err());
    invalid = region.clone();
    invalid.triangle_indices.pop();
    assert!(map_planar_region_experimental(&surface, &invalid, &mesh, 0.01).is_err());
    let mut malformed_surface = surface.clone();
    malformed_surface.triangles[region.triangle_indices[0]].vertices[0] = usize::MAX;
    assert!(map_planar_region_experimental(&malformed_surface, &region, &mesh, 0.01).is_err());
    let mut malformed_mesh = mesh.clone();
    malformed_mesh.mesh.cells[0][0] = usize::MAX;
    assert!(map_planar_region_experimental(&surface, &region, &malformed_mesh, 0.01).is_err());
}
#[test]
fn tetra_analytic_bar() {
    use super::tetra::{TetraCase, TetraMesh, solve};
    let h = mesh(1, 1, 1);
    let c = h.cells[0];
    let templates = [
        [0, 1, 2, 6],
        [0, 2, 3, 6],
        [0, 3, 7, 6],
        [0, 7, 4, 6],
        [0, 4, 5, 6],
        [0, 5, 1, 6],
    ];
    let tets = templates.map(|cell| cell.map(|i| c[i])).to_vec();
    let tm = TetraMesh {
        nodes_m: h.nodes_m,
        cells: tets,
    };
    let mut tc = TetraCase {
        mesh: tm,
        material: material(),
        constraints: vec![],
        forces: vec![],
    };
    for (n, p) in tc.mesh.nodes_m.iter().enumerate() {
        for (axis, x) in p.iter().enumerate() {
            if *x == 0.0 {
                tc.constraints.push(Constraint {
                    node: n,
                    axis,
                    displacement_m: 0.0,
                });
            }
        }
    }
    // Faces (1,2,6) and (1,6,5), using consistent corner node labels.
    for (index, w) in [(c[1], 2.0), (c[2], 1.0), (c[5], 1.0), (c[6], 2.0)] {
        tc.forces.push(NodalForce {
            node: index,
            force_n: [1000.0 * w / 6.0, 0., 0.],
        });
    }
    let solved = solve(&tc).unwrap();
    let e = 1000.0 / 2e9;
    for (i, p) in tc.mesh.nodes_m.iter().enumerate() {
        near(solved.displacement_m[i][0], e * p[0], 1e-15);
        near(solved.displacement_m[i][1], -0.25 * e * p[1], 1e-15);
        near(solved.displacement_m[i][2], -0.25 * e * p[2], 1e-15);
    }
    for f in &solved.fields {
        near(f.stress_pa[0], 1000., 1e-6);
        for i in 1..6 {
            near(f.stress_pa[i], 0., 1e-6);
        }
    }
    near(solved.reactions_n.iter().map(|r| r[0]).sum(), -1000., 1e-6);
    near(solved.applied_work_j, 2.0 * solved.strain_energy_j, 1e-12);
    tc.mesh.cells[0].swap(0, 1);
    assert!(solve(&tc).unwrap_err().contains("JACOBIAN"));
}
#[test]
fn tetra_rotated_orthotropic_affine_patch() {
    use super::tetra::{TetraCase, TetraMesh, solve};
    let h = mesh(1, 1, 1);
    let cell = h.cells[0];
    let templates = [
        [0, 1, 2, 6],
        [0, 2, 3, 6],
        [0, 3, 7, 6],
        [0, 7, 4, 6],
        [0, 4, 5, 6],
        [0, 5, 1, 6],
    ];
    let mut c = TetraCase {
        mesh: TetraMesh {
            nodes_m: h.nodes_m,
            cells: templates.map(|t| t.map(|i| cell[i])).to_vec(),
        },
        material: OrthotropicElastic {
            young_moduli_pa: [10e9, 5e9, 3e9],
            shear_moduli_pa: [2e9, 1.2e9, 1.5e9],
            poisson_ratios: [0.2, 0.15, 0.1],
            material_to_part: [[0.6, -0.8, 0.], [0.8, 0.6, 0.], [0., 0., 1.]],
        },
        constraints: vec![],
        forces: vec![],
    };
    let target = [0.0001, -0.0002, 0.00005, 0.0003, 0.0001, -0.0001];
    for (n, p) in c.mesh.nodes_m.iter().enumerate() {
        let u = [
            target[0] * p[0] + 0.5 * target[3] * p[1] + 0.5 * target[5] * p[2],
            0.5 * target[3] * p[0] + target[1] * p[1] + 0.5 * target[4] * p[2],
            0.5 * target[5] * p[0] + 0.5 * target[4] * p[1] + target[2] * p[2],
        ];
        for (axis, v) in u.iter().enumerate() {
            c.constraints.push(Constraint {
                node: n,
                axis,
                displacement_m: *v,
            });
        }
    }
    c.forces.push(NodalForce {
        node: 1,
        force_n: [50., -30., 20.],
    });
    let s = solve(&c).unwrap();
    let stiffness = c.material.part_stiffness().unwrap();
    let stress: [f64; 6] =
        std::array::from_fn(|i| (0..6).map(|j| stiffness[i][j] * target[j]).sum());
    let expected_energy = 0.5 * (0..6).map(|i| stress[i] * target[i]).sum::<f64>();
    near(s.strain_energy_j, expected_energy, 1e-8);
    near(
        s.applied_work_j,
        s.displacement_m[1]
            .iter()
            .zip(c.forces[0].force_n)
            .map(|(u, f)| u * f)
            .sum(),
        1e-10,
    );
    near(
        s.constraint_work_j,
        2.0 * expected_energy - s.applied_work_j,
        1e-8,
    );
    near(s.energy_balance_error_j, 0.0, 1e-8);
    for field in &s.fields {
        for i in 0..6 {
            near(field.strain[i], target[i], 1e-15);
            near(
                field.stress_pa[i],
                (0..6).map(|j| stiffness[i][j] * target[j]).sum(),
                1e-6,
            );
        }
    }
    for axis in 0..3 {
        near(s.force_imbalance_n[axis], 0., 1e-6);
        near(s.moment_imbalance_nm[axis], 0., 1e-6);
    }
}
#[test]
fn tetra_patch_integrates_force_and_moment_and_rejects_internal_faces() {
    use super::tetra::{TetraMesh, TetraSurfaceLoad, integrate_surface};
    let h = mesh(1, 1, 1);
    let c = h.cells[0];
    let templates = [
        [0, 1, 2, 6],
        [0, 2, 3, 6],
        [0, 3, 7, 6],
        [0, 7, 4, 6],
        [0, 4, 5, 6],
        [0, 5, 1, 6],
    ];
    let m = TetraMesh {
        nodes_m: h.nodes_m,
        cells: templates.map(|t| t.map(|i| c[i])).to_vec(),
    };
    let load = TetraSurfaceLoad {
        faces: vec![[c[1], c[2], c[6]], [c[1], c[6], c[5]]],
        resultant_n: [0., 10., 0.],
        moment_origin_m: [0., 0., 0.],
    };
    let r = integrate_surface(&m, &load).unwrap();
    near(r.area_m2, 1., 1e-12);
    near(r.total_force_n[1], 10., 1e-12);
    near(r.total_moment_nm[0], -5., 1e-12);
    near(r.total_moment_nm[2], 10., 1e-12);
    let mut invalid = load.clone();
    invalid.faces.push([c[0], c[1], c[6]]);
    assert!(integrate_surface(&m, &invalid).is_err());
}

#[test]
fn block_sparse_matches_existing_hex_solver_for_orthotropic_case() {
    let mut c = case(mesh(3, 2, 2));
    let (s, t) = (0.37_f64.sin(), 0.37_f64.cos());
    c.material = OrthotropicElastic {
        young_moduli_pa: [3e9, 2.7e9, 1.8e9],
        shear_moduli_pa: [1e9, 0.7e9, 0.7e9],
        poisson_ratios: [0.2, 0.15, 0.1],
        material_to_part: [[t, -s, 0.], [s, t, 0.], [0., 0., 1.]],
    };
    for (node, p) in c.mesh.nodes_m.iter().enumerate() {
        if p[0] == 0. {
            for axis in 0..3 {
                c.constraints.push(Constraint {
                    node,
                    axis,
                    displacement_m: if axis == 0 { 1e-6 } else { 0. },
                });
            }
        }
        if p[0] == 1. {
            c.forces.push(NodalForce {
                node,
                force_n: [3., -5., 2.],
            });
        }
    }
    let a = solve(&c).unwrap();
    let b = solve_block(&c).unwrap();
    for (x, y) in a
        .displacement_m
        .iter()
        .flatten()
        .zip(b.displacement_m.iter().flatten())
    {
        near(*x, *y, 1e-14);
    }
    for (x, y) in a
        .reactions_n
        .iter()
        .flatten()
        .zip(b.reactions_n.iter().flatten())
    {
        near(*x, *y, 1e-7);
    }
    for (x, y) in a.fields.iter().zip(&b.fields) {
        for i in 0..6 {
            near(x.stress_pa[i], y.stress_pa[i], 1e-5);
            near(x.strain[i], y.strain[i], 1e-14);
        }
    }
    near(a.strain_energy_j, b.strain_energy_j, 1e-12);
    assert!(b.free_relative_residual < 1e-8);
}

#[test]
fn independent_named_cases_preserve_sign_and_refuse_ambiguous_names() {
    use super::multicase::{HexStudy, NamedHexCase, solve_each};
    let m = mesh(1, 1, 1);
    let mut fixed = Vec::new();
    let mut positive = Vec::new();
    for (node, p) in m.nodes_m.iter().enumerate() {
        if p[0] == 0.0 {
            for axis in 0..3 {
                fixed.push(Constraint {
                    node,
                    axis,
                    displacement_m: 0.0,
                });
            }
        } else {
            positive.push(NodalForce {
                node,
                force_n: [25.0, 0.0, 0.0],
            });
        }
    }
    let negative = positive
        .iter()
        .map(|f| NodalForce {
            node: f.node,
            force_n: [-f.force_n[0], 0.0, 0.0],
        })
        .collect();
    let mut study = HexStudy {
        schema_version: 1,
        mesh: m,
        material: material(),
        cases: vec![
            NamedHexCase {
                name: "positive".into(),
                constraints: fixed.clone(),
                forces: positive,
            },
            NamedHexCase {
                name: "negative".into(),
                constraints: fixed,
                forces: negative,
            },
        ],
    };
    let mut seen = Vec::new();
    solve_each(&study, |name, result| {
        seen.push((name.to_string(), result.displacement_m.clone()));
        Ok(())
    })
    .unwrap();
    assert_eq!(
        seen.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(),
        ["positive", "negative"]
    );
    assert!(seen[0].1.iter().any(|u| u[0] > 0.0));
    for (a, b) in seen[0].1.iter().zip(&seen[1].1) {
        for i in 0..3 {
            near(a[i], -b[i], 1e-18);
        }
    }
    study.cases[1].name = "positive".into();
    let mut called = false;
    assert!(
        solve_each(&study, |_, _| {
            called = true;
            Ok(())
        })
        .unwrap_err()
        .contains("DUPLICATE")
    );
    assert!(!called);
    study.cases[1].name = " bad".into();
    assert!(study.validate_identity().is_err());
    study.cases.clear();
    assert!(study.validate_identity().is_err());
}

#[test]
fn named_case_failure_does_not_run_later_cases() {
    use super::multicase::{HexStudy, NamedHexCase, solve_each};
    let m = mesh(1, 1, 1);
    let fixed = (0..8)
        .flat_map(|node| {
            (0..3).map(move |axis| Constraint {
                node,
                axis,
                displacement_m: 0.0,
            })
        })
        .collect::<Vec<_>>();
    let study = HexStudy {
        schema_version: 1,
        mesh: m,
        material: material(),
        cases: vec![
            NamedHexCase {
                name: "first".into(),
                constraints: fixed.clone(),
                forces: vec![],
            },
            NamedHexCase {
                name: "second".into(),
                constraints: fixed,
                forces: vec![],
            },
        ],
    };
    let mut visited = Vec::new();
    let err = solve_each(&study, |name, _| {
        visited.push(name.to_owned());
        Err("staging failed".into())
    })
    .unwrap_err();
    assert_eq!(visited, ["first"]);
    assert!(err.contains("MULTICASE_VISITOR_FAILED [first]"));
}

#[test]
fn conservative_traction_matches_moment_and_refuses_unsafe_or_incompatible_targets() {
    use super::surface::{ConservativeTraction, SurfaceLoad, integrate, integrate_conservative};
    let m = mesh(1, 1, 1);
    let load = SurfaceLoad {
        faces: vec![[4, 5, 7, 6]],
        resultant_n: [0., -10., 0.],
        moment_origin_m: [0., 0., 0.],
    };
    // mesh() orders the top layer as [4,5,6,7] in grid order; the face winds [4,5,7,6].
    let baseline = integrate(&m, &load).unwrap();
    let target = [10., 0., -5.005];
    let model = ConservativeTraction {
        direction_part: [1., 0., 0.],
        target_moment_nm: target,
        max_relative_distortion: 0.01,
    };
    let result = integrate_conservative(&m, &load, &model).unwrap();
    for i in 0..3 {
        near(
            result.integrated.total_force_n[i],
            load.resultant_n[i],
            1e-12,
        );
        near(result.integrated.total_moment_nm[i], target[i], 1e-12);
    }
    assert!(result.traction_ratio_min < 1. && result.traction_ratio_max > 1.);
    assert_ne!(
        baseline.total_moment_nm[2],
        result.integrated.total_moment_nm[2]
    );
    let mut too_strict = model.clone();
    too_strict.max_relative_distortion = 1e-5;
    assert!(
        integrate_conservative(&m, &load, &too_strict)
            .unwrap_err()
            .contains("DISTORTION")
    );
    let mut impossible = model.clone();
    impossible.target_moment_nm[1] = 1.;
    assert!(
        integrate_conservative(&m, &load, &impossible)
            .unwrap_err()
            .contains("UNATTAINABLE")
    );
    let mut degenerate = model;
    degenerate.direction_part = [0., 0., 1.];
    assert!(integrate_conservative(&m, &load, &degenerate).is_err());
}

#[test]
fn conservative_traction_is_stable_under_translation() {
    use super::surface::{ConservativeTraction, SurfaceLoad, integrate_conservative};
    let mut m = mesh(1, 1, 1);
    let mut load = SurfaceLoad {
        faces: vec![[4, 5, 7, 6]],
        resultant_n: [0., -10., 0.],
        moment_origin_m: [0.; 3],
    };
    let model = ConservativeTraction {
        direction_part: [1., 0., 0.],
        target_moment_nm: [10., 0., -5.005],
        max_relative_distortion: 0.01,
    };
    let baseline = integrate_conservative(&m, &load, &model).unwrap();
    let shift = [1_000_000_000_000., -1_000_000_000_000., 1_000_000_000_000.];
    for node in &mut m.nodes_m {
        for (x, delta) in node.iter_mut().zip(shift) {
            *x += delta;
        }
    }
    load.moment_origin_m = shift;
    let translated = integrate_conservative(&m, &load, &model).unwrap();
    near(translated.gradient_per_m, baseline.gradient_per_m, 1e-10);
    for (a, b) in translated
        .integrated
        .forces
        .iter()
        .zip(&baseline.integrated.forces)
    {
        for (x, y) in a.force_n.iter().zip(b.force_n) {
            near(*x, y, 1e-10);
        }
    }
    for (x, y) in translated
        .integrated
        .total_moment_nm
        .iter()
        .zip(model.target_moment_nm)
    {
        near(*x, y, 1e-10);
    }
}

#[test]
fn shared_mesh_validation_matches_repeated_case_refusals() {
    use super::multicase::{HexStudy, NamedHexCase};
    let m = mesh(2, 2, 2);
    let supports: Vec<_> = m
        .nodes_m
        .iter()
        .enumerate()
        .filter(|(_, p)| p[0] == 0.)
        .flat_map(|(node, _)| {
            (0..3).map(move |axis| Constraint {
                node,
                axis,
                displacement_m: 0.,
            })
        })
        .collect();
    let mut study = HexStudy {
        schema_version: 1,
        mesh: m,
        material: material(),
        cases: vec![
            NamedHexCase {
                name: "first".into(),
                constraints: supports.clone(),
                forces: vec![],
            },
            NamedHexCase {
                name: "second".into(),
                constraints: supports,
                forces: vec![],
            },
        ],
    };
    let compare = |study: &HexStudy| {
        let repeated = study.cases.iter().try_for_each(|c| {
            validate_block_case(&ElasticCase {
                mesh: study.mesh.clone(),
                material: study.material.clone(),
                constraints: c.constraints.clone(),
                forces: c.forces.clone(),
            })
            .map_err(|e| format!("MULTICASE_CASE_INVALID [{}]: {e}", c.name))
        });
        assert_eq!(validate_block_study(study), repeated);
    };
    compare(&study);
    study.cases[1].constraints.clear();
    compare(&study);
    study.cases[1].constraints = study.cases[0].constraints.clone();
    study.cases[1].forces.push(NodalForce {
        node: usize::MAX,
        force_n: [0.; 3],
    });
    compare(&study);
    study.cases[1].forces.clear();
    let duplicate = study.cases[0].constraints[0].clone();
    study.cases[1].constraints.push(duplicate);
    compare(&study);
    study.cases[1].constraints.pop();
    study.material.young_moduli_pa[0] = -1.;
    compare(&study);
    study.material = material();
    study.mesh.nodes_m[1] = study.mesh.nodes_m[0];
    compare(&study);
}

fn clamped(mesh: HexMesh) -> ElasticCase {
    let mut c = case(mesh);
    for (n, p) in c.mesh.nodes_m.iter().enumerate() {
        if p[0] == 0.0 {
            for axis in 0..3 {
                c.constraints.push(Constraint {
                    node: n,
                    axis,
                    displacement_m: 0.0,
                });
            }
        }
        if p[0] == 1.0 {
            c.forces.push(NodalForce {
                node: n,
                force_n: [0.0, -1.0, 0.0],
            });
        }
    }
    c
}
fn study(c: &ElasticCase) -> super::multicase::HexStudy {
    super::multicase::HexStudy {
        schema_version: 1,
        mesh: c.mesh.clone(),
        material: c.material.clone(),
        cases: vec![super::multicase::NamedHexCase {
            name: "c".into(),
            constraints: c.constraints.clone(),
            forces: c.forces.clone(),
        }],
    }
}

#[test]
fn block_limit_selection_is_method_specific() {
    assert_eq!(
        BlockLimits::DEFAULT,
        BlockLimits {
            nodes: 135_000,
            cells: 120_000,
            blocks: 5_000_000
        }
    );
    assert_eq!(
        BlockLimits::SWEPT_V1,
        BlockLimits {
            nodes: 640_000,
            cells: 600_000,
            blocks: 20_000_000
        }
    );
    assert_eq!(
        BlockLimits::for_native_method("swept_triangle_median_v1"),
        BlockLimits::SWEPT_V1
    );
    for other in ["uniform_hex_dyadic_v1", "", "swept_triangle_median_v2"] {
        assert_eq!(BlockLimits::for_native_method(other), BlockLimits::DEFAULT);
    }
    // Octagon level 5 (measured counts from its swept mesh) fits the swept caps only.
    let (cells, nodes, blocks) = (589_824, 616_737, 16_165_729);
    let s = BlockLimits::SWEPT_V1;
    let d = BlockLimits::DEFAULT;
    assert!(cells <= s.cells && nodes <= s.nodes && blocks <= s.blocks);
    assert!(cells > d.cells && nodes > d.nodes && blocks > d.blocks);
}

#[test]
fn block_limits_are_exact_boundaries_and_leave_numerics_unchanged() {
    let c = clamped(mesh(2, 2, 2));
    let mut neighbours = vec![std::collections::BTreeSet::new(); c.mesh.nodes_m.len()];
    for cell in &c.mesh.cells {
        for a in cell {
            neighbours[*a].extend(cell.iter().copied());
        }
    }
    let exact = BlockLimits {
        nodes: c.mesh.nodes_m.len(),
        cells: c.mesh.cells.len(),
        blocks: neighbours.iter().map(|n| n.len()).sum(),
    };
    assert_eq!((exact.nodes, exact.cells, exact.blocks), (27, 8, 343));
    let reference = solve_block(&c).unwrap();
    for limits in [exact, BlockLimits::SWEPT_V1] {
        let s = solve_block_with(&c, limits).unwrap();
        assert_eq!(s.iterations, reference.iterations);
        assert_eq!(
            s.free_relative_residual.to_bits(),
            reference.free_relative_residual.to_bits()
        );
        for (a, b) in s.displacement_m.iter().chain(&s.reactions_n).zip(
            reference
                .displacement_m
                .iter()
                .chain(&reference.reactions_n),
        ) {
            assert_eq!(a.map(f64::to_bits), b.map(f64::to_bits));
        }
        validate_block_study_with(&study(&c), limits).unwrap();
    }
    for (limits, error) in [
        (
            BlockLimits {
                nodes: exact.nodes - 1,
                ..exact
            },
            "MESH_SIZE_UNSUPPORTED",
        ),
        (
            BlockLimits {
                cells: exact.cells - 1,
                ..exact
            },
            "MESH_SIZE_UNSUPPORTED",
        ),
        (
            BlockLimits {
                blocks: exact.blocks - 1,
                ..exact
            },
            "ASSEMBLY_LIMIT",
        ),
    ] {
        assert_eq!(solve_block_with(&c, limits).unwrap_err(), error);
    }
    for limits in [
        BlockLimits {
            nodes: exact.nodes - 1,
            ..exact
        },
        BlockLimits {
            cells: exact.cells - 1,
            ..exact
        },
    ] {
        assert_eq!(
            validate_block_study_with(&study(&c), limits).unwrap_err(),
            "MULTICASE_CASE_INVALID [c]: MESH_SIZE_UNSUPPORTED"
        );
    }
}

#[test]
fn default_paths_still_refuse_meshes_only_the_swept_caps_admit() {
    let swept = BlockLimits::SWEPT_V1;
    // 122500 cells / 130050 nodes, then 90000 cells / 181202 nodes.
    for (nx, ny, nz, cells, nodes) in [
        (50, 50, 49, 122_500, 130_050),
        (300, 300, 1, 90_000, 181_202),
    ] {
        let c = clamped(mesh(nx, ny, nz));
        assert_eq!((c.mesh.cells.len(), c.mesh.nodes_m.len()), (cells, nodes));
        assert_eq!(
            crate::mesh_topology::inspect(&c.mesh).unwrap_err(),
            "TOPOLOGY_INPUT_LIMIT"
        );
        assert!(
            crate::mesh_topology::inspect_with_limits(&c.mesh, swept.nodes, swept.cells)
                .unwrap()
                .combinatorial_checks_passed
        );
        assert_eq!(
            validate_block_case(&c).unwrap_err(),
            "MESH_SIZE_UNSUPPORTED"
        );
        assert_eq!(
            validate_block_study(&study(&c)).unwrap_err(),
            "MULTICASE_CASE_INVALID [c]: MESH_SIZE_UNSUPPORTED"
        );
        validate_block_study_with(&study(&c), swept).unwrap();
    }
}
