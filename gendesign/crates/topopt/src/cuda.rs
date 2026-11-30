//! Optional Linux CUDA process adapter. CPU remains the default and the verifier.
use crate::grid::StructuredGrid;
use crate::ke::Ke0;
use crate::operator::HexOperator;
use crate::solver::{SolveStats, SolverBackend, SolverKind};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const MAX_LINE: u64 = 16 * 1024;
const MAX_WORKER_BYTES: u64 = 128 << 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeviceIdentity {
    protocol_version: u32,
    precision: String,
    device: String,
    device_uuid: String,
    compute_capability: String,
    driver_version: u32,
    runtime_version: u32,
    cublas_version: u32,
}

impl DeviceIdentity {
    fn read(value: Value) -> Result<Self, String> {
        let id: Self = serde_json::from_value(value).map_err(|e| format!("CUDA_IDENTITY: {e}"))?;
        if id.protocol_version != 1
            || id.precision != "fp64"
            || id.device.is_empty()
            || id.device.len() > 256
            || id.device_uuid.len() != 32
            || !id.device_uuid.bytes().all(|b| b.is_ascii_hexdigit())
            || id.compute_capability.len() > 16
            || id.driver_version == 0
            || id.runtime_version == 0
            || id.cublas_version == 0
        {
            return Err("CUDA_IDENTITY_INVALID".into());
        }
        Ok(id)
    }
}

#[derive(Clone)]
struct Descriptor {
    path: PathBuf,
    hash: String,
    device: DeviceIdentity,
}

