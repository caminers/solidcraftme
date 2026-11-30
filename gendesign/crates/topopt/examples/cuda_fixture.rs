//! Export a bounded synthetic Hex8 system for the optional CUDA research worker.
//! No GPU dependency enters the Rust application. See benchmarks/topopt-cuda/README.md.
use gendesign_topopt::{
    grid::StructuredGrid,
    ke::hex8_cube,
    operator::HexOperator,
    par,
    solver::{JacobiPcg, SolverBackend},
};
use serde_json::json;
use std::{fs, io::Write, path::Path, time::Instant};

fn doubles(file: &mut fs::File, values: &[f64]) -> Result<(), String> {
    for v in values {
        file.write_all(&v.to_le_bytes())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn export() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [nx, ny, nz, contrast, out] = args.as_slice() else {
        return Err("usage: cuda_fixture NX NY NZ MIN_SCALE NEW_OUTPUT_DIR".into());
    };
    let dim = |s: &str| s.parse::<usize>().map_err(|e| e.to_string());
    let grid = StructuredGrid {
        nx: dim(nx)?,
        ny: dim(ny)?,
        nz: dim(nz)?,
        h_mm: 1.0,
        origin_mm: [0.0; 3],
    };
    let contrast: f64 = contrast
        .parse()
        .map_err(|e: std::num::ParseFloatError| e.to_string())?;
    if grid.dims().contains(&0)
        || grid.dims().iter().any(|n| *n > 128)
        || grid.cells() > 1_000_000
        || !(1e-6..=1.0).contains(&contrast)
    {
        return Err("FIXTURE_LIMITS".into());
    }
    let out = Path::new(out);
    fs::create_dir(out).map_err(|e| e.to_string())?;
    // A fully coupled, symmetric positive-definite synthetic engineering tensor.
    // It is a numerical fixture, not a material card or physical calibration.
    let l = [
        [2.0, 0., 0., 0., 0., 0.],
        [0.3, 1.7, 0., 0., 0., 0.],
        [0.2, 0.25, 1.3, 0., 0., 0.],
        [0.1, -0.08, 0.05, 0.9, 0., 0.],
        [-0.04, 0.07, 0.06, 0.05, 0.7, 0.],
        [0.06, 0.02, -0.03, 0.04, 0.03, 0.8],
    ];
    let mut c = [[0.; 6]; 6];
    for i in 0..6 {
        for j in 0..6 {
            c[i][j] = 1e9 * (0..6).map(|k| l[i][k] * l[j][k]).sum::<f64>();
        }
    }
    let ke = hex8_cube(1e-3, &c);
    let mut fixed = vec![false; grid.dofs()];
    for n in 0..grid.nodes() {
        let [i, j, k] = grid.node_ijk(n);
        if i == 0 {
            fixed[3 * n..3 * n + 3].fill(true);
        }
        // Exercise partially constrained diagonal blocks as well as full supports.
        if i > 0 && j == 0 && k == 0 {
            fixed[3 * n + 1] = true;
        }
    }
    let scales: Vec<_> = (0..grid.cells())
        .map(|e| {
            let [i, j, k] = grid.cell_ijk(e);
            if (i + 3 * j + 5 * k) % 7 == 0 {
                contrast
            } else {
                contrast + (1.0 - contrast) * (0.2 + 0.8 * ((e * 37 % 101) as f64) / 100.0)
            }
        })
        .collect();
    let probe: Vec<_> = (0..grid.dofs())
        .map(|i| ((i * 17 % 97) as f64 - 48.) * 1e-5)
        .collect();
    let mut op = HexOperator::new(&grid, ke.k, fixed.clone())?;
    op.scale.clone_from(&scales);
    let mut apply = vec![0.; grid.dofs()];
    op.apply(&probe, &mut apply);
    let mut energies = vec![0.; grid.cells()];
    op.element_energies(&probe, &mut energies);
    let inverse = op.block_diagonal_inverse()?;
    let mut solver = JacobiPcg::new();
    let setup = Instant::now();
    solver.setup(&grid, &vec![false; grid.cells()], &fixed, &ke)?;
    solver.update(&scales)?;
    let setup_s = setup.elapsed().as_secs_f64();
    let rtol = 1e-9_f64;
    let max_it = 12_000_u64;
    let mut cases = Vec::new();
    let mut cpu = Vec::new();
    for axis in [0, 2, 3] {
        let mut b = vec![0.; grid.dofs()];
        if axis < 3 {
            let force = if axis == 0 { 100. } else { -35. };
            for j in 0..=grid.ny {
                for k in 0..=grid.nz {
                    b[3 * grid.node(grid.nx, j, k) + axis] =
                        force / ((grid.ny + 1) * (grid.nz + 1)) as f64;
                }
            }
        }
        let mut x = vec![0.; grid.dofs()];
        let start = Instant::now();
        let cold = solver.solve(&b, &mut x, rtol, max_it as usize)?;
        if !cold.converged {
            return Err(format!("CPU_NOT_CONVERGED: {cold:?}"));
        }
        let cpu_s = start.elapsed().as_secs_f64();
        let initial: Vec<_> = if axis == 0 {
            vec![0.; grid.dofs()]
        } else if axis == 2 {
            x.iter().map(|v| 0.4 * v).collect()
        } else {
            (0..grid.dofs())
                .map(|i| if fixed[i] { 0. } else { 1e-6 })
                .collect()
        };
        let mut warm = initial.clone();
        let warm_start = Instant::now();
        let stats = solver.solve(&b, &mut warm, rtol, max_it as usize)?;
        let warm_s = warm_start.elapsed().as_secs_f64();
        if !stats.converged {
            return Err("CPU_WARM_NOT_CONVERGED".into());
        }
        let mut kx = vec![0.; grid.dofs()];
        op.apply(&warm, &mut kx);
        let residual: Vec<_> = b.iter().zip(&kx).map(|(b, k)| b - k).collect();
        let norm = par::dot(&b, &b).sqrt();
        cpu.push(json!({"name":format!("axis-{axis}"),"solution":warm,"rhs":b,
            "compliance":par::dot(&b,&warm),"true_relative_residual":if norm==0. {0.} else {par::dot(&residual,&residual).sqrt()/norm},
            "stats":stats,"cold_solve_seconds":cpu_s,"solve_seconds":warm_s}));
        cases.push((b, initial));
    }
    let mut file = fs::File::create_new(out.join("input.bin")).map_err(|e| e.to_string())?;
    file.write_all(b"GDCUI001").map_err(|e| e.to_string())?;
    for n in [
        grid.nx as u64,
        grid.ny as u64,
        grid.nz as u64,
        cases.len() as u64,
        max_it,
    ] {
        file.write_all(&n.to_le_bytes())
            .map_err(|e| e.to_string())?;
    }
    doubles(&mut file, &[rtol])?;
    doubles(
        &mut file,
        &ke.k.iter().flatten().copied().collect::<Vec<_>>(),
    )?;
    doubles(&mut file, &scales)?;
    file.write_all(&fixed.iter().map(|f| u8::from(*f)).collect::<Vec<_>>())
        .map_err(|e| e.to_string())?;
    doubles(&mut file, &probe)?;
    for (b, x) in &cases {
        doubles(&mut file, b)?;
        doubles(&mut file, x)?;
    }
    let reference = json!({"schema_version":1,"grid":grid,"min_scale":contrast,
        "material":"synthetic fully coupled SPD tensor; not physical calibration",
        "rtol":rtol,"max_iterations":max_it,"probe":probe,"operator_probe":apply,
        "element_energies":energies,"block_inverse":inverse,"cpu_setup_seconds":setup_s,"cases":cpu});
    fs::write(
        out.join("reference.json"),
        serde_json::to_vec(&reference).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    println!(
        "{} cells, {} dofs -> {}",
        grid.cells(),
        grid.dofs(),
        out.display()
    );
    Ok(())
}

fn vector(path: &Path, count: usize) -> Result<Vec<f64>, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() != 8 * count {
        return Err("GPU_VECTOR_SIZE".into());
    }
    bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|v| {
            let a = *v;
            let x = f64::from_le_bytes(a);
            if x.is_finite() {
                Ok(x)
            } else {
                Err("GPU_VECTOR_NONFINITE".into())
            }
        })
        .collect()
}

