//! CPU-only failure tests plus an explicitly requested real GPU acceptance test.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(target_os = "linux")]

use gendesign_topopt::{
    cuda::CudaPcg,
    grid::StructuredGrid,
    ke::hex8_cube,
    material::{PLA_NOMINAL_V1, preset},
    solver::{JacobiPcg, SolverBackend, SolverKind},
};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    time::{Duration, Instant},
};

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("cuda-test-{}", gendesign_contracts::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn worker(&self, mode: &str) -> PathBuf {
        let path = self.0.join("worker.py");
        let script = r#"#!/usr/bin/python3
import json,sys,time,pathlib,struct,os
ID={'protocol_version':1,'precision':'fp64','device':'test','device_uuid':'a'*32,'compute_capability':'12.0','driver_version':13000,'runtime_version':13000,'cublas_version':130100}
MODE=__MODE__
pathlib.Path(__file__).with_suffix('.pid').write_text(str(os.getpid()))
device_file=pathlib.Path(__file__).with_suffix('.device')
if device_file.exists(): ID['device_uuid']=device_file.read_text()
def emit(x): print(json.dumps(x),flush=True)
if sys.argv[1]=='--identity':
    if MODE=='identity-timeout': time.sleep(30)
    emit(ID); sys.exit(0)
root=pathlib.Path(sys.argv[3]);root.mkdir()
if MODE=='ready-mismatch': ID['device_uuid']='b'*32
emit({'op':'ready','protocol_version':1,'identity':ID})
for line in sys.stdin:
    if MODE=='timeout': time.sleep(30)
    if MODE=='exit': sys.exit(2)
    if MODE=='json': print('{bad',flush=True);sys.exit(0)
    if MODE=='oversize': print('x'*17000,flush=True);sys.exit(0)
    if MODE=='wrong-request': emit({'op':'started','request':2});continue
    emit({'op':'started','request':1})
    if MODE=='flood':
        while True: emit({'op':'solving','request':1})
    data=pathlib.Path(bytes.fromhex(line.split()[1]).decode()).read_bytes()
    nx,ny,nz,cases,maxit=struct.unpack_from('<5Q',data,8)
    n=3*(nx+1)*(ny+1)*(nz+1)
    out=root/'solve-1';out.mkdir()
    for i in range(cases):
        x=[0.0]*n
        if MODE=='fixed': x[0]=1.0
        if MODE=='nan': x[-1]=float('nan')
        (out/f'solution-{i}.bin').write_bytes(struct.pack('<'+'d'*n,*x))
    stats={'schema_version':1,'backend':'cuda-fp64-block-jacobi-research','persistent':True,'request_index':1,'identity':ID,'cases':[{'iterations':0,'true_relative_residual':0.0,'converged':True}]*cases}
    (out/'stats.json').write_text(json.dumps(stats))
    emit({'op':'done','request':1,'output':'solve-1'})
"#;
        fs::write(&path, script.replace("__MODE__", &format!("{mode:?}"))).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn setup(s: &mut dyn SolverBackend) -> (StructuredGrid, Vec<f64>) {
    let g = StructuredGrid {
        nx: 8,
        ny: 4,
        nz: 3,
        h_mm: 1.0,
        origin_mm: [0.; 3],
    };
    let ke = hex8_cube(1e-3, &preset(PLA_NOMINAL_V1).unwrap().stiffness().unwrap());
    let fixed: Vec<_> = (0..g.dofs()).map(|i| g.node_ijk(i / 3)[0] == 0).collect();
    s.setup(&g, &vec![false; g.cells()], &fixed, &ke).unwrap();
    s.update(&vec![1.; g.cells()]).unwrap();
    let mut b = vec![0.; g.dofs()];
    b[3 * g.node(g.nx, g.ny, g.nz) + 2] = -1.;
    (g, b)
}

#[test]
fn missing_worker_falls_back_and_auto_stays_cpu() {
    let dir = Temp::new();
    let mut s = CudaPcg::with_timeout(dir.0.join("missing"), Duration::from_secs(1));
    let (g, b) = setup(&mut s);
    let mut x = vec![0.; g.dofs()];
    assert!(s.solve(&b, &mut x, 1e-9, 3000).unwrap().converged);
    assert_eq!(s.info()["gpu_rhs_solved"], 0);
    assert_eq!(s.info()["cpu_rhs_solved"], 1);
    assert!(s.warnings()[0].contains("CUDA_WORKER_PATH"));
    assert_eq!(SolverKind::Auto.resolve(100), SolverKind::Jacobi);
    assert_eq!(SolverKind::Auto.resolve(10000), SolverKind::Gmg);
}

#[test]
fn malformed_workers_timeout_or_fall_back_without_accepting_bad_vectors() {
    for (mode, reason) in [
        ("identity-timeout", "CUDA_OPERATION_TIMEOUT"),
        ("timeout", "CUDA_OPERATION_TIMEOUT"),
        ("flood", "CUDA_OPERATION_TIMEOUT"),
        ("exit", "CUDA_PROTOCOL"),
        ("json", "CUDA_PROTOCOL_JSON"),
        ("oversize", "CUDA_PROTOCOL_EOF_OR_LINE_LIMIT"),
        ("wrong-request", "CUDA_REPLY_REQUEST_MISMATCH"),
        ("ready-mismatch", "CUDA_READY_IDENTITY_MISMATCH"),
        ("fixed", "CUDA_SOLUTION_INVALID"),
        ("nan", "CUDA_SOLUTION_INVALID"),
        ("residual", "CUDA_CPU_RESIDUAL_REJECTED"),
    ] {
        let dir = Temp::new();
        let mut s = CudaPcg::with_timeout(dir.worker(mode), Duration::from_millis(300));
        let start = Instant::now();
        let (g, b) = setup(&mut s);
        let mut cpu = JacobiPcg::new();
        setup(&mut cpu);
        let mut expected = vec![0.; g.dofs()];
        cpu.solve(&b, &mut expected, 1e-9, 3000).unwrap();
        let mut actual = vec![0.; g.dofs()];
        assert!(
            s.solve(&b, &mut actual, 1e-9, 3000).unwrap().converged,
            "{mode}"
        );
        assert_eq!(
            actual, expected,
            "{mode}: original warm start must survive rejection"
        );
        assert!(
            s.warnings().join(" ").contains(reason),
            "{mode}: {:?}",
            s.warnings()
        );
        assert_eq!(s.info()["gpu_rhs_solved"], 0, "{mode}");
        let pid = fs::read_to_string(dir.0.join("worker.pid")).unwrap();
        assert!(
            !std::path::Path::new("/proc").join(pid).exists(),
            "{mode}: child not reaped"
        );
        assert!(start.elapsed() < Duration::from_secs(10), "{mode}");
    }
}

#[test]
fn checkpoint_identity_binds_binary_and_device_and_detects_replacement() {
    let dir = Temp::new();
    let path = dir.worker("residual");
    let mut a = CudaPcg::with_timeout(path.clone(), Duration::from_secs(1));
    let (g, b) = setup(&mut a);
    let id = a.checkpoint_identity().unwrap();
    assert!(id.contains("worker=") && id.contains("device_uuid"));
    let mut script = fs::read_to_string(&path).unwrap();
    script.push_str("\n# new binary identity\n");
    fs::write(&path, &script).unwrap();
    let mut bsolver = CudaPcg::with_timeout(path.clone(), Duration::from_secs(1));
    setup(&mut bsolver);
    assert_ne!(id, bsolver.checkpoint_identity().unwrap());
    let mut x = vec![0.; g.dofs()];
    a.solve(&b, &mut x, 1e-9, 3000).unwrap();
    assert!(a.warnings()[0].contains("CUDA_WORKER_CHANGED"));
    fs::write(path.with_extension("device"), "b".repeat(32)).unwrap();
    let mut c = CudaPcg::with_timeout(path, Duration::from_secs(1));
    setup(&mut c);
    assert_ne!(bsolver.checkpoint_identity(), c.checkpoint_identity());
}

#[test]
#[ignore = "requires GENDESIGN_CUDA_WORKER and a real CUDA GPU"]
fn real_gpu_updates_warm_starts_zero_rhs_and_repeatability() {
    let path = std::env::var_os("GENDESIGN_CUDA_WORKER").expect("worker path");
    let mut gpu = CudaPcg::with_timeout(path.into(), Duration::from_secs(30));
    let (g, b) = setup(&mut gpu);
    let mut cpu = JacobiPcg::new();
    setup(&mut cpu);
    let zero = vec![0.; g.dofs()];
    let mut first = None;
    for contrast in [1e-3, 1e-6, 1e-3] {
        let scales: Vec<_> = (0..g.cells())
            .map(|i| if i % 7 == 0 { contrast } else { 0.7 })
            .collect();
        gpu.update(&scales).unwrap();
        cpu.update(&scales).unwrap();
        let mut x = vec![vec![0.; g.dofs()], vec![0.; g.dofs()]];
        let stats = gpu.solve_many(&[&b, &zero], &mut x, 1e-9, 12000).unwrap();
        assert!(
            stats
                .iter()
                .all(|s| s.converged && s.relative_residual <= 1.1e-9)
        );
        assert!(x[1].iter().all(|x| *x == 0.));
        let mut expected = vec![0.; g.dofs()];
        cpu.solve(&b, &mut expected, 1e-9, 12000).unwrap();
        let rel = (x[0]
            .iter()
            .zip(&expected)
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f64>()
            / expected.iter().map(|x| x * x).sum::<f64>())
        .sqrt();
        assert!(rel < 1e-7, "{rel}");
        if contrast == 1e-3 {
            if let Some(ref first) = first {
                assert_eq!(&x[0], first);
            } else {
                first = Some(x[0].clone());
            }
        }
        gpu.solve_many(&[&b, &zero], &mut x, 1e-9, 12000).unwrap();
    }
    assert_eq!(gpu.info()["gpu_rhs_solved"], 12, "{}", gpu.info());
    assert_eq!(gpu.info()["cpu_rhs_solved"], 0);
    assert!(gpu.warnings().is_empty());
    println!("{}", gpu.info());
}