fn binary_hash(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| format!("CUDA_WORKER_READ: {e}"))?;
    if !meta.is_file() || meta.len() > MAX_WORKER_BYTES {
        return Err("CUDA_WORKER_FILE_LIMIT".into());
    }
    let mut f = File::open(path)
        .map_err(|e| format!("CUDA_WORKER_READ: {e}"))?
        .take(MAX_WORKER_BYTES + 1);
    let mut h = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    let mut count = 0;
    loop {
        let n = f
            .read(&mut buffer)
            .map_err(|e| format!("CUDA_WORKER_READ: {e}"))?;
        if n == 0 {
            break;
        }
        count += n as u64;
        if count > MAX_WORKER_BYTES {
            return Err("CUDA_WORKER_FILE_LIMIT".into());
        }
        h.update(&buffer[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}

/// Owned child with bounded protocol output and teardown, including failed handshakes.
struct Process {
    child: Child,
    input: Option<ChildStdin>,
    replies: Option<mpsc::Receiver<Result<Value, String>>>,
    readers: Vec<JoinHandle<()>>,
    diagnostic: Arc<Mutex<Vec<u8>>>,
}

impl Process {
    fn spawn(path: &Path, args: &[&std::ffi::OsStr]) -> Result<Self, String> {
        let mut child = Command::new(path)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("CUDA_WORKER_START: {e}"))?;
        let input = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let (tx, rx) = mpsc::sync_channel(4);
        let diagnostic = Arc::new(Mutex::new(Vec::new()));
        let mut process = Self {
            child,
            input,
            replies: Some(rx),
            readers: Vec::new(),
            diagnostic,
        };
        let stdout = stdout.ok_or("CUDA_STDOUT_UNAVAILABLE")?;
        let reader = thread::Builder::new()
            .name("cuda-replies".into())
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                loop {
                    let mut line = Vec::new();
                    let result = (&mut reader)
                        .take(MAX_LINE + 1)
                        .read_until(b'\n', &mut line)
                        .map_err(|e| format!("CUDA_PROTOCOL_READ: {e}"))
                        .and_then(|_| {
                            if line.len() as u64 > MAX_LINE || line.last() != Some(&b'\n') {
                                return Err("CUDA_PROTOCOL_EOF_OR_LINE_LIMIT".into());
                            }
                            serde_json::from_slice(&line)
                                .map_err(|e| format!("CUDA_PROTOCOL_JSON: {e}"))
                        });
                    let failed = result.is_err();
                    if tx.send(result).is_err() || failed {
                        break;
                    }
                }
            })
            .map_err(|e| format!("CUDA_READER_START: {e}"))?;
        process.readers.push(reader);
        let stderr = stderr.ok_or("CUDA_STDERR_UNAVAILABLE")?;
        let diagnostic = process.diagnostic.clone();
        process.readers.push(
            thread::Builder::new()
                .name("cuda-diagnostic".into())
                .spawn(move || {
                    let mut input = stderr.take(MAX_LINE);
                    let mut block = [0; 1024];
                    while let Ok(n) = input.read(&mut block) {
                        if n == 0 {
                            break;
                        }
                        if let Ok(mut bytes) = diagnostic.lock() {
                            bytes.extend_from_slice(&block[..n]);
                        } else {
                            break;
                        }
                    }
                })
                .map_err(|e| format!("CUDA_READER_START: {e}"))?,
        );
        Ok(process)
    }

    fn receive(&self, deadline: Instant) -> Result<Value, String> {
        if Instant::now() >= deadline {
            return Err("CUDA_OPERATION_TIMEOUT".into());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        let rx = self.replies.as_ref().ok_or("CUDA_READER_CLOSED")?;
        let result = rx.recv_timeout(remaining).map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => "CUDA_OPERATION_TIMEOUT".to_string(),
            mpsc::RecvTimeoutError::Disconnected => "CUDA_READER_CLOSED".to_string(),
        })?;
        result.map_err(|e| {
            let message = self
                .diagnostic
                .lock()
                .ok()
                .map(|s| String::from_utf8_lossy(&s).into_owned())
                .unwrap_or_default();
            format!("{e}: {message}")
        })
    }

    fn wait_success(&mut self, deadline: Instant) -> Result<(), String> {
        loop {
            if let Some(status) = self
                .child
                .try_wait()
                .map_err(|e| format!("CUDA_WAIT: {e}"))?
            {
                return if status.success() {
                    Ok(())
                } else {
                    Err(format!("CUDA_WORKER_EXIT: {status}"))
                };
            }
            if Instant::now() >= deadline {
                return Err("CUDA_OPERATION_TIMEOUT".into());
            }
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.input.take(); // EOF also stops a worker orphaned by its caller.
        self.replies.take(); // Unblock a reader waiting on the bounded channel.
        let _ = self.child.kill();
        let deadline = Instant::now() + Duration::from_secs(2);
        while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        // Readers finish after child pipe closure. Never block teardown on a damaged driver.
        for reader in self.readers.drain(..) {
            if reader.is_finished() {
                let _ = reader.join();
            }
        }
    }
}

fn discover(path: &Path, timeout: Duration) -> Result<Descriptor, String> {
    if !cfg!(target_os = "linux") {
        return Err("CUDA_PERSISTENT_REQUIRES_LINUX".into());
    }
    let path = path
        .canonicalize()
        .map_err(|e| format!("CUDA_WORKER_PATH: {e}"))?;
    let hash = binary_hash(&path)?;
    let deadline = Instant::now() + timeout.min(Duration::from_secs(15));
    let mut process = Process::spawn(&path, &[std::ffi::OsStr::new("--identity")])?;
    let device = DeviceIdentity::read(process.receive(deadline)?)?;
    process.wait_success(deadline)?;
    if binary_hash(&path)? != hash {
        return Err("CUDA_WORKER_CHANGED".into());
    }
    Ok(Descriptor { path, hash, device })
}

struct PrivateDir(PathBuf);
impl PrivateDir {
    fn create() -> Result<Self, String> {
        let path =
            std::env::temp_dir().join(format!("gendesign-cuda-{}", gendesign_contracts::id()));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder
            .create(&path)
            .map_err(|e| format!("CUDA_TEMP_DIR: {e}"))?;
        Ok(Self(path))
    }
}
impl Drop for PrivateDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Session {
    process: Process, // Stop the child before removing its private files.
    temp: PrivateDir,
    request: u64,
}

