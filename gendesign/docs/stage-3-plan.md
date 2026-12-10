# Stage 3: first 3D generation

Status: M1-M4 built; M5 partially built, physical print/load validation pending  
Planned: 2026-10-29  
Scope: density-based 3D topology optimization of load-bearing PLA parts for a
Creality Ender-3 S1, with exact preserved interfaces and a nominal strength check.
This follows the [design-first pivot](decisions/design-first-pivot-20261029.md). Where
the pivot conflicts with the [architecture](architecture.md) Stage 3 row (which
names a constant-thickness reference and convergence gates), the pivot wins: parts
are fully 3D, and proving correctness takes a few proportionate checks plus real
prints, not a verification programme.

## Required outcome

The owner models a part in SolidCraft, as separate bodies:

- a design space;
- preserved bodies (bosses, pads, mating plates), with their holes already cut;
- obstacle bodies (bolt shanks, heads and tool access, mating-part envelopes).

The owner then picks the load and support faces, a build orientation and a material
preset. The tool returns an STL/3MF that:

1. **Fits.** Every preserved face, bolt hole and mating face matches the CAD within
   the tessellation chord (0.005 mm), and no material lies inside an obstacle.
   Bolts drop in and mating faces sit flush.
2. **Does not break.** A rough strength check passes with SF ≥ 4 (configurable 3-4)
   on datasheet or published PLA strength, with a Z (interlayer) knockdown. If the
   check fails, the tool adds material and reruns automatically, or it says
   plainly why it failed.
3. **Is stiff enough, roughly.** Ballpark compliance and maximum displacement are
   reported for each load case and labelled F0/F1-nominal, never "calibrated".
4. **Prints.** The part fits 220x220x270 mm and sits on the bed. Members are wide
   enough for a 0.4 mm nozzle. A print recipe and a support/overhang report come
   with it.

Acceptance is physical: the owner prints the part, bolts it in and loads it with
its real service load. No lab.

## Approach

- Use a structured cubic-voxel grid in the **printer frame** (Z = build direction).
  The orthotropic PLA axes then match the grid axes, so one 24x24 element matrix
  (KE0) serves every element. That makes a matrix-free operator and geometric
  multigrid cheap.
- Use SIMP (p = 3, Emin = 1e-6·E0), a density filter with the radius in mm,
  Heaviside projection with β continuation, and OC. These are licence-free textbook
  methods (top88, top3d).
- Preserve cells are fixed solid and obstacle cells fixed void during optimization.
  Afterwards, exact mesh booleans against the host's fine tessellations give
  `((TO ∩ DesignSpace) ∪ Preserve) − Obstacles`. **Exactness comes from the
  boolean, not from the voxels.**
- Re-voxelize the final booleaned mesh, run one reanalysis, then the nominal
  strength check.
- Work in new crates, run in-process from the CLI first, and add the host panel and
  service worker once a real part has been printed.

## Architecture and code placement

Another agent is editing `crates/` concurrently. Through M3, **no existing crate is
modified**: new code reads only public API.

| Location | Contents |
|---|---|
| `crates/topopt` (new, `gendesign-topopt`) | `grid` (StructuredGrid, `CellClass {Design, Preserve, Obstacle, Outside}`), `classify` (scanline parity per (j,k) row, half-cell offset, deterministic tie-break), `bc` (faces/selectors to nodes, force/moment report), `material`, `ke` (independent 2x2x2 Gauss Hex8 KE0 and centroid B), `operator` (matrix-free node-gather, deterministic for any thread count), `solver` (SolverBackend, Jacobi-PCG, `mg`), `filter`, `projection`, `oc`, `optimize` (loop, history, checkpoints), `extract`, `strength`, `report`, `vti` |
| `crates/meshops` (new, `gendesign-meshops`) | `TriMesh` with per-triangle tags, `trait MeshBoolean` with a boolmesh backend, weld, binary STL and 3MF writers, decimation, checks (manifold, components, volume, bbox, area by tag, tagged-face Hausdorff, obstacle overlap) |
| `apps/gendesign-cli` | `generate --spec S --out DIR [--threads N]`, `material-preset --list/--show`, `material-tune-beam`, `check-part --spec S --stl FILE` |
| Root `Cargo.toml` | add both crates to `members` (Cargo.toml:3) |
| M4 only | `crates/contracts/src/generation.rs`, `AnalysisPurpose::Generation`, `crates/service` generation runs, worker binary, host overlay panel |

Stage 2 API read: `fem::solve` / `solve_block_with` and `HexMesh` / `ElasticCase`
(crates/analysis/src/fem.rs:698, 708), `geometry::inspect_3mf`
(crates/analysis/src/geometry.rs:62), and `OrthotropicElastic::part_stiffness`
(crates/analysis/src/lib.rs:64, 182). `fem::strain_matrix` is private (fem.rs:152),
so `topopt::ke` computes KE0 independently, and test T1 shows the two agree.

