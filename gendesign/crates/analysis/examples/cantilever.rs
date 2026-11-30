//! Reproducible, isotropic, uniform-face-load Hex8 cantilever benchmark.
use gendesign_analysis::{
    OrthotropicElastic,
    fem::{Constraint, ElasticCase, HexMesh, solve},
    surface::{SurfaceLoad, integrate},
};
use std::env;
fn run() -> Result<(), String> {
    let n: usize = env::args()
        .nth(1)
        .ok_or("usage: cantilever N (N=2..10)")?
        .parse()
        .map_err(|_| "invalid N")?;
    if !(2..=10).contains(&n) {
        return Err("N must be in 2..=10".into());
    }
    let (nx, ny, nz) = (4 * n, n, n);
    let index = |i: usize, j: usize, k: usize| k * (ny + 1) * (nx + 1) + j * (nx + 1) + i;
    let mut nodes = Vec::new();
    for k in 0..=nz {
        for j in 0..=ny {
            for i in 0..=nx {
                nodes.push([
                    8.0 * i as f64 / nx as f64,
                    j as f64 / ny as f64,
                    k as f64 / nz as f64,
                ]);
            }
        }
    }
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
    let mut faces = Vec::new();
    for k in 0..nz {
        for j in 0..ny {
            faces.push([
                index(nx, j, k),
                index(nx, j + 1, k),
                index(nx, j + 1, k + 1),
                index(nx, j, k + 1),
            ]);
        }
    }
    let mesh = HexMesh {
        nodes_m: nodes,
        cells,
    };
    let load = integrate(
        &mesh,
        &SurfaceLoad {
            faces,
            resultant_n: [0., -1., 0.],
            moment_origin_m: [0., 0., 0.],
        },
    )?;
    let mut constraints = Vec::new();
    for k in 0..=nz {
        for j in 0..=ny {
            for axis in 0..3 {
                constraints.push(Constraint {
                    node: index(0, j, k),
                    axis,
                    displacement_m: 0.0,
                });
            }
        }
    }
    let e = 2e9;
    let nu = 0.3;
    let material = OrthotropicElastic {
        young_moduli_pa: [e; 3],
        shear_moduli_pa: [e / (2.0 * (1.0 + nu)); 3],
        poisson_ratios: [nu; 3],
        material_to_part: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
    };
    let case = ElasticCase {
        mesh,
        material,
        constraints,
        forces: load.forces,
    };
    let start = std::time::Instant::now();
    let s = solve(&case)?;
    let tip_midpoint_y_m = s.displacement_m[index(nx, ny / 2, nz / 2)][1];
    println!(
        "{}",
        serde_json::json!({"fixture":"uniform_traction_cantilever_v1","mesh":[nx,ny,nz],"nodes":case.mesh.nodes_m.len(),"cells":case.mesh.cells.len(),"applied_work_j":s.applied_work_j,"tip_midpoint_y_m":tip_midpoint_y_m,"strain_energy_j":s.strain_energy_j,"free_relative_residual":s.free_relative_residual,"force_imbalance_n":s.force_imbalance_n,"moment_imbalance_nm":s.moment_imbalance_nm,"iterations":s.iterations,"solve_elapsed_s":start.elapsed().as_secs_f64(),"reference_euler_bernoulli_compliance_m_per_n":8.0_f64.powi(3)/(3.0*e/12.0)})
    );
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1)
    }
}