fn write_input(
    path: &Path,
    op: &HexOperator,
    rhs: &[&[f64]],
    x: &[Vec<f64>],
    rtol: f64,
    max_it: usize,
) -> Result<(), String> {
    let f = File::create_new(path).map_err(|e| format!("CUDA_INPUT_WRITE: {e}"))?;
    let mut out = BufWriter::new(f);
    let write = |out: &mut BufWriter<File>, bytes: &[u8]| {
        out.write_all(bytes)
            .map_err(|e| format!("CUDA_INPUT_WRITE: {e}"))
    };
    write(&mut out, b"GDCUI001")?;
    for n in [op.dims[0], op.dims[1], op.dims[2], rhs.len(), max_it] {
        write(&mut out, &(n as u64).to_le_bytes())?;
    }
    write(&mut out, &rtol.to_le_bytes())?;
    for v in op.ke.iter().flatten().chain(&op.scale) {
        write(&mut out, &v.to_le_bytes())?;
    }
    write(
        &mut out,
        &op.fixed.iter().map(|f| u8::from(*f)).collect::<Vec<_>>(),
    )?;
    for _ in 0..op.dofs() {
        write(&mut out, &0f64.to_le_bytes())?;
    }
    for (b, x) in rhs.iter().zip(x) {
        for v in b.iter().chain(x) {
            write(&mut out, &v.to_le_bytes())?;
        }
    }
    out.flush().map_err(|e| format!("CUDA_INPUT_WRITE: {e}"))
}

fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|e| format!("CUDA_OUTPUT_READ: {e}"))?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("CUDA_OUTPUT_READ: {e}"))?;
    if bytes.len() > limit {
        return Err("CUDA_OUTPUT_LIMIT".into());
    }
    Ok(bytes)
}