New dependencies: `boolmesh = "=0.2.2"` (pure Rust, MPL-2.0) in meshops. The threads
are `std::thread::scope` unless rayon is approved. Both choices go in one decision
record, `docs/decisions/stage-3-mvp-dependencies.md`, which also covers MPL-2.0
file-level obligations.

### Data flow of one `generate` run

1. **Spec.** Meshes per role (STL, or 3MF object ids from a host face-tagged
   capture), load cases `{name, weight, loads[{region, force_n}],
   supports[{region, dofs}]}`, material preset, orientation, `voxel_mm`,
   `min_feature_mm`, volume fraction and SF. Regions are face tags or geometric
   selectors on preserve-body triangles (cylinder wall, plane patch, box).
2. **Intake and validation.** Each mesh is closed and welded. Preserve ∩ obstacle
   is empty. Every load and support face lies on a preserve body.
3. **Orientation.** Meshes and load vectors are rotated into the printer frame,
   placed at z = 0 and centred on the bed.
4. **Grid.** A uniform box over design space ∪ preserve, plus padding, with each axis
   padded to a multiple of 2^L for multigrid.
   - Preserve: a cell whose centre or any corner is inside a preserve body
     (conservative, so thin features survive), plus a collar of about one filter
     radius of design cells seeded at ρ = 1.
   - Obstacle: inside an obstacle dilated by one voxel plus the filter radius, frozen
     at ρ = 0.
   - Outside: also frozen at ρ = 0.
   - Frozen-void cells stay in the grid at Emin, so the grid stays uniform for
     multigrid, and they are removed only in reanalysis.
5. **Boundary conditions.**
   - Loads: each face's area share of force is deposited trilinearly onto nearby
     active nodes. This conserves total force exactly. The moment error is reported.
   - Supports: fix the selected DOFs of nodes within one voxel of the support faces.
6. **Optimize.** Per iteration: filter, project, SIMP, a warm-started solve per load
   case, sensitivities, the filter/projection chain rule, OC with volume bisection on
   the projected field, and a history row. A checkpoint is written every 10
   iterations.
7. **Extract.**
   - Nodal density, then marching tetrahedra at 0.5 (Kuhn 6-tet split), which is
     watertight by construction.
   - About 10 passes of Taubin smoothing, with vertices near preserve or obstacle
     regions locked.
   - QEM decimation to at most 300k triangles.
8. **Boolean and checks.** See the exact-interface strategy below.
9. **Reanalysis and strength.** See the strength check below. On failure the run is
   bumped, warm-started and repeated, at most 3 times.
10. **Output.**
    - `part.stl` (binary, mm, printer frame, on the bed) and `part.3mf`;
    - `density.vti` and `stress.vti` for ParaView;
    - `history.json`, `report.json` with a short text summary, and
      `spec.resolved.json`.

## Material model

`MaterialPreset { source: datasheet | published_nominal | kitchen_table_tuned,
E_xy, E_z, nu_xy, nu_xz, G_xy, G_xz, S_xy, S_xy_comp?, S_z, S_zshear, z_knockdown,
safety_factor, label }`. It maps to `OrthotropicElastic` with E1 = E2 = E_xy,
E3 = E_z, and identity material axes, because the voxels are already in the printer
frame.

**`pla-nominal-v1`, the default published-nominal preset:**