fn relative(a: &[f64], b: &[f64]) -> f64 {
    let d: Vec<_> = a.iter().zip(b).map(|(x, y)| x - y).collect();
    let norm = par::dot(b, b).sqrt();
    if norm == 0. {
        par::dot(&d, &d).sqrt()
    } else {
        par::dot(&d, &d).sqrt() / norm
    }
}

fn verify(fixture: &Path, gpu: &Path) -> Result<(), String> {
    let reference: serde_json::Value = serde_json::from_slice(
        &fs::read(fixture.join("reference.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let grid: StructuredGrid =
        serde_json::from_value(reference["grid"].clone()).map_err(|e| e.to_string())?;
    if grid.dims().contains(&0) || grid.dims().iter().any(|n| *n > 128) || grid.cells() > 1_000_000
    {
        return Err("VERIFY_GRID_LIMITS".into());
    }
    let input = fs::read(fixture.join("input.bin")).map_err(|e| e.to_string())?;
    let header = 8 + 5 * 8 + 8;
    if input.get(..8) != Some(b"GDCUI001")
        || input.len() < header + 576 * 8 + grid.cells() * 8 + grid.dofs()
    {
        return Err("VERIFY_INPUT_SIZE".into());
    }
    let decode = |bytes: &[u8]| -> Result<Vec<f64>, String> {
        bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|v| {
                let a = *v;
                let x = f64::from_le_bytes(a);
                if x.is_finite() {
                    Ok(x)
                } else {
                    Err("VERIFY_NONFINITE".into())
                }
            })
            .collect()
    };
    let ke_values = decode(&input[header..header + 576 * 8])?;
    let mut ke = [[0.; 24]; 24];
    for (row, values) in ke.iter_mut().zip(ke_values.as_chunks::<24>().0.iter()) {
        row.copy_from_slice(values);
    }
    let start = header + 576 * 8;
    let scale = decode(&input[start..start + grid.cells() * 8])?;
    let start = start + grid.cells() * 8;
    let mask = &input[start..start + grid.dofs()];
    if mask.iter().any(|v| *v > 1) {
        return Err("VERIFY_MASK".into());
    }
    let fixed: Vec<_> = mask.iter().map(|v| *v == 1).collect();
    let mut op = HexOperator::new(&grid, ke, fixed.clone())?;
    op.scale = scale;
    let values = |v: &serde_json::Value| -> Result<Vec<f64>, String> {
        serde_json::from_value(v.clone()).map_err(|e| e.to_string())
    };
    let probe_error = relative(
        &vector(&gpu.join("operator.bin"), grid.dofs())?,
        &values(&reference["operator_probe"])?,
    );
    let energy_error = relative(
        &vector(&gpu.join("energies.bin"), grid.cells())?,
        &values(&reference["element_energies"])?,
    );
    let inv: Vec<[f64; 9]> =
        serde_json::from_value(reference["block_inverse"].clone()).map_err(|e| e.to_string())?;
    let inverse_error = relative(
        &vector(&gpu.join("inverse.bin"), 9 * grid.nodes())?,
        &inv.iter().flatten().copied().collect::<Vec<_>>(),
    );
    if !(probe_error <= 1e-12 && energy_error <= 1e-12 && inverse_error <= 1e-12) {
        return Err(format!(
            "CUDA_KERNEL_PARITY: apply={probe_error} energy={energy_error} inverse={inverse_error}"
        ));
    }
    let stats: serde_json::Value =
        serde_json::from_slice(&fs::read(gpu.join("stats.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let cases = reference["cases"].as_array().ok_or("VERIFY_CASES")?;
    if stats["cases"]
        .as_array()
        .is_none_or(|s| s.len() != cases.len())
    {
        return Err("VERIFY_STATS_CASES".into());
    }
    let mut reports = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        let x = vector(&gpu.join(format!("solution-{i}.bin")), grid.dofs())?;
        let b = values(&case["rhs"])?;
        let cpu = values(&case["solution"])?;
        if b.len() != grid.dofs() || cpu.len() != grid.dofs() {
            return Err("VERIFY_REFERENCE_SIZE".into());
        }
        if fixed.iter().zip(&x).any(|(f, x)| *f && *x != 0.) {
            return Err("CUDA_FIXED_DOF".into());
        }
        let displacement_error = relative(&x, &cpu);
        let mut kx = vec![0.; grid.dofs()];
        op.apply(&x, &mut kx);
        let r: Vec<_> = kx.iter().zip(&b).map(|(k, b)| b - k).collect();
        let norm = par::dot(&b, &b).sqrt();
        let true_residual = if norm == 0. {
            par::dot(&r, &r).sqrt()
        } else {
            par::dot(&r, &r).sqrt() / norm
        };
        let compliance = par::dot(&b, &x);
        let reported_residual = stats["cases"][i]["true_relative_residual"]
            .as_f64()
            .ok_or("VERIFY_STATS_RESIDUAL")?;
        let reported_compliance = stats["cases"][i]["compliance"]
            .as_f64()
            .ok_or("VERIFY_STATS_COMPLIANCE")?;
        if (reported_residual - true_residual).abs() > 1e-12
            || (reported_compliance - compliance).abs() > 1e-12 * compliance.abs().max(1.)
        {
            return Err("VERIFY_STATS_MISMATCH".into());
        }
        let expected = par::dot(&b, &cpu);
        let compliance_error = if expected == 0. {
            compliance.abs()
        } else {
            (compliance - expected).abs() / expected.abs()
        };
        let mut energies = vec![0.; grid.cells()];
        op.element_energies(&x, &mut energies);
        let energy_error = relative(
            &vector(
                &gpu.join(format!("solution-energies-{i}.bin")),
                grid.cells(),
            )?,
            &energies,
        );
        let work = energies
            .iter()
            .zip(&op.scale)
            .map(|(e, s)| e * s)
            .sum::<f64>();
        let work_error = if compliance == 0. {
            work.abs()
        } else {
            (work - compliance).abs() / compliance.abs()
        };
        if !(displacement_error <= 1e-6
            && compliance_error <= 1e-7
            && true_residual <= 1.1e-9
            && energy_error <= 1e-12
            && work_error <= 1e-7)
            || stats["cases"][i]["converged"] != true
        {
            return Err(format!(
                "CUDA_SOLVE_PARITY case{i}: displacement={displacement_error} compliance={compliance_error} residual={true_residual} energy={energy_error} work={work_error}"
            ));
        }
        reports.push(json!({"case":i,"displacement_relative_l2":displacement_error,"compliance_relative_error":compliance_error,"cpu_recomputed_true_relative_residual":true_residual,"gpu_energy_relative_l2":energy_error,"work_energy_relative_error":work_error}));
    }
    println!(
        "{}",
        json!({"status":"passed","operator_relative_l2":probe_error,"probe_energy_relative_l2":energy_error,"block_inverse_relative_l2":inverse_error,"cases":reports,"analysis_admitted":false})
    );
    Ok(())
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    gendesign_topopt::thread_pool(4)?.install(|| {
        if let [mode, fixture, gpu] = args.as_slice()
            && mode == "--verify"
        {
            verify(Path::new(fixture), Path::new(gpu))
        } else {
            export()
        }
    })
}