impl Session {
    #[allow(clippy::too_many_arguments)]
    fn solve(
        &mut self,
        descriptor: &Descriptor,
        op: &HexOperator,
        b: &[&[f64]],
        x: &[Vec<f64>],
        rtol: f64,
        max_it: usize,
        deadline: Instant,
    ) -> Result<(Vec<Vec<f64>>, Vec<SolveStats>), String> {
        if binary_hash(&descriptor.path)? != descriptor.hash {
            return Err("CUDA_WORKER_CHANGED".into());
        }
        self.request += 1;
        let input = self.temp.0.join(format!("input-{}.bin", self.request));
        if self.request > 1 {
            write_input(&input, op, b, x, rtol, max_it)?;
        }
        let hex: String = input
            .as_os_str()
            .as_encoded_bytes()
            .iter()
            .map(|v| format!("{v:02x}"))
            .collect();
        let stdin = self.process.input.as_mut().ok_or("CUDA_STDIN_CLOSED")?;
        writeln!(stdin, "SOLVE {hex}")
            .and_then(|_| stdin.flush())
            .map_err(|e| format!("CUDA_PROTOCOL_WRITE: {e}"))?;
        let mut started = false;
        loop {
            let event = self.process.receive(deadline)?;
            if event["request"].as_u64() != Some(self.request) {
                return Err("CUDA_REPLY_REQUEST_MISMATCH".into());
            }
            match event["op"].as_str() {
                Some("started") if !started => started = true,
                Some("solving") if started => {}
                Some("done") if started => {
                    if event["output"] != format!("solve-{}", self.request) {
                        return Err("CUDA_REPLY_OUTPUT_MISMATCH".into());
                    }
                    break;
                }
                _ => return Err("CUDA_REPLY_INVALID".into()),
            }
        }
        let output = self
            .temp
            .0
            .join("session")
            .join(format!("solve-{}", self.request));
        let stats: Value =
            serde_json::from_slice(&read_bounded(&output.join("stats.json"), 64 * 1024)?)
                .map_err(|e| format!("CUDA_STATS: {e}"))?;
        if stats["schema_version"] != 1
            || stats["backend"] != "cuda-fp64-block-jacobi-research"
            || stats["persistent"] != true
            || stats["request_index"].as_u64() != Some(self.request)
            || DeviceIdentity::read(stats["identity"].clone())? != descriptor.device
        {
            return Err("CUDA_STATS_IDENTITY_MISMATCH".into());
        }
        let cases = stats["cases"]
            .as_array()
            .filter(|a| a.len() == b.len())
            .ok_or("CUDA_STATS_CASES")?;
        let mut solutions = Vec::new();
        let mut verified = Vec::new();
        for (index, (rhs, case)) in b.iter().zip(cases).enumerate() {
            let bytes = read_bounded(&output.join(format!("solution-{index}.bin")), op.dofs() * 8)?;
            if bytes.len() != op.dofs() * 8 {
                return Err("CUDA_VECTOR_SIZE".into());
            }
            let solution: Vec<f64> = bytes
                .as_chunks::<8>()
                .0
                .iter()
                .map(|v| f64::from_le_bytes(*v))
                .collect();
            let iterations = case["iterations"]
                .as_u64()
                .filter(|i| *i <= max_it as u64)
                .ok_or("CUDA_STATS_ITERATIONS")? as usize;
            let reported = case["true_relative_residual"]
                .as_f64()
                .filter(|r| r.is_finite() && *r >= 0.0 && *r <= rtol)
                .ok_or("CUDA_STATS_RESIDUAL")?;
            if case["converged"] != true {
                return Err("CUDA_NOT_CONVERGED".into());
            }
            let residual = verify_solution(op, rhs, &solution, rtol)?;
            let _ = reported;
            solutions.push(solution);
            verified.push(SolveStats {
                iterations,
                relative_residual: residual,
                converged: true,
            });
        }
        fs::remove_file(input).map_err(|e| format!("CUDA_CLEANUP: {e}"))?;
        fs::remove_dir_all(output).map_err(|e| format!("CUDA_CLEANUP: {e}"))?;
        Ok((solutions, verified))
    }
}

fn verify_solution(op: &HexOperator, b: &[f64], x: &[f64], rtol: f64) -> Result<f64, String> {
    if x.iter().any(|v| !v.is_finite())
        || x.iter()
            .zip(&op.fixed)
            .any(|(x, fixed)| *fixed && *x != 0.0)
    {
        return Err("CUDA_SOLUTION_INVALID".into());
    }
    let norm = crate::par::dot(b, b).sqrt();
    if norm == 0.0 {
        return if x.iter().all(|v| *v == 0.0) {
            Ok(0.0)
        } else {
            Err("CUDA_ZERO_RHS_NONZERO_SOLUTION".into())
        };
    }
    let mut kx = vec![0.; x.len()];
    op.apply(x, &mut kx);
    let r: Vec<_> = b
        .iter()
        .zip(kx)
        .zip(&op.fixed)
        .map(|((b, k), fixed)| if *fixed { 0.0 } else { b - k })
        .collect();
    let rel = crate::par::dot(&r, &r).sqrt() / norm;
    if !rel.is_finite() || rel > 1.1 * rtol {
        return Err(format!("CUDA_CPU_RESIDUAL_REJECTED: {rel:e} > {rtol:e}"));
    }
    Ok(rel)
}

struct Setup {
    grid: StructuredGrid,
    frozen: Vec<bool>,
    fixed: Vec<bool>,
    ke: Ke0,
}

#[derive(Default)]
struct State {
    descriptor: Option<Descriptor>,
    session: Option<Session>,
    cpu: Option<Box<dyn SolverBackend>>,
    reason: Option<String>,
    identity: String,
    gpu_solves: usize,
    cpu_solves: usize,
}

