# Optional CUDA solver experiment

This is an out-of-process FP64 block-Jacobi PCG research worker for the existing
Hex8 operator. The default application solver remains CPU; the opt-in adapter below leaves host pins,
material admission, retained native captures and print-test design unchanged. No Cargo
dependency or Rust FFI is added. Synthetic stiffness tensors are numerical
fixtures, not calibrated materials. This is the first GPU investigation under
Stage 3 M5; a production GPU backend remains unfinished.

The [2026-11-16 evidence](../../outputs/topopt-cuda/20261116-fp64-final/README.md)
records the three-grid parity suite, repeated-run checks, rejection controls,
CUDA memcheck, timings and limitations.

Acceptance criteria (declared before running the harness): operator, unscaled
element energy, and block inverse relative L2 errors at most 1e-12; displacement
relative L2 at most 1e-6; compliance relative error at most 1e-7; independently
recomputed CPU true relative residual at most 1.1e-9 for a requested 1e-9 solve;
energy/work relative error at most 1e-7. Zero reference norms use absolute error.
Fixed solution DOFs must be exactly zero. Each repeated GPU solution must have
identical bytes on the same device/build. CPU/GPU bit identity is not required:
cuBLAS dot reductions differ from Rust's fixed-chunk reductions.

The harness covers heterogeneous density scales, fully coupled anisotropic SPD
stiffness, partial supports, cold and warm starts, and a zero RHS with nonzero
initial displacement. It also requires rejection of malformed inputs, an existing
destination, and a deliberately corrupted solution. These checks are bounded
numerical diagnostics, not optimizer convergence or physical qualification.

Build and run from the repository root (adapt the GPU architecture to the device):

```sh
cargo build --release --locked -p gendesign-topopt --example cuda_fixture
mkdir -p .work/cuda-topopt
/usr/local/cuda-13.0/bin/nvcc -O3 -std=c++17 -arch=sm_120 --fmad=false -ccbin /usr/bin/g++-14 benchmarks/topopt-cuda/worker.cu -lcublas -o .work/cuda-topopt/worker
python3 scripts/test-topopt-cuda.py --worker .work/cuda-topopt/worker --output outputs/topopt-cuda/NEW_RUN
```

