//! Experimental fixed-geometry mesh solve. Inputs are diagnostic mappings, not
//! certified CAD boundary transfers. Synthetic constants are not material data.
use gendesign_analysis::{
    OrthotropicElastic,
    fem::Constraint,
    tetra::{TetraCase, TetraMesh, TetraSurfaceLoad, integrate_surface, solve},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    env, fs,
    io::{BufRead, BufReader},
};
fn parse_mesh(path: &str) -> Result<TetraMesh, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut lines = BufReader::new(file).lines();
    let first = lines
        .next()
        .ok_or("empty tetra file")?
        .map_err(|e| e.to_string())?;
    let fields: Vec<_> = first.split_whitespace().collect();
    if fields.len() != 3 || fields[0] != "tet" {
        return Err("invalid tetra header".into());
    }
    let n: usize = fields[1].parse().map_err(|_| "invalid nodes")?;
    let t: usize = fields[2].parse().map_err(|_| "invalid cells")?;
    if n > 100_000 || t > 500_000 {
        return Err("mesh too large".into());
    }
    let mut nodes = Vec::with_capacity(n);
    let mut cells = Vec::with_capacity(t);
    for _ in 0..n {
        let line = lines
            .next()
            .ok_or("missing node")?
            .map_err(|e| e.to_string())?;
        let p: Vec<f64> = line
            .split_whitespace()
            .map(|v| v.parse())
            .collect::<Result<_, _>>()
            .map_err(|_| "bad node")?;
        if p.len() != 3 {
            return Err("bad node".into());
        }
        nodes.push([p[0], p[1], p[2]]);
    }
    for _ in 0..t {
        let line = lines
            .next()
            .ok_or("missing cell")?
            .map_err(|e| e.to_string())?;
        let p: Vec<usize> = line
            .split_whitespace()
            .map(|v| v.parse())
            .collect::<Result<_, _>>()
            .map_err(|_| "bad cell")?;
        if p.len() != 4 {
            return Err("bad cell".into());
        }
        cells.push([p[0], p[1], p[2], p[3]]);
    }
    Ok(TetraMesh {
        nodes_m: nodes,
        cells,
    })
}
fn run() -> Result<(), String> {
    let mut a = env::args().skip(1);
    let mesh = parse_mesh(&a.next().ok_or("tet path missing")?)?;
    let report: Value = serde_json::from_slice(
        &fs::read(a.next().ok_or("mapping path missing")?).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let output = a.next().ok_or("output path missing")?;
    let isotropic = a.next().as_deref() == Some("isotropic");
    let regions = report["regions"].as_array().ok_or("mapping missing")?;
    let parse_faces = |name: &str| -> Result<Vec<[usize; 3]>, String> {
        let entry = regions
            .iter()
            .find(|v| v["name"].as_str() == Some(name))
            .ok_or("region missing")?;
        serde_json::from_value(entry["face_nodes"].clone()).map_err(|e| e.to_string())
    };
    let support = parse_faces("support")?;
    let load = parse_faces("load")?;
    let mut nodes = BTreeSet::new();
    for face in support {
        nodes.extend(face);
    }
    let mut constraints = Vec::new();
    for node in nodes {
        for axis in 0..3 {
            constraints.push(Constraint {
                node,
                axis,
                displacement_m: 0.0,
            });
        }
    }
    let applied = integrate_surface(
        &mesh,
        &TetraSurfaceLoad {
            faces: load,
            resultant_n: [0., -10., 0.],
            moment_origin_m: [0., 0., 0.],
        },
    )?;
    let material = OrthotropicElastic {
        young_moduli_pa: if isotropic {
            [3e9; 3]
        } else {
            [3e9, 2.7e9, 1.8e9]
        },
        shear_moduli_pa: if isotropic {
            [3e9 / 2.6; 3]
        } else {
            [1.0e9, 0.7e9, 0.7e9]
        },
        poisson_ratios: if isotropic {
            [0.3; 3]
        } else {
            [0.2, 0.15, 0.1]
        },
        material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
    };
    let c = TetraCase {
        mesh,
        material,
        constraints,
        forces: applied.forces.clone(),
    };
    let now = std::time::Instant::now();
    let result = solve(&c)?;
    let elapsed = now.elapsed().as_secs_f64();
    let max_displacement = result
        .displacement_m
        .iter()
        .map(|x| x.iter().map(|v| v * v).sum::<f64>().sqrt())
        .fold(0.0_f64, f64::max);
    let summary = json!({"fixture":"captured_solidcraft_bracket_research_only","synthetic_material_not_calibrated":true,"boundary_map_not_certified":true,"analysis_ready":false,"nodes":c.mesh.nodes_m.len(),"cells":c.mesh.cells.len(),"forces_n":applied.total_force_n,"load_moment_nm":applied.total_moment_nm,"load_area_m2":applied.area_m2,"free_relative_residual":result.relative_residual,"force_imbalance_n":result.force_imbalance_n,"moment_imbalance_nm":result.moment_imbalance_nm,"applied_work_j":result.applied_work_j,"strain_energy_j":result.strain_energy_j,"max_displacement_m":max_displacement,"iterations":result.iterations,"solve_elapsed_s":elapsed});
    let full = json!({"summary":summary,"case":c,"solution":result});
    let bytes = serde_json::to_vec(&full).map_err(|e| e.to_string())?;
    fs::write(output, bytes).map_err(|e| e.to_string())?;
    println!("{summary}");
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