/// Explicitly selected CUDA FP64 PCG, with CPU verification and permanent CPU fallback on error.
pub struct CudaPcg {
    worker: Option<PathBuf>,
    timeout: Duration,
    setup: Option<Setup>,
    op: Option<HexOperator>,
    state: Mutex<State>,
}

/// An explicit override wins, including an invalid path; never hide a bad override
/// by using a different worker. Packaged CLI/service binaries discover their sibling.
fn worker_path(
    explicit: Option<std::ffi::OsString>,
    executable: Option<PathBuf>,
) -> Option<PathBuf> {
    explicit.map(PathBuf::from).or_else(|| {
        let candidate = executable?.parent()?.join("gendesign-cuda-worker");
        candidate.is_file().then_some(candidate)
    })
}

impl Default for CudaPcg {
    fn default() -> Self {
        Self {
            worker: worker_path(
                std::env::var_os("GENDESIGN_CUDA_WORKER"),
                std::env::current_exe().ok(),
            ),
            timeout: Duration::from_secs(120),
            setup: None,
            op: None,
            state: Mutex::new(State::default()),
        }
    }
}

impl CudaPcg {
    /// Also used by lifecycle tests without changing process-global environment variables.
    pub fn with_timeout(worker: PathBuf, timeout: Duration) -> Self {
        Self {
            worker: Some(worker),
            timeout: timeout.clamp(Duration::from_millis(1), Duration::from_secs(3600)),
            ..Self::default()
        }
    }

    fn cpu(
        &self,
        state: &mut State,
        b: &[&[f64]],
        x: &mut [Vec<f64>],
        rtol: f64,
        max_it: usize,
    ) -> Result<Vec<SolveStats>, String> {
        let setup = self.setup.as_ref().ok_or("SOLVER_NOT_SET_UP")?;
        let op = self.op.as_ref().ok_or("SOLVER_NOT_SET_UP")?;
        if state.cpu.is_none() {
            let mut cpu = SolverKind::Auto.backend(op.scale.len());
            cpu.setup(&setup.grid, &setup.frozen, &setup.fixed, &setup.ke)?;
            state.cpu = Some(cpu);
        }
        let cpu = state.cpu.as_mut().ok_or("CUDA_CPU_FALLBACK_STATE")?;
        cpu.update(&op.scale)?;
        state.cpu_solves += b.len();
        cpu.solve_many(b, x, rtol, max_it)
    }
}