The worker uses the installed CUDA SDK and [cuBLAS v2 FP64 dot API](https://docs.nvidia.com/cuda/archive/13.0.0/cublas/index.html).
Kernels gather contributions with one writer per node, in the CPU's element
order; no floating-point scatter atomics are used. The default worker is a fresh process
per run. Timings distinguish parsing, CUDA context/allocation/transfer setup,
diagonal update and solve. CPU timings use four Rayon threads. Neither these
small systems nor solve-only timing establish optimizer speedup. CUDA absence,
allocation failure and nonconvergence fail the experiment explicitly; the
standalone worker exits with an error. The application adapter falls back to CPU.

Input format `GDCUI001`: eight magic bytes, five little-endian u64 values
(nx, ny, nz, cases, maximum iterations), one f64 tolerance, 576 row-major f64
element stiffness entries, nx*ny*nz f64 scales, 3*(nx+1)*(ny+1)*(nz+1) u8
fixed flags, that many f64 probe values, then RHS and initial displacement f64
vectors for each case. Output vectors are little-endian f64 with exact sizes
checked by the Rust verifier. Dimensions are limited to 128 per axis, one million
cells, two million nodes and eight cases. The worker refuses existing output
directories and bounds estimated allocations to 75% of free VRAM. A failed run
may leave partial outputs; only a zero exit plus a fully parsed stats receipt and
independent verification count as success.

## Persistent research sessions (2026-11-29)

The Linux worker also supports a persistent session. It initializes CUDA,
allocates device buffers and uploads KE0/support flags once. Each request can
change density scales, RHS vectors, initial guesses, tolerance, iteration budget
and the diagnostic probe. Grid dimensions, exact stiffness bytes and support flags
must match the initial input. A mismatch terminates the session before creating
the new result directory; already completed results remain untouched.

```sh
python3 scripts/test-topopt-cuda-session.py \
  --worker .work/cuda-topopt/worker \
  --output outputs/topopt-cuda/NEW_SESSION_RUN
```

Start the worker with `worker --persistent INPUT_BIN NEW_SESSION_DIR`. The initial
input establishes the system identity; it does not run a solve. Keep stdin open
until a request finishes. Commands are bounded ASCII lines:

- `SOLVE HEX_PATH`: the input file path encoded as hexadecimal filesystem bytes.
  Paths may include spaces and UTF-8; decoded control characters are refused.
  The same `GDCUI001` file format and numerical limits apply to every update.
- `QUIT`: close an idle session successfully. EOF while idle also closes it.

Stdout contains one JSON object per line: `ready` (protocol version 1), then
`started`, an optional `solving` event after the first case's first iteration is
launched, and `done` after files and the stats receipt are closed. `done` names
`solve-N` under the newly created session directory. The worker chooses these
names and refuses existing destinations. A request is accepted only after its
matching `done` and independent numerical verification; partial files are not a
completed result. Sessions allow at most 10,000 requests, commands at most 8,200
bytes excluding newline, and decoded paths at most 4,096 bytes.

Closing the parent's stdin pipe during a solve cancels it at the next PCG
iteration boundary. This also handles actual parent-process death. SIGTERM stops
the process directly. Cancellation does not emit `done`; partial outputs remain
for diagnosis. GPU calls already in progress may delay shutdown. The harness
uses a separate bounded timeout and kills a worker that does not stop. These are
research-worker lifecycle checks, not application job supervision.

The [persistent-session evidence](../../outputs/topopt-cuda/20261129-persistent-final/report.json)
checks A→B→A density updates at each of three grid sizes, the unchanged CPU parity
thresholds above, exact GPU repeat bytes and one-shot/session agreement. It also
checks system-identity rejection, malformed commands, no-clobber behavior,
termination, pipe closure and actual parent death during computation. Context
startup and request timings are separate; they do not establish optimizer speedup.

The application adapter below adds solver selection, CPU fallback, small-service
cancellation/resume validation and checkpoint identity. Remaining work includes broader
service resource qualification, portable distribution,
GMG or mixed-precision preconditioning, and larger-problem optimizer
performance. The desktop default remains CPU. The historical
PERF-PLAN reference has no matching file in this workspace; this document scopes
the experiment actually implemented.

## Opt-in application adapter (2026-11-29)

Build the worker as above and use an absolute path:

```sh
GENDESIGN_CUDA_WORKER="$PWD/.work/cuda-topopt/worker" \
  target/debug/gendesign generate --spec SPEC.json --out NEW_DIR --solver cuda --threads 2
```

`"solver":"cuda"` in a spec also selects it. Service generation requests accept
`settings.solver="cuda"`; the service must inherit `GENDESIGN_CUDA_WORKER`.
The desktop's normal CPU selection is unchanged. Each backend owns a private
0700 temporary directory, a bounded JSON protocol reader and one persistent
child; results are committed only after every RHS passes CPU verification.
Timeout, missing CUDA/worker, changed identity, malformed output, invalid vectors
and nonconvergence discard the GPU session and use CPU `auto`. Reports expose
`CUDA_CPU_FALLBACK`, actual backend and solve counts. The independent CPU true
residual limit is 1.1 times the requested tolerance. Cleanup kills and reaps the
child, including failed handshakes. Parent death closes stdin; the CUDA worker
checks for closure inside PCG iterations. Normal cancellation remains at optimizer
iteration boundaries, with the existing service grace-period/kill behavior.

`worker --identity` reports the protocol/FP64 identity, GPU UUID and name, compute
capability, driver/runtime and cuBLAS versions. These plus the executable SHA-256
and CPU fallback policy bind CUDA checkpoints; the adapter rechecks the executable
before every request and verifies the ready/stats identities. An unavailable or
changed worker/device refuses a previously GPU-bound resume. Resume solves start
cold, as with CPU checkpoints. This source change also changes the optimizer
source hash, so older checkpoints require their original build; retained evidence
is not rewritten.

This remains nominal numerical generation. The local package and desktop selector
are described below; portable distribution, broader performance/resource
qualification and GMG/mixed precision remain open. A small service generation, cancellation, backend-identity refusal and
resume have passed under the existing 16 GiB virtual-memory limit; larger
workloads are not qualified by that check. Small grids can be slower than CPU due to process/transfer/verification
cost. See `outputs/topopt-cuda/20261129-adapter` for application validation.

## Local runtime and desktop selection

Build a new runtime directory with the CUDA SDK and Rust installed:

```sh
python3 scripts/build-topopt-cuda-runtime.py --output .work/my-cuda-runtime --arch sm_120
python3 scripts/build-topopt-cuda-runtime.py --output .work/my-cuda-runtime --verify-only
.work/my-cuda-runtime/bin/gendesign serve .work/my-service-state
```

The build retains commands, source and executable hashes, original worker source
and project licences. Verification detects changed files and symlink substitutions;
existing destinations are refused. CUDA runtime/cuBLAS libraries and the NVIDIA
driver remain external requirements. This is a local machine build, not a portable
or approved distribution. The default architecture is the RTX 5070 Ti's `sm_120`;
choose a matching architecture for another GPU.

The CLI and service find `gendesign-cuda-worker` beside their own executable when
no `GENDESIGN_CUDA_WORKER` is set. An explicit override always wins, including an
invalid path, so a configuration error remains visible as CPU fallback.

In the integrated desktop, scroll to **Make a part → Print and strength → Compute
with** and choose **NVIDIA GPU (CUDA)**. Automatic CPU remains the default. The
choice is saved in the study through `study.generation_options`, supports undo/redo,
and reaches the service as `settings.solver`. A service using the packaged runtime
can discover its worker automatically. Existing open windows need the updated
host binary to show the control. A GPU failure continues on CPU and appears in the
outcome warnings; the generation report records actual GPU and CPU solve counts.
The viewport keeps its existing graphics renderer; this setting chooses the
linear solver used by generation.

Desktop and packaged-service validation is retained in
`outputs/topopt-cuda/20261129-desktop`.
