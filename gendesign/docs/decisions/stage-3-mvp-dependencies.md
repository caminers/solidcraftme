# Stage 3 MVP dependencies: boolmesh, rayon, determinism

Status: owner decision recorded, 2026-10-29 (Stage 3 M0).
Context: [Stage 3 plan](../stage-3-plan.md), section "Architecture and code placement".

## Decisions

| Dependency | Version | Licence | Used by | When |
|---|---|---|---|---|
| `rayon` (+ `rayon-core`, `crossbeam-deque`, `crossbeam-epoch`, `crossbeam-utils`, `either`) | 1.12.0 (core 1.13.0) | MIT OR Apache-2.0 | `gendesign-topopt` | M1 (added) |
| `boolmesh` (+ `glam` 0.32.1) | `=0.2.2`, `default-features = false` | MPL-2.0 (glam: MIT OR Apache-2.0) | `gendesign-meshops`, behind `trait MeshBoolean` | M2 (not yet added) |

- **rayon is approved** and replaces the `std::thread::scope` fallback the plan named.
  Every parallel region runs inside a `rayon::ThreadPool` built with the CLI's
  `--threads N` (0 = all cores), so the CLI never uses the global pool implicitly.
- **boolmesh 0.2.2 is approved.** It is pure Rust and contains no `unsafe`. It is
  added in M2, when the exact-interface boolean is implemented; M1 writes blocky voxel
  parts and needs no boolean, so the M1 build carries no MPL-2.0 code. When added it
  is pinned exactly (`=0.2.2`) with default features off (its optional `bevy` feature
  pulls a large graph and is not wanted; its `rayon` feature may be enabled).
- No other new dependency is introduced. Our crates keep
  `unsafe_code = "forbid"` (workspace lint and `#![forbid(unsafe_code)]`).

## MPL-2.0 obligations (file-level copyleft)

MPL-2.0 applies per file. Using boolmesh unmodified as a crates.io dependency imposes
no licence change on our own files, which stay MIT OR Apache-2.0. Obligations:

1. **Notice.** Distributions of gendesign binaries that contain boolmesh must include
   the MPL-2.0 text and state that boolmesh source is available
   (https://github.com/komietty/boolmesh, crate `boolmesh` 0.2.2 on crates.io). Add it
   to the release dependency inventory (`scripts/audit-release-dependency-inventory.py`)
   when the dependency lands.
2. **Modified files stay MPL-2.0.** If we patch a boolmesh file (vendored copy or
   `[patch]`), that file stays under MPL-2.0 with its header, and our modified source
   of that file must be made available to recipients of the binary.
3. **No mixing inside a file.** Code we write must not be pasted into boolmesh files
   unless we accept it becoming MPL-2.0, and boolmesh code must not be copied into our
   MIT/Apache files. Keep the adapter (`MeshBoolean` impl) in our own file that only
   calls boolmesh's public API.
4. **Larger Work.** MPL-2.0 section 3.3 permits combining with our MIT/Apache code in
   one binary; nothing else is required of our files.

No GPL or LGPL TopOpt or MMA code is read or used (unchanged from the plan).

## Determinism policy

Results must be bit-identical for any thread count on the same machine and build:

- Element-wise kernels (SIMP, projection, filter, element energies, the 3x3 block
  preconditioner) write disjoint outputs and read in a fixed order.
- The matrix-free operator is a **node gather**: each output node sums the rows of its
  incident elements in a fixed (dz, dy, dx) order, so no two threads write one entry
  and there is no scatter/atomic.
- Every reduction (dot products, sums, volume) splits its input into fixed chunks of
  4096 entries independent of the thread count, sums each chunk sequentially, collects
  the partials in chunk order and sums them sequentially (`gendesign_topopt::par`).
  `max` reductions are order-independent.
- Load deposition and support selection are sequential (`BTreeMap` ordered).
- Test `deterministic_across_thread_counts` checks that 1 and 6 threads give
  bit-identical objective, compliance, volume and PCG-iteration histories and final
  designs. Different builds, CPUs or `CHUNK` values may differ in the last bits.

The future GMG and GPU backends (M1b, backlog) must follow the same rule or document
a looser one in the report.