| Quantity | Value | Basis |
|---|---|---|
| E_xy | 2.3 GPa | Prusament PLA TDS, printed, 2.3 ± 0.1 GPa (https://filament2print.com/en/pla/3454-prusament-pla.html) |
| E_z | 0.85·E_xy | nominal knockdown |
| ν | 0.35 | nominal; G = E/(2(1+ν)) |
| S_xy | 40 MPa | conservative against the TDS value of 51 MPa |
| S_z, S_zshear | 0.5·S_xy = 20 MPa | FFF Z strength is commonly 50-75% lower (https://impact.ornl.gov/en/publications/z-pinning-approach-for-3d-printing-mechanically-isotropic-materia/) |
| SF | 4 | 0.5 is the optimistic end of that range |
| Density | 1.24 g/cm³ | nominal, for mass |

- **Datasheet preset.** The owner enters E and tensile strength, plus Z values if the
  datasheet gives them. The rule is always S_z = min(datasheet Z, z_knockdown·S_xy).
  A datasheet column labelled "vertical/xz" is usually not interlayer tension; the
  CLI warns about this.
- **Kitchen-table tuning.** `material-tune-beam` fits δ = FL³/(3EI) by least squares
  over several weights.
  - A flat beam scales E_xy and G_xy; an upright beam scales E_z and G_xz.
  - Tuning may lower a strength allowable but never raises one.
  - The result is labelled `kitchen_table_tuned`.
- **Assumption printed in every report.** The part is modelled as solid plastic:
  slice at 100% infill, or with enough walls that members are all-wall, at 0.2 mm
  layers. Sparse infill invalidates the numbers.

## Exact-interface strategy

Modelling convention (CLI help, later the UI):

- Interfaces are preserve bodies with their holes cut.
- Every bolt and mating envelope is an obstacle body.
- **Clearances are modelled in CAD**, for example an M5 hole drawn at 5.4-5.5 mm. The
  tool reproduces CAD exactly and does not compensate for FDM shrinkage.

**During optimization:** preserve cells are solid and classified conservatively, so
the optimizer has to connect to every boss. Dilated obstacles are void, so no
material grows into them.

**After extraction:** `M = (((M_to ∩ DesignSpace) − KeepOuts) ∪ ⋃Preserve) − ⋃Obstacles`
(KeepOuts clear hole walls and bores; see `crates/topopt/SPEC.md`), computed
by boolmesh against host tessellations at a 0.005 mm chord, welded, with face tags
carried through. The intersect trims voxel spill outside the envelope. The final
subtract removes any spill into bolt or mating volumes. In the host-inventory spike,
boolmesh handled 2.56M input triangles in 7.3 s with a manifold result and hole
vertices within the chord
(.work/stage3-plan-20261029/host-inventory/ws/spike/src/meshbool.rs). The host's
`faceted_boolean` fails above about 6-8k triangles and is not used. boolmesh sits
behind `MeshBoolean`, so manifold3d can replace it if a C++ dependency is ever
approved.

**Checks.** If any check fails, no STL is written:

- (a) The output is closed and manifold, verified by a round trip through
  `inspect_3mf`.
- (b) The output is one connected component. Fragments under 0.5% of volume are
  dropped with an explicit warning; larger ones fail.
- (c) Every interface face (hole walls, mating faces, bed faces) stays exposed, with
  area within 1e-4 relative and a tagged-triangle Hausdorff distance at or below the
  chord.
- (d) Overlap volume with each obstacle is effectively zero.
- (e) The part fits the build volume.

The report states the measured maximum interface deviation.

## Strength check

The strength check is a deliberately rough "won't break" screen, not a stress
verification.

1. Re-voxelize the final booleaned mesh in the printer frame, using centre-inside
   cells, binary density and no SIMP. Use voxel h, or h/2 if that stays at or under
   about 1.5M cells. Reapply the boundary conditions from the same face definitions
   and solve to rtol 1e-8. Void cells get a negligible stiffness (1e-12, not Emin;
   M3 review: at Emin the void skin carried most of the load of slender parts).
2. Compute centroid stress σ = C·B·u per cell, then average it over a sphere of
   radius min(max(r_filter, 2h), local wall thickness / 8) to damp stair-step peaks
   without averaging bending away across a thin wall (M3 review; SPEC.md has the rule).
3. Report cells within 2h of load or support patches separately as **contact zone**,
   with a bolt-bearing check F/(d·t) ≤ S_xy/SF on cylindrical supports.
4. Apply the criteria everywhere else, taking the **maximum** over cells and load
   cases (not a percentile):
   - in-plane: max(von Mises, max principal tension) ≤ S_xy/SF;
   - interlayer: (⟨σ_zz⟩₊/S_z)² + (τ_z/S_zshear)² ≤ 1/SF², where
     τ_z = √(τ_xz² + τ_yz²).
5. **Auto-strengthen** if SF_achieved < SF_target:
   - set vf ← min(vf·(SF_target/SF_achieved)^0.7, 1.5·vf, 1), warm-start and rerun;
   - stop after 3 attempts, then FAIL with the governing location and mode, plus a
     hint (re-orient so primary tension lies in XY, or enlarge the design space).
6. **Sanity flag.** If reanalysis compliance differs from the optimizer's by more
   than 30%, the candidate is flagged. That catches disconnection or collapse that the
   Emin floor hid. A loaded piece not connected to a support, or more than 5% of the
   load reacting on pinned void nodes, blocks a pass outright (M3 review).
7. **Warnings, not modelled.** Service temperature above 40 °C (PLA Tg is about
   55-60 °C), long-duration loads (creep), bolt preload crushing PLA (use washers),
   and slender compression members (buckling).

## Printability (Ender-3 S1)

- **Build volume.** The oriented bounding box must be at most 210x210x260 mm (bed
  minus a 5 mm margin). This is checked on the spec and on the output, and the part
  is centred at (110, 110).
- **Minimum feature.** r_filter ≥ max(1.5h, 0.8 mm). The default gives members of
  about 3-4 mm, which is at least 7 lines at 0.42 mm. A distance-transform thickness
  histogram flags walls under 1.2 mm. Preserved features are reproduced as modelled.
- **Overhangs** are reported, not constrained: downward area steeper than 45°,
  bed-contact area (with a warning under about 150 mm²), and horizontal holes over
  8 mm (bridging or teardrop needed). A Langelaar 45° filter is backlog.
- **Orientation hints.** Prefer hole axes vertical, mating faces on the bed or
  vertical, and primary tension in XY.
- **Recipe written with each part.** PLA, 0.4 mm nozzle, 0.2 mm layers, 4 walls, 100%
  infill, supports per the overhang report. The report also gives mass and a crude
  print-time estimate (volume ÷ 8-10 mm³/s). Slicing is manual.

## Solver backend seam

```text
trait SolverBackend {
    setup(grid, frozen_mask, fixed_dofs, KE0);
    update(rho_phys);                       // per TO iteration
    solve(rhs[], x0[], rtol, max_it) -> (u[], iters, rel_res);
}
```

- **Jacobi-PCG** (M1). Matrix-free with a 3x3 block-Jacobi preconditioner. This is
  the first implementation, the fallback and the reference for small fixtures.
- **CPU GMG-PCG** (M1b, **done 2026-10-29**; `crates/topopt/src/gmg.rs`).
  - 2x element coarsening with **element-Galerkin** coarse operators: each coarse
    element is Σ s_i·Pᵢᵀ Zᵢ KE0 Zᵢ Pᵢ, built from precomputed child sub-matrices.
    Rediscretizing averaged densities smears thin members under SIMP contrast.
  - Chebyshev-Jacobi smoother and a dense Cholesky coarsest level of about 5k DOF or
    fewer.
  - fp32 V-cycle with fp64 outer CG vectors and residuals.
  - **As built** (after the M1b numerics and performance reviews). Odd axes round up.
    Coarse operators are built and kept in FP64 (packed). Only the 27-point smoothing
    stencils are FP32, because FP32 coarse matrices made weakly held parts indefinite on
    the coarsest level. A coarse DOF is pinned only when it is fixed everywhere;
    injection cost up to 8x more iterations on the camera bracket.
    - Smoothing is Chebyshev degree 2 on the fine level and 4 on coarse levels, on 3x3
      block Jacobi. The fine level uses the guaranteed element bound
      λmax(blockdiag(KE0)⁻¹KE0); coarse levels use warm power iterations × 1.3.
    - The coarsest level is a *banded* FP64 Cholesky (≤ 5,000 DOF). If it breaks down,
      it is refactored with a small diagonal shift.
    - The outer CG is flexible, decided on the FP64 true residual, and stops at the
      round-off floor. If the V-cycle turns indefinite, the solve re-estimates the
      coarse bounds and restarts. If the V-cycle stays unusable, that solve falls back
      to Jacobi-PCG with a warning.
    - FP32 needs the same iterations as FP64 on the demo problems, and more on nearly
      floating parts; FP64 takes up to 1.9x as long, so the V-cycle stays FP32.
    - Select with `--solver jacobi|gmg|auto` or the spec field `solver`; `auto` picks GMG
      from 6k cells.
  - **Measured** (8 threads, load 5-9, 300 TO iterations;
    `outputs/stage3-m1b-20261029/README.md`):

    | Run | GMG | Jacobi | PCG per solve, GMG / Jacobi (mean, β 1 / β 16) |
    |---|---|---|---|
    | 96k-cell cantilever | 19 s | 161 s | 4.2, 3.7 / 542, 233 |
    | 117k-cell camera bracket (3 cases) | 49 s | 201 s | 4.0, 5.3 / 306, 50 |
    | 256k-cell cantilever | 39 s | 358 s | 3.6, 2.6 / 539, 140 |

    - Final compliance agrees with Jacobi within 6.2e-4.
    - On cold solves to 1e-6, late-β contrast takes GMG from 11 to 21 iterations on the
      96k cantilever (Jacobi 685 to 1,919) and from 14 to 56 on the bracket.
    - T5 passes: compliance differs by 7.1e-5 on T3.
    - `update()` costs 27 ms at 256k cells.
    - Peak RSS is 316 MiB at 256k cells.
    - The review fixes made whole runs 1.5-1.7x faster than the first M1b version
      (interleaved A/B).
- **Inexact, warm-started solves.** x0 = the previous u per case. rtol is 1e-2 early,
  1e-3 once β ≥ 8 and 1e-5 at the end. Final reanalysis uses 1e-8 (Amir, Aage and
  Lazarov 2014, https://orbit.dtu.dk/en/publications/on-multigrid-cg-for-efficient-topology-optimization/).
- **GPU** (M5 research prototype, 2026-11-16). The
  [CUDA experiment](../benchmarks/topopt-cuda/README.md) implements an
  out-of-process FP64 block-Jacobi PCG reference using nvcc and cuBLAS, with a
  Rust exporter and independent CPU verifier. It adds no application dependencies
  or unsafe Rust. The default build remains CUDA-free. The old PERF-PLAN artifact
  is absent from this workspace; its proposed packaging and timings are not
  implemented behavior.
  - Node kernels gather in a fixed order without floating-point atomics; cuBLAS
    reductions use their own order. Same-build GPU repeatability is tested, while
    CPU/GPU agreement uses declared numerical tolerances.
  - Convergence is checked against the FP64 true residual, recomputed independently
    by Rust. Diagnostics include element energy and block inverse parity.
  - Persistent research sessions built 2026-11-29: one CUDA context/allocation set,
    density/RHS/warm-start updates with fixed system identity, and bounded command
    framing. Three-grid A→B→A parity and repeatability, termination/EOF/actual parent
    death during a solve, no-clobber and malformed-input controls pass. CUDA
    memcheck reports no errors or leaks over three successive requests. See
    `outputs/topopt-cuda/20261129-persistent-final` and
    `outputs/topopt-cuda/20261129-persistent-memcheck`.
  - Opt-in application adapter (2026-11-29): `--solver cuda`/spec `solver=cuda`,
    a persistent worker selected by `GENDESIGN_CUDA_WORKER`, CPU verification of
    every solution, bounded protocol/timeouts and permanent CPU `auto` fallback.
    CUDA checkpoints bind worker SHA-256 plus GPU UUID, precision and runtime
    identity. Default `auto` remains CPU. Application and lifecycle evidence is
    in `outputs/topopt-cuda/20261129-adapter`.
  - Local runtime packaging and saved desktop GPU selection built 2026-11-29:
    the service discovers its sibling CUDA worker; the Make a part panel offers
    CPU automatic/Jacobi/multigrid and NVIDIA GPU (CUDA). Real desktop GPU and
    missing-worker fallback generation/import, undo/redo, save/reopen and small
    windows pass. See `outputs/topopt-cuda/20261129-desktop`.
  - Portable distribution, broader service resource qualification, GMG/mixed
    precision and optimizer performance remain open. This numerical
    integration does not qualify native geometry or physical material evidence.

**Raw perf evidence so far** (uniform material only; nothing measures the
high-contrast SIMP systems):

| Measurement | Result | Source |
|---|---|---|
| Stage 2 fem.rs Jacobi CG to 1e-10, single thread | pentagon-L4, 121k DOF: 1197 iterations, 6.4 s. triangle-L5, 314k DOF: 1740 iterations. octagon-L5, 1.85M DOF: 3968 iterations | .work/perf-20261029/matrices/README.md |
| CPU "layer" storage, 8-12 threads | pentagon-L4 in about 0.6 s | .work/perf-20261029/cpu-par/README.md |
| AMGX aggregation FCG32 on GPU | octagon-L5: 2.6 s GPU path, 213 iterations, about 1.9 GiB; about 4.8 s end-to-end with host prep. Fastest measured, but fragile (stock smoother diverges, no rigid-body nullspace): benchmark only | .work/perf-20261029/cuda-adv/results/final/summary.json |
| Own FP64 Jacobi-PCG CUDA kernels (C1) | octagon-L5: 7.0 s solve (about 8.5 s end-to-end), 3983 iterations, true residual 1e-10, 1.25 GiB, bitwise reproducible; SpMV within 2% of cuSPARSE | .work/perf-20261029/cuda-pcg/results/summary-clean.txt |
| Same, FP32 Chebyshev inner / FP64 outer (C3) | octagon-L5: 4.4 s solve, 348 iterations | same |
| CPU bit-exact 8 threads | octagon-L5 131 s wall but 864 CPU-s; bandwidth-bound past 4-8 threads | .work/perf-20261029/cpu-par/results/summary.md |
| CPU single thread, RCM-reordered storage | 1.6-1.7x per iteration over the current kernel | .work/perf-20261029/cpu-par/results/sweep-large.jsonl |
| Two-level Galerkin GMG probe | 105 iterations on pentagon-L5 (synthetic boxes: 10-13 at every level; full V-cycle on real meshes unmeasured) | .work/perf-20261029/cuda-adv/results/gmg/pentagon-L4-L5-gmg.json |

At about 200k DOF, uniform-material Jacobi CG already needs about 1500 iterations.
SIMP contrast only makes that worse. So GMG is scheduled rather than gated.

**Targets** (estimates, to be measured in M1 and M1b; M1b measured 256k cells in 39 s,
see above):

| Stage | Grid | Target |
|---|---|---|
| Jacobi-PCG | up to about 60k elements | first designs |
| CPU GMG | 250k elements | ≤ 5 min |
| CPU GMG | 1M elements | ≤ 20 min, ≤ 2 GB |
| GPU, later | 1M elements | ≤ 2 min |

Each extra load case adds one solve per iteration.

## Milestones

Each milestone ends in something the owner can use. Sizes are effort, not dates.

**M0 (about half a day): setup**

- Write the dependency decision record (boolmesh, threads).
- The owner picks the first real part (for example a 2-bolt bracket carrying X kg at
  Y mm) and supplies its bodies.

**M1 (about 3-5 days): TO core on box domains, from the CLI**

- Grid, KE0, the matrix-free operator, Jacobi-PCG with warm start, SIMP, filter,
  projection, OC, frozen masks, box and plane selectors, and VTI output.
- A blocky voxel STL, which is trivially watertight.
- The owner can use: a printable blocky cantilever or bracket.

**M1b (about 4-6 days): CPU GMG-PCG behind SolverBackend** (done 2026-10-29)

- The owner can use: about 10x finer grids in the same time.

**M2 (about 4-6 days): real geometry and exact interfaces** (done 2026-11-01)

- STL/3MF multi-object intake, classification, cylinder/plane selectors (built
  geometric; face tags wait for a host export, see Risks), and the force/moment report.
- The 6-way axis-up orientation choice.
- Marching tetrahedra, Taubin smoothing, decimation, boolmesh, interface checks, and
  STL/3MF output on the bed.
- The owner can use: a **fit print**, at a low volume fraction to save filament.

**M3 (about 3-4 days): it does not break**

- The material presets (three sources) and `material-tune-beam`.
- Reanalysis, the strength criteria, auto-strengthen and the compliance sanity flag.
- From the M2 review, because they flatter stiffness or strength numbers: analyse a
  bolt-clamp support as well as a bonded face and report the worse case; add a force at a
  stated point, so the belt acts at the pulley (0.70 N m is omitted at the plate today);
  decide what the gravity case's weight should mean under per-case normalization; include
  inactive-node reactions when reporting reactions.
- The printability report and `check-part`.
- Status 2026-11-02: loads and support variants, the strength check, the material sources,
  `material-tune-beam`, the printability report and `check-part` are built (details and
  measurements in `crates/topopt/SPEC.md`). The load-bearing reference part ran 2026-11-02
  (`outputs/stage3-m3-20261102`): SF 14.3 against 4 at vf 0.15 with no strengthening needed
  (28.7 before the M3 review fixed the void stiffness and the averaging radius of the check);
  the spec gained a belt keep-out and full-height M5 driver access, and extraction a
  void-extension fix for stair-steps where two keep-outs meet. Owner print and load test pending.
- The owner can use: the **first load-bearing part**, printed at 100% infill and
  loaded with its real service load.

**M4 (about 6-10 days): host panel and service**

- First reconcile the upstream divergence (see Risks), in an isolated checkout,
  updating HOST_COMMIT, archive pins, patch and receipt together.
- Contracts `generation.rs`: body roles, grouped load cases, orientation, material and
  SF, voxel and min-feature settings, volume fraction.
- Fix `bind_selection` so a support no longer creates its own load case
  (integrations/solidcraft/overlay/crates/engine/src/cmd/study.rs:1664).
- A one-shot generation worker that runs the whole loop in one process, writing
  `history.jsonl`, `checkpoint.bin` and coarse `preview-NNNN.3mf` files. Resume is
  allowed only when study, grid, backend and algorithm identities match.
- Generation limits: CPU-seconds = threads x wall budget. The current defaults of
  120 CPU-s and 300 s wall (crates/contracts/src/analysis_execution.rs:18-26) are
  far too small.
- Real candidate publish replacing the mock (crates/service/src/lib.rs:879).
- Panel: body-role buttons, load-case grouping, orientation, material and SF,
  Generate, progress, and an outcome list with mass, SF and maximum displacement.
  Import uses the existing `study.import_candidate` (study.rs:140).
- Status 2026-11-04, part 1 (backend) built; the panel is part 2:
  - Reconcile done (pin f8a98eed, see Risks).
  - `crates/contracts/src/generation.rs`: `GenerationRequest` (bodies with roles from captured
    3MF objects or boxes, grouped load cases, orientation, material, SF, voxel and
    min-feature, volume fraction, pass-through `settings`), `GenerationLimits` (CPU-s =
    threads x wall budget; default 8 threads x 2 h = 57,600 CPU-s, 16 GiB, 1 GiB per file;
    the Stage 2 analysis defaults are unchanged), `GenerationOutcome` on the candidate.
    `gendesign_topopt::generation` maps request and spec both ways.
  - Service: `generation_submit`, `generation_progress`, `generation_resume`; `cancel`,
    `status`, `results` and `export` work on generation jobs. The real publish stores
    `part.3mf` as the candidate geometry plus `part.stl` and `report.json`.
  - Worker: `gendesign generation-worker WORK_DIR`, one process; `history.jsonl`,
    `checkpoint.bin`, `previews/preview-NNNN.3mf`; resume only when the study, grid, backend
    and algorithm identities match (crates/topopt/SPEC.md, "Host and service runs").
  - Host overlay: `bind_selection` binds a support as a region only (no load case of its
    own); `study.generate`, `study.generation_progress`, `study.generation_resume`; an
    imported generated outcome is labelled as such. Regenerated patch and receipt (66 files then, 70 after part 2;
    host pin unchanged).
  - Acceptance: see `outputs/stage3-m4-20261104/service-acceptance`.
- Status 2026-11-04, part 2 (host panel) built:
  - "Make a part" panel in six steps: body roles (design space, keep, keep out); faces
    (fixed support with held axes, exact face), picked on B-rep or mesh bodies and turned
    into plane or cylinder selectors; load cases with weights and loads; print and
    strength (up axis, material, SF default 4, auto-strengthen, material amount, detail
    size; more settings: threads, time limit, load from spec); Generate (captures at the
    chord first) with progress, a log-scale objective graph, previews, Cancel and Resume;
    outcomes with mass, SF against target, weakest spot (case, support variant,
    location), most it bends, print time, and plain-word strength and print warnings;
    "Use this outcome" imports through `study.import_candidate`. The Stage 1-2 research
    tools moved into a closed section below.
  - The setup is stored in the study (`Study.generation`, `GenerationSetup`).
  - Headless host run on the NEMA 17 mount spec: the five picked faces give the spec's
    selectors. Its `part.stl` is byte-identical to the CLI run with the same spec and 8
    threads (sha256 2566d912...), which meets the M4 acceptance line.
  - Real desktop run (Xvfb), driven by the panel's own buttons: roles, Generate, Cancel
    at step 40, Resume, outcome, Use this outcome, undo. The run found and fixed two
    bugs:
    - the panel grew across the whole window;
    - imports landed in the printer frame.
    The worker now writes `part-design.3mf` in the design frame as the candidate geometry.
  - Evidence: `outputs/stage3-m4-20261104/host-panel` (`headless-run/`, `desktop/`
    screenshots, `scripts/test-desktop-generation.py`).

**M5 backlog, in owner-value order**

1. Orientation sweep. **Built 2026-11-04**: `gendesign orient-sweep` screens each up axis
   with a coarse, short run and ranks them by print time, overhang area, interlayer SF,
   strength shortfall, bed contact and horizontal holes. `--run-winner` runs the full spec
   in the winning orientation. See `crates/topopt/SPEC.md` and
   `outputs/stage3-m5-20261104/nema17-orient`. `--run-top N` full-runs the top N.
   - *Mount, filter off:* the screen ranked +Y (the spec's orientation) first, but at full
     resolution +Z (foot on the bed) is 0.4 points better, with a third of the overhang,
     interlayer SF 8.6 and a horizontal pilot bore.
   - *Mount, filter on:* +Y wins, confirmed by full runs after the review (2.44 vs 3.13;
     most of the margin is +Z's horizontal-bore penalty, and filtered +Z needs about twice
     the support volume).
   - *Without the filter* +Z has a third of the overhang area but about the same support
     volume (23.2 vs 22.6 cm3), so it is not a low-support choice; the two full scores are
     within 0.5 points and the tool now reports "no clear winner" instead of a
     recommendation.
   - Screened SFs are rough.
2. Langelaar 45° supportless filter. **Built 2026-11-04**: `optimizer.overhang_filter`,
   off by default (`outputs/stage3-m5-20261104/nema17-supportless`).
3. Variants gallery (vf sweep). **Built 2026-11-04**: `gendesign variants` writes one
   `generate` run per volume fraction and overhang setting, then `index.html` with mass,
   SF, displacement, overhang, print time and renders
   (`outputs/stage3-m5-20261104/nema17-variants`).
   - *Review fixes, 2026-11-04 (night):* exact booleans are now repeatable run to run
     (crease cleanup repeated to a fixpoint; the intermediate triangle count used to vary
     although the parts did not); orient-sweep ties (best two full runs within 0.5
     points) give no recommendation and list how the two differ, full runs use the
     `--overhang` setting (they silently used the spec's before), and a screen-only lead
     under 1.5 points is flagged as unconfirmed; with the overhang filter on, a preserve
     body that floats over empty space is warned about
     (`OVERHANG_FILTER_FLOATING_PRESERVE`); the gallery says "weakest spot" in plain words
     and labels print time (with supports) and displacement (worst case); resume records
     hash `checkpoint.bin`, the algorithm identity includes a hash of the optimizer
     sources, missing worker limits fail the job, and the wall budget is documented as per
     worker run. What to print is in `outputs/stage3-m5-20261104/README.md`.
4. GPU backend: standalone FP64 parity prototype built 2026-11-16; persistent
   density-update sessions, opt-in application selection, CPU fallback and CUDA
   checkpoint identities built 2026-11-29, followed by saved desktop selection
   and local runtime packaging. Portable distribution and broader
   performance/resource qualification remain open. See the
   [experiment and acceptance criteria](../benchmarks/topopt-cuda/README.md).
5. Robust eroded/dilated mode.
6. Clean-room MMA, only if displacement or stress constraints prove necessary (from
   Svanberg's papers or NLopt's MIT port; never the GPL or LGPL ports).

### Acceptance checks (proportionate)

| ID | Milestone | Check |
|---|---|---|
| T1 | M1 | `operator_matches_fem`: a 4x3x2 uniform grid solved by topopt and by `fem::solve` on the same HexMesh agrees within 1e-8 relative L2. This one test covers KE0, rotation and boundary conditions. |
| T2 | M1 | `fd_sensitivity`: 6x4x3 grid, random ρ, filter, β = 4, frozen cells; central finite differences on 10 elements match within 1e-4 relative. |
| T3 | M1 | `cantilever3d`: 48x16x8 grid at vf 0.3. Volume within 1e-3, gray fraction under 5%, mirror-symmetric within 0.05, and the expected topology by eye. |
| T4 | M1 | `masks`: preserve cells stay at 1 and obstacle cells at 0. |
| T5 | M1b | GMG and Jacobi compliance agree within 1e-3 on T3. Log PCG iterations and wall time at about 65k elements and at 250k under SIMP contrast; this is a measurement, not a gate. |
| T6 | M2 | `classify` (sphere and cube-with-hole near analytic volume, every preserve vertex in a Preserve cell) and `extract_watertight` (closed and manifold through `inspect_3mf`, sphere volume within 2%). |
| T7 | M2 | `boolean_interfaces`: the spike's boss, hole and coplanar fixture. Hole deviation at or below the chord, interface areas kept, zero obstacle overlap. |
| T8 | M3 | `strength_bar`: a Z-oriented tension bar gives σ_zz = F/A within 2% away from the ends, and the SF matches a hand calculation. The same bar along X uses S_xy. |
| Owner | M2, M3 | The fit print fits, and the loaded part survives its real load. |
| M4 | M4 | A host run gives the same STL as the CLI with the same spec and threads, and one cancel-and-resume smoke test passes. |

Add a test only when a real failure shows up.

## Out of scope

- Stress-constrained TO (p-norm or augmented Lagrangian), MMA, displacement
  constraints and direct mass minimization. A volume-fraction bump or sweep stands in
  for them.
- The robust three-field mode, overhang constraints and automatic orientation search
  (all backlog).
- Infill, shell or F2 modelling; buckling, fatigue, creep, contact, thermal effects
  and nonlinear material.
- Physical calibration, coupons, refinement or convergence studies, qualification,
  and any claim beyond F0/F1-nominal.
- STEP or B-rep output. Outcomes are mesh-only (STL/3MF). B-rep edits go on the
  preserved bodies before regenerating.
- Slicer integration (Stage 4), hole or shrink compensation, automatic collars on
  selected faces, tet meshing, level-set methods, multi-material (planned in
  [stage-4-multi-material.md](stage-4-multi-material.md)) and remote workers.

## Risks

| Risk | Mitigation |
|---|---|
| Solver too slow under SIMP contrast | GMG in M1b, warm start, loose early rtol, Emin = 1e-6, iteration logging |
| fp32 multigrid loses robustness at high contrast | Galerkin coarsening, fp64 outer CG, Jacobi-PCG fallback |
| boolmesh is young and single-author; degenerate coplanar input | Welded manifold inputs only, a small jitter away from preserve planes, refuse-on-fail checks, the `MeshBoolean` seam |
| Stair-step and point-support stress peaks give false fails or hide real ones | Sphere averaging, separate contact-zone report, SF 4, h/2 reanalysis |
| The printed part is not a solid orthotropic block | 100% infill instruction, Z knockdown applied even to datasheet Z, XY-tension orientation advice |
| Thin preserve features erased by voxelization | Conservative classification; the boolean restores exact geometry |
| Merge conflicts with the concurrent `crates/` work | New crates only until M4 |
| Host drift | Reconciled 2026-11-04: host pin moved 506f79c0 -> upstream f8a98eed (docs/upstream-sync-notes.md, 2026-11-04 entry). 35 host tests fail identically on pristine upstream; native prism codec pin stays at 506f79c0. Later upstream drift (24 commits at 23:00Z) is ordinary daily maintenance. |
| No host export of a face-tagged 3MF for CLI use | Plain STL with geometric selectors in M2 |
| Licensing | No GPL or LGPL TopOpt or MMA code is read; MPL-2.0 obligations are recorded |

## Owner decisions (2026-10-29)

- **Safety factor:** chosen per part, default **4**. The interlayer (Z) strength
  knockdown to at most 0.5 times in-plane strength still applies.
- **First reference part:** a **motor or sensor mount**. It is a bolt-pattern plate
  fixed to a frame and carrying an offset load, chosen to exercise exact bolt holes
  and mating faces. Its exact dimensions, bolt pattern and loads are set in M0.
- **Infill:** load-bearing parts print **solid** (100% infill, ±45° lines, 4 walls).
  The material model assumes this.
- **Dependencies:** **boolmesh 0.2.2** (MPL-2.0) and **rayon** are approved.
  Changes to boolmesh source files must stay MPL-2.0.

## Open questions for the owner

1. Before the host panel exists, is exporting each body as STL from SolidCraft
   acceptable, with loads and supports picked by simple geometric selectors? Or should
   M2 add a small host export of a face-tagged 3MF? (Default if unanswered: STL plus
   selectors through M3.)
2. GPU later: the architecture uses an out-of-process CUDA solver (see the solver
   backend seam), with FP32 inner preconditioning allowed inside an FP64 outer
   solve. (Default if unanswered: out of process. This only affects M5.)