impl SolverBackend for CudaPcg {
    fn name(&self) -> &'static str {
        match self.state.lock() {
            Ok(s) if s.reason.is_some() => {
                s.cpu.as_ref().map_or("cpu-auto-fallback", |cpu| cpu.name())
            }
            _ => "cuda-fp64-block-jacobi",
        }
    }
    fn description(&self) -> String {
        format!(
            "{} (optional persistent CUDA FP64; CPU-verified, CPU auto fallback)",
            self.name()
        )
    }
    fn checkpoint_identity(&self) -> Option<String> {
        self.state.lock().ok().map(|s| s.identity.clone())
    }
    fn setup(
        &mut self,
        grid: &StructuredGrid,
        frozen: &[bool],
        fixed: &[bool],
        ke: &Ke0,
    ) -> Result<(), String> {
        if frozen.len() != grid.cells() {
            return Err("SOLVER_FROZEN_MASK_SIZE".into());
        }
        self.op = Some(HexOperator::new(grid, ke.k, fixed.to_vec())?);
        self.setup = Some(Setup {
            grid: grid.clone(),
            frozen: frozen.to_vec(),
            fixed: fixed.to_vec(),
            ke: ke.clone(),
        });
        let mut state = State::default();
        let hash = self
            .worker
            .as_ref()
            .and_then(|p| binary_hash(p).ok())
            .unwrap_or_else(|| "unavailable".into());
        let discovered = self
            .worker
            .as_ref()
            .ok_or_else(|| "CUDA_WORKER_UNCONFIGURED: install gendesign-cuda-worker beside gendesign or set GENDESIGN_CUDA_WORKER".to_string())
            .and_then(|p| discover(p, self.timeout));
        match discovered {
            Ok(descriptor) => {
                state.identity = format!(
                    "cuda-fp64-v1;fallback=cpu-auto;worker={};device={}",
                    descriptor.hash,
                    serde_json::to_string(&descriptor.device).map_err(|e| e.to_string())?
                );
                state.descriptor = Some(descriptor);
            }
            Err(error) => {
                state.identity =
                    format!("cuda-fp64-v1;fallback=cpu-auto;worker={hash};device=unavailable");
                state.reason = Some(error);
            }
        }
        if grid.dims().iter().any(|d| *d == 0 || *d > 128)
            || grid.cells() > 1_000_000
            || grid.nodes() > 2_000_000
        {
            state.reason = Some("CUDA_GRID_LIMIT: using CPU".into());
        }
        *self.state.get_mut().map_err(|_| "CUDA_STATE_POISONED")? = state;
        Ok(())
    }
    fn update(&mut self, scales: &[f64]) -> Result<(), String> {
        let op = self.op.as_mut().ok_or("SOLVER_NOT_SET_UP")?;
        if scales.len() != op.scale.len() || scales.iter().any(|s| !s.is_finite() || *s <= 0.0) {
            return Err("SOLVER_SCALE_INVALID".into());
        }
        op.scale.copy_from_slice(scales);
        if scales.iter().any(|s| *s > 1.0) {
            let state = self.state.get_mut().map_err(|_| "CUDA_STATE_POISONED")?;
            state.reason = Some("CUDA_SCALE_RANGE: using CPU".into());
            state.session.take();
        }
        Ok(())
    }
    fn solve(
        &self,
        b: &[f64],
        x: &mut [f64],
        rtol: f64,
        max_it: usize,
    ) -> Result<SolveStats, String> {
        let mut vectors = vec![x.to_vec()];
        let stats = self.solve_many(&[b], &mut vectors, rtol, max_it)?;
        let solution = vectors.first().ok_or("CUDA_SOLUTION_MISSING")?;
        x.copy_from_slice(solution);
        stats
            .first()
            .copied()
            .ok_or_else(|| "CUDA_STATS_MISSING".into())
    }
    fn solve_many(
        &self,
        b: &[&[f64]],
        x: &mut [Vec<f64>],
        rtol: f64,
        max_it: usize,
    ) -> Result<Vec<SolveStats>, String> {
        let op = self.op.as_ref().ok_or("SOLVER_NOT_SET_UP")?;
        if b.len() != x.len()
            || b.is_empty()
            || b.iter()
                .zip(x.iter())
                .any(|(b, x)| b.len() != op.dofs() || x.len() != op.dofs())
        {
            return Err("SOLVER_VECTOR_SIZE".into());
        }
        if !rtol.is_finite()
            || rtol <= 0.0
            || max_it == 0
            || b.iter().zip(x.iter()).any(|(b, x)| {
                b.iter().chain(x).any(|v| !v.is_finite())
                    || b.iter()
                        .zip(x)
                        .zip(&op.fixed)
                        .any(|((b, x), fixed)| *fixed && (*b != 0.0 || *x != 0.0))
            })
        {
            return Err("SOLVER_INPUT_INVALID".into());
        }
        let mut state = self.state.lock().map_err(|_| "CUDA_STATE_POISONED")?;
        if b.len() > 8 || !(1e-12..=1e-2).contains(&rtol) || max_it > 100_000 {
            state.reason = Some("CUDA_SOLVE_LIMIT: using CPU".into());
            state.session.take();
        }
        if state.reason.is_none() {
            let gpu = (|| {
                let descriptor = state.descriptor.clone().ok_or("CUDA_DESCRIPTOR_MISSING")?;
                let deadline = Instant::now() + self.timeout;
                if state.session.is_none() {
                    if binary_hash(&descriptor.path)? != descriptor.hash {
                        return Err("CUDA_WORKER_CHANGED".into());
                    }
                    let temp = PrivateDir::create()?;
                    let input = temp.0.join("input-1.bin");
                    write_input(&input, op, b, x, rtol, max_it)?;
                    let output = temp.0.join("session");
                    let process = Process::spawn(
                        &descriptor.path,
                        &[
                            std::ffi::OsStr::new("--persistent"),
                            input.as_os_str(),
                            output.as_os_str(),
                        ],
                    )?;
                    let ready = process.receive(deadline)?;
                    if ready["op"] != "ready"
                        || ready["protocol_version"] != 1
                        || DeviceIdentity::read(ready["identity"].clone())? != descriptor.device
                        || binary_hash(&descriptor.path)? != descriptor.hash
                    {
                        return Err("CUDA_READY_IDENTITY_MISMATCH".into());
                    }
                    state.session = Some(Session {
                        process,
                        temp,
                        request: 0,
                    });
                }
                state.session.as_mut().ok_or("CUDA_SESSION_MISSING")?.solve(
                    &descriptor,
                    op,
                    b,
                    x,
                    rtol,
                    max_it,
                    deadline,
                )
            })();
            match gpu {
                Ok((solutions, stats)) => {
                    x.clone_from_slice(&solutions);
                    state.gpu_solves += b.len();
                    return Ok(stats);
                }
                Err(error) => {
                    state.reason = Some(error);
                    state.session.take();
                }
            }
        }
        self.cpu(&mut state, b, x, rtol, max_it)
    }
    fn apply(&self, x: &[f64], y: &mut [f64]) {
        if let Some(op) = &self.op {
            op.apply(x, y);
        }
    }
    fn element_energies(&self, x: &[f64], out: &mut [f64]) {
        if let Some(op) = &self.op {
            op.element_energies(x, out);
        }
    }
    fn info(&self) -> Value {
        match self.state.lock() {
            Ok(s) => {
                json!({"requested_backend":"cuda-fp64-block-jacobi","actual_backend":s.cpu.as_ref().map(|cpu|cpu.name()).unwrap_or(if s.reason.is_some() { "cpu-auto-fallback" } else { "cuda-fp64-block-jacobi" }),"worker_sha256":s.descriptor.as_ref().map(|d|&d.hash),"device":s.descriptor.as_ref().map(|d|&d.device),"gpu_rhs_solved":s.gpu_solves,"cpu_rhs_solved":s.cpu_solves,"fallback_reason":s.reason,"cpu_fallback_info":s.cpu.as_ref().map(|c|c.info()),"analysis_admitted":false})
            }
            Err(_) => json!({"error":"CUDA_STATE_POISONED"}),
        }
    }
    fn warnings(&self) -> Vec<String> {
        match self.state.lock() {
            Ok(s) => {
                let mut warnings: Vec<_> = s
                    .reason
                    .iter()
                    .map(|r| format!("CUDA_CPU_FALLBACK: {r}; CPU auto solver used"))
                    .collect();
                if let Some(cpu) = &s.cpu {
                    warnings.extend(cpu.warnings());
                }
                warnings
            }
            Err(_) => vec!["CUDA_STATE_POISONED".into()],
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn packaged_worker_discovery_keeps_explicit_override_authoritative() {
        let dir = PrivateDir::create().unwrap();
        let cli = dir.0.join("gendesign");
        assert!(worker_path(None, Some(cli.clone())).is_none());
        let worker = dir.0.join("gendesign-cuda-worker");
        fs::write(&worker, b"fixture").unwrap();
        assert_eq!(worker_path(None, Some(cli.clone())), Some(worker));
        let missing = dir.0.join("missing");
        assert_eq!(
            worker_path(Some(missing.clone().into_os_string()), Some(cli)),
            Some(missing)
        );
        assert!(worker_path(None, None).is_none());
    }
}
