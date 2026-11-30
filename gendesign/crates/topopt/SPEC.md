# `gendesign generate` spec (Stage 3 M1/M1b box domains, M2 mesh bodies, M3 strength, materials, printability)

```
gendesign generate --spec SPEC_JSON --out DIR [--threads N] [--solver jacobi|gmg|auto|cuda] [--quiet]
gendesign check-part --spec SPEC_JSON --part PART_STL --out DIR [--frame part|printer] [--z-shift MM] [--threads N] [--solver jacobi|gmg|auto|cuda] [--quiet]
gendesign material-tune-beam --input BEAM_JSON --out PRESET_JSON
gendesign orient-sweep --spec SPEC_JSON --out DIR [...]   # M5, see below
gendesign variants --spec SPEC_JSON --out DIR --vf LIST [...]   # M5, see below
```

`check-part` and `material-tune-beam` are described in [check-part](#check-part-m3) and
[Material](#material-m3); `orient-sweep` and `variants` in
[Orientation sweep and variants gallery](#orientation-sweep-and-variants-gallery-m5).

`--threads 0` (the default) uses min(cores, 8): small grids gain nothing from more
threads, and the machine is often shared. Results are bit-identical for any thread
count. Progress goes to stderr, a one-line summary to stdout. The exit status is
non-zero if the part fails its checks or, when the strength check gates, its strength
check (then `part.stl`, and in exact mode `part.3mf`, is not written, and the error and
`report.json` say why). At the start of
a run (once the spec file has been read, before it is parsed), the output files of any
earlier run in `--out` are deleted, so a failed run never leaves stale results next to new
ones. A spec path that cannot be read leaves `--out` untouched.

## Linear solver

The optional [CUDA worker](../../benchmarks/topopt-cuda/README.md) can be selected
explicitly on Linux using `--solver cuda` (or `"solver":"cuda"`) and
`GENDESIGN_CUDA_WORKER=/absolute/path/to/worker`, or a packaged
`gendesign-cuda-worker` beside the CLI/service executable. An explicit environment
override takes priority. The default remains CPU `auto`.
The worker is built separately with nvcc; Cargo has no CUDA dependency.

`--solver` (or the spec's `solver` field; the flag wins) picks the backend behind
`SolverBackend`:

- `gmg`: geometric multigrid preconditioned CG (M1b). 2x coarsening (odd axes round
  up), element-Galerkin coarse operators built and kept in FP64, Chebyshev smoothing
  on 3x3 block Jacobi (degree 2 on the fine level, 4 on coarse levels; the fine-level
  bound is the element bound λmax(blockdiag(KE0)⁻¹KE0), coarse bounds come from
  power iterations), banded FP64 Cholesky on the coarsest level (at most 5,000 DOF,
  with a small diagonal shift if it is not numerically SPD), an FP32 V-cycle inside an
  FP64 flexible CG. Convergence is decided on the FP64 true residual. If the V-cycle
  is unusable for a solve (it stays indefinite after three bound re-estimates, or
  turns non-finite), that solve falls back to block-Jacobi PCG and `report.json`
  warns `GMG_JACOBI_FALLBACK`.
- `jacobi`: the M1 matrix-free CG with 3x3 block-Jacobi preconditioning. It is the
  reference and the fallback. Its convergence flag is also decided on the true
  residual (restarting CG if the recurrence residual drifted); outputs of runs whose
  first CG pass suffices are bit-identical to M1.
- `cuda`: persistent FP64 block-Jacobi PCG in a separate Linux process. Rust
  verifies every returned solution using the CPU operator (true residual at most
  1.1 times the requested tolerance, finite values and exactly zero fixed DOFs).
  Worker absence, protocol/identity errors, timeout (15 seconds for identity
  discovery, 120 seconds for session startup/solve), allocation failure or nonconvergence permanently switches that backend
  instance to CPU `auto`, preserving the original warm starts and reporting
  `CUDA_CPU_FALLBACK`. `solver_info` records worker hash, GPU/runtime identity and
  GPU/CPU RHS counts. Cancellation keeps the existing iteration-boundary behavior;
  killing the generation worker closes the CUDA child's input and stops it.
  This is an opt-in numerical integration with nominal materials, not physical
  qualification or a promise of optimizer speedup.
- `auto` (default): `gmg` from 6,000 cells, `jacobi` below (measured: GMG is 1.6x
  faster per optimizer iteration at 6k cells and 3x at 14k; smaller grids finish in
  seconds either way).

The CPU backends are warm-started and bit-identical for any thread count. The two give
the same compliance on the same design to the solver tolerance, but a whole
optimization may follow a slightly different path (the inexact early solves differ),
typically within 0.1% in final compliance. Measurements are in
`outputs/stage3-m1b-20261029/README.md`.

## Units and frames

- Lengths in **mm**, forces in **N**, moments in **N·m**. Internally the solver uses SI.
- Everything in the spec is in the **part (service) frame**. `orientation` turns the
  part into the **printer frame** (Z = build direction), then the union of design space
  and preserve boxes is placed with its lowest point at z = 0 and its XY centre at the
  bed centre (110, 110) for the Ender-3 S1. All outputs are in the printer frame.
- The material axes are the printer axes: X, Y in-plane, Z interlayer.

## Top-level fields

| Field | Type | Default | Meaning |
|---|---|---|---|
| `name` | string | required | Run name. |
| `description` | string | none | Free text. |
| `design_space` | [box] | `[]` | The union is the design space (cell centre inside → Design). At least one design body overall, box or mesh. |
| `preserve` | [box] | `[]` | Solid in the output; loads and supports must lie on them. |
| `obstacles` | [box] | `[]` | Void in the output (bolt shanks, heads, tool access, mating envelopes). |
| `regions` | {name: region} | required | Selectors referenced by loads and supports. |
| `load_cases` | [load case] | required | Weighted compliance objective. |
| `material` | `{preset}`, `{datasheet}` or `{file}`, plus `safety_factor?` | `{"preset": "pla-nominal-v1"}` | Material; see [Material](#material-m3). Its SF is the default strength target. |
| `orientation` | `{up, rotate_z_deg, rationale?}` | `+Z`, 0 | Part axis that points along printer +Z (`+X -X +Y -Y +Z -Z`), then a turn of 0/90/180/270° about printer Z. |
| `voxel_mm` | number | required | Cubic voxel size h. |
| `min_feature_mm` | number | 2 × nozzle | Intended smallest member. It only sets the default filter radius and is **not enforced**; members one voxel thick can still appear (often next to frozen void). The report counts solid design cells in members thinner than this along some axis and warns (`THIN_MEMBERS`). |
| `filter_radius_mm` | number | max(1.5 h, 0.8, min_feature/2) | Density filter radius. |
| `volume_fraction` | number | required | Target mean density over Design cells (preserve not counted). |
| `obstacle_dilation_mm` | number | h + filter radius | Obstacles grow by this for classification (preserve still wins over the grown part). In M1 box domains the conservative obstacle core already keeps material out of the obstacle and frozen-void cells are outside the filter, so the dilation only removes design space; set it to 0 for large access volumes. `spec.resolved.json` gives `dilation_removed_cells`, and a warning appears when the dilation removes more than 5% of the design space. |
| `grid_multiple` | integer | 4 | Pad each grid axis (with Outside cells) to a multiple of this. GMG does not need it (odd axes are handled), but even axes coarsen more cleanly. |
| `solver` | `"jacobi"`, `"gmg"`, `"auto"`, `"cuda"` | `auto` | Linear solver (see above); `--solver` overrides it. |
| `optimizer` | object | see below | Iterations and tolerances. |
| `printer` | object | Ender-3 S1 | `{name, bed_mm: [220,220], height_mm: 270, margin_mm: 5, nozzle_mm: 0.4}`; usable 210 × 210 × 260 mm. |
| `mesh_design_space`, `mesh_preserve`, `mesh_obstacles` | [mesh body] | `[]` | See [Mesh bodies](#mesh-bodies-m2). |
| `output` | `"voxel"`, `"exact"` | `exact` with any mesh body, else `voxel` | Output path. Mesh bodies, or an explicit `exact`, select the mesh pipeline; there, box primitives become box meshes. |
| `chord_mm` | number | 0.005 | Interface deviation limit; also sets the selector tolerances. |
| `interfaces` | [region name] | `[]` | Faces that must survive exposed. Every load and support region is one too. |
| `max_triangles` | integer | 300000 | Output triangle budget. |
| `smooth_passes` | integer | 10 | Taubin passes on the extracted surface. They remove short-wavelength noise only; Taubin slightly amplifies wavelengths longer than its pass band, so many passes do not help. |
| `field_smooth_mm` | number | 1.5 × `voxel_mm` | Gaussian sigma applied to the density field before extraction. Removes the 1-voxel terraces on gently sloped walls. It also removes members and skins under about 2 sigma thick, which can open windows in thin webs. 0 turns it off. |
| `hole_access_mm` | number | 10 | How far past each open end of a hole wall in the interfaces the bore is kept clear of optimized material; see [Keep-outs](#exact-output-m2-output--exact). 0 keeps only the wall clear. |
| `support_variants` | [`{name, description?, supports: [support]}`] | `[]` | Other support sets for the strength reanalysis (M3); see [Support variants](#support-variants-m3). The optimizer ignores them. |
| `strength` | `{target_sf?, auto_strengthen?, max_attempts?}` | see [Strength check](#strength-check-m3) | Target SF (default the material's, 1-10), whether a part below it is strengthened and rerun (default true for exact output, false for voxel output), and at most how many reruns (default 3, at most 10). |

Unknown fields are rejected. On a voxel-output run, `interfaces`, `chord_mm`, `max_triangles`,
`smooth_passes`, `field_smooth_mm` and `hole_access_mm` are neither validated nor applied; if any is set the
report warns `EXACT_FIELDS_IGNORED`.

### box

`{"name": "...", "min": [x, y, z], "max": [x, y, z]}` with `min < max` on every axis.

### region (selector)

`{"min": [..], "max": [..], "tolerance_mm"?: t}`. A box selector. If one axis has
`min == max` it is a **plane patch**.

- **Loads** need a plane patch. It is sampled at h/4. Sample points inside an obstacle
  (holes) or off every preserve box are dropped (if some drop off preserve, you get a
  warning; if all drop, it is an error). Each point's share is deposited trilinearly onto
  the active corners of its cell, so the total force is exact. The force and moment
  errors are reported per load in `spec.resolved.json` and `report.json`.
- **Supports** fix the selected DOFs of every node of a Preserve cell inside the box
  grown by `tolerance_mm` (default h/2, which is the nearest node layer of a face). A
  plane patch grows along its normal only, so the fixed nodes never extend past the
  face edges in-plane. A case may list several supports (for example the two lands of
  an extrusion either side of its slot). In M1, all load cases must use the same
  support set.

In the mesh pipeline a region can also be a surface selector; see
[Selectors](#selectors-m2).

### load case

```json
{"name": "camera_weight", "weight": 1.0,
 "loads": [{"region": "pad_top", "force_n": [0, 0, -7.36]}],
 "supports": [{"region": "base_face", "dofs": "xyz"}]}
```

- On the box path a load gives exactly one of:
  - `force_n`: a uniform traction with this resultant;
  - `moment_nm`: a pure twist about the patch normal through the patch centroid. It is
    applied as a distributed tangential force couple f_i ∝ M × r_i, so the net force is
    zero. The box path accepts only moments parallel to the patch normal.
  `at_mm` is refused there (`LOAD_AT_NEEDS_MESH_PIPELINE`).
- In the mesh pipeline a load gives `force_n`, `moment_nm` or both, and `at_mm: [x, y, z]`
  (part frame) only with a force (`LOAD_AT_NEEDS_FORCE`): see
  [Loads on patches](#selectors-m2).
- `dofs` is a subset of `"xyz"` in the part frame. It rotates with the part.
- `weight` must be ≥ 0, and at least one case needs a positive weight.
- The objective is Σ weight_i · C_i / C_i,0, where C_i,0 is the compliance on the
  initial design (`optimizer.normalize_cases`, default true). With normalization off,
  the objective is Σ weight_i · C_i. Normalizing removes load size: a 3.5 N case on the
  same patch and axis as a 40 N case has 0.8% of its compliance but counts by its weight
  alone, so it adds that direction's weight again. Set weights with this in mind.
- **What a weight means (M3 decision).** Weights keep multiplying the per-case
  normalized compliance, as above; box outputs depend on it, so it is not changed. A
  weight is the case's share of design attention, not its physical size. The strength
  check (M3) never uses weights: it analyses every case at its true load magnitude, and
  the worst case governs. So a small load such as the motor's weight should get a small
  weight (the reference mount uses 0.2 for gravity) or it steers the layout as much as
  the belt does, while a case that matters for strength but not for stiffness is still
  checked at full size whatever its weight.

### Support variants (M3)

```json
"support_variants": [{"name": "bolt_clamp", "description": "M5 bolts",
  "supports": [{"region": "m5_wall_0", "dofs": "xy"}, {"region": "m5_head_0", "dofs": "z"}]}]
```

The optimizer uses the cases' own supports only (one set for all cases, as before). The
strength reanalysis runs every case on the case supports (set name `case`) and on each
variant, and the worst result governs. A variant resolves like case supports, on the
same selectors and capture tolerances (`SUPPORT_REGION_EMPTY [variant/region]` if it
fixes nothing). Names must be non-empty, unique and not `case`; every region must exist;
a variant needs at least one support (`SPEC_SUPPORT_VARIANT_INVALID`,
`SPEC_REGION_UNKNOWN`). Regions a variant fixes are interfaces like any support region,
so in exact output a hole wall in a variant keeps its bore clear. `spec.resolved.json`
lists each variant's support reports under `support_variants` (absent when there are
none). A bolt clamp modelled this way is linear: the fixed underside holds in tension
too, so lift-off at the clamp is not modelled.

`Problem::boundary` (`boundary::BoundaryModel`) keeps the selectors, transform and patches,
so the same supports and loads can be re-applied to another grid:
`BoundaryModel::resolve(grid, classes)` returns, for the case set and each variant, the
fixed mask (inactive nodes plus the set) and every case's right-hand side deposited with
that mask. Support capture defaults follow that grid's h. `Problem::supports` and
`Problem::support_variants` are the sets on the optimizer grid.

### Reactions (M3)

`reactions::reaction_forces` computes `r = K u − f` on every fixed DOF, with the full
operator (no identity rows) at the analysed element scales, where `f` is the load that
landed on fixed DOFs and was absorbed (`CaseRhs::absorbed`). Inactive nodes are pinned,
and the Emin cells around frozen void tie them to the part, so they take some load too;
that is counted (`inactive_force_n`) and included in the balance. Each fixed DOF belongs
to the first support patch, in spec order, that fixes it. `reactions::report` gives per
case and support set: the applied force and moment (all deposited load, including what
was absorbed), the reaction force and moment, the split between supports and inactive
nodes, and the imbalance |applied + reaction| absolute and relative (force over the sum
of nodal load magnitudes; moment over the sum of |lever arm| · |nodal load|). Vectors are
in the printer frame and moments are about the part-frame origin (`about_mm` in the
printer frame). Per support patch it gives the force and moment, and for a cylinder
selector the **bearing**: diameter d = 2r, wall length t (patch extent along the axis),
axial and across-axis reaction, and `F_across / (d t)` in Pa. `report.json` `reactions`
holds this for the optimizer's final design (SIMP field, case supports). Measured: the
balance closes to 3e-8 relative or better on the two box regression specs and on a
60-iteration scratch run of the mount with the M3 loads; inactive nodes take 1.5% of the
camera bracket's side push and 1.3% of that mount run's belt_x load.

### Strength check (M3)

Every run whose part passes its mesh checks gets a strength reanalysis of the part **as
written** (`part.stl`, or its staged candidate, read back and moved back down by the bed
z shift into the optimizer's printer frame). `crate::strength::analyse` does this:

1. **Grid.** The optimizer lattice refined by 2 (h/2) over the part's box plus one cell,
   each axis rounded up to an even count; h instead if h/2 would exceed 1.5M cells.
   Same origin lattice as the optimizer grid, cropped. A cell is solid when its centre is
   inside the mesh (the scanline test of the classifier); solid cells are Preserve, the
   rest Outside, and nodes touching no solid cell are pinned, as in the optimizer. **Void
   cells get a stiffness scale of 1e-12 (`strength::VOID_SCALE`), not the optimizer's
   Emin** (review fix, 2026-11-02): at Emin = 1e-6 the one-cell void skin ties every
   surface node to a pinned node one cell out, an elastic foundation that carried 81% of
   the load of a 4 mm x 30 mm x 60 mm plate and 35% of a 4 mm cantilever, so the reported
   SF was 3-5x too high on slender members. Every node of a solid cell is free, so a
   supported part keeps K SPD on its free DOFs without the void.
2. **Boundary conditions** from the same selector patches (`BoundaryModel::resolve`):
   the case supports (set `case`) and each `support_variants` entry, every case at its
   true load (weights play no part). Support capture tolerances default to the analysis
   h. Each set gets its own solver setup (`--solver`/`solver` as for the optimizer, `auto`
   decided on the analysis cell count); every case is solved cold to a relative residual
   of 1e-8 (`REANALYSIS_NOT_CONVERGED` otherwise: a warning when the residual is still at
   or below 1e-6, otherwise it blocks a pass, see 8).
3. **Stress.** Centroid `sigma = C B u` per solid cell (C the orthotropic preset, printer
   axes), then the mean over solid cells whose centres lie within a radius r_e of the
   cell centre (a sphere; row prefix sums, exact). **r_e follows the local wall
   thickness** (review fix): r_e = min(R, T_e / 8) with R = max(`filter_radius_mm`, 2
   `voxel_mm`) and T_e the thickness of the thickest wall the cell lies in, taken on the
   levels r = 0, h, 1.5 h, 2 h, ... , R (h the analysis cell). "In a wall at least T
   thick" is a ball opening on exact EDTs: the cell centre lies within T/2 of a solid cell
   centre that is at least T/2 from every void cell centre, so an n-cell plate is n h
   thick; corners of thick blocks read thinner, which only shrinks r there. A wall under
   8 h (4 mm at h = 0.5) is not averaged at all. Before the fix R = 2.5 mm spanned the
   whole thickness of 3-5 mm webs and halved their bending stress (plate: 3.6 MPa
   against 7.6 MPa by beam theory). Measured after the fix (check-part, voxel 1 mm,
   analysis h 0.5): a 40 x 4 x 4 mm cantilever, 8 N at the tip, reads 23.7 MPa at the
   first cell outside the contact zone against 27.9 MPa by 6FL/b^3 (0.85; the outer
   centroid sits h/2 inside the surface, 0.875 for 8 cells), SF 1.69 (was 4.20, a pass);
   the 4 mm plate reads 13.3 MPa near the root against about 14.3 MPa, SF 3.01 (was
   13.16). `analysis_grid.averaging_levels` gives the cell count per radius. R and the
   contact radius use the optimizer's h, so they do not change with the refinement.
4. **Contact zone.** Solid cells whose centre is within 2 `voxel_mm` of any load patch or
   of a support patch of the set being analysed (box regions: distance to the box). Their
   maxima are reported per case (`contact`) and do not govern.
5. **Criteria** on the averaged stress, every other solid cell, maximum over cells:
   - in-plane: q = max(von Mises, max(sigma_1, 0)) (isotropic von Mises; `in_plane_measure`
     says which is larger), `sf_in_plane = S_xy / q`;
   - interlayer: I = sqrt((max(sigma_zz, 0) / S_z)^2 + (tau_z / S_zshear)^2) with
     tau_z = sqrt(tau_xz^2 + tau_yz^2), `sf_interlayer = 1 / I` (the criterion
     I <= 1/SF);
   - bolt bearing on every cylinder support patch: `F_across / (d t)` from the reactions
     ([Reactions](#reactions-m3)), `sf_bearing = S_xy / (F / (d t))`.

   All three are linear in the load, so each SF is the load factor that brings that
   criterion to its limit. **SF_achieved = min over cells, criteria, cases and support
   sets.** The governing record gives the case, the support set, the mode
   (`in_plane_von_mises`, `in_plane_principal`, `interlayer` or `bolt_bearing`), the SF,
   and the cell centre in the part frame and in the printer frame as written (or the hole
   wall for bearing). Ties go to the first set, case and lowest cell index.
6. **Sanity flag.** On the case supports, if the part's compliance f.u differs from the
   optimizer's final compliance by more than 30% either way,
   `REANALYSIS_COMPLIANCE_MISMATCH` with both numbers. Measured on the M2 reference part
   (500 iterations): the part is 11-23% stiffer than the SIMP field (the exact output
   fills the obstacle dilation margin and has no gray cells). A 60-iteration gray design
   of the mount came out 34-39% stiffer and is flagged.
7. **Not modelled** (listed in `not_modelled` of every analysed run): service temperature
   above 40 C, creep, bolt preload crushing PLA, buckling, layer-adhesion variability,
   and with variants, clamp lift-off.
8. **Broken load path** (review fix). A result whose load does not reach the supports
   never passes, whatever its SF (`blocked`, `blocked_verdict`):
   - `STRENGTH_PART_DISCONNECTED`: a face-connected piece of the solid cells that touches
     no support node of the set and carries load (the review's motor plate without its
     connection to the foot passed at SF 195.6 before). An unloaded loose piece only
     warns (`STRENGTH_LOOSE_PIECE`). `analysis_grid.pieces` counts the pieces.
   - `REANALYSIS_VOID_CARRIES_LOAD`: the reactions on pinned void nodes add up to more
     than 5% of the applied load (sum of nodal magnitudes over the sum of nodal load
     magnitudes, `reactions[].inactive_share`, so a couple counts too); over 1% warns.
     Catches members held only along a voxel edge or corner.
   - `REANALYSIS_NOT_CONVERGED` with a residual above 1e-6.

   The first two give `blocked_verdict: fail` (check-part `fail`, exit 1, with a hint to
   join the piece); only an unconverged solve gives `not_run`. In `generate` a blocked
   result counts as below the target and auto-strengthen takes the largest step (1.5 vf).
   On the mount the void carries 0.0% after the void fix (at Emin it took 1.8% and 3.2%
   of the belt_x net force on the two support sets).

**Gating and auto-strengthen.** Exact output always gates: a part below the target is not
written. Voxel output only reports (`verdict: report_only`, warning
`STRENGTH_BELOW_TARGET` when below), so box outputs stay byte-identical, unless
`strength.auto_strengthen` is true, which makes it gate too. While gating, `generate`
keeps the checked part as `part.candidate.stl` (and `.3mf`) until the strength check
passes, then renames them. Below the target with auto-strengthen on and reruns left, the
candidates are deleted and the optimizer reruns with
`vf <- min(vf (SF_target / SF_achieved)^0.7, 1.5 vf, 1)`. **Warm start (choice):** the
last design x, scaled on Design cells by vf_new / vf_old and clipped at 1 (OC meets the
new volume in its first update), with the beta schedule restarted from `beta_start`, the
adaptive move limits reset, and the case normalizers of the first run kept so the
objective is the same function. `history.json` and `checkpoint.bin` are those of the last
run. If the vf cannot rise (already 1) or the reruns are used up (`max_attempts`, 0 = no
rerun; with auto-strengthen off no rerun is made), the run FAILS: no `part.stl` or
`part.3mf`, `part.written` false, warning and message `STRENGTH_FAILED` with the governing
mode, case, support set and location, a `hint` (re-orient so primary tension lies in XY,
enlarge the design space, lower the SF; the first suggestion depends on the mode), and the
CLI exits non-zero with `GENERATE_STRENGTH_FAILED`. A reanalysis that cannot be set up
(for example a support that captures nothing on the re-voxelized part) counts as a fail
when gating. A part that failed its mesh checks is not analysed (`verdict: not_run`).

`report.json` `strength`: `verdict` (`pass`, `fail`, `report_only`, `not_run`), `gating`,
`target_sf`, `sf_achieved`, `auto_strengthen`, `max_attempts`, `attempts` (per run: vf
target and achieved, iterations, mesh checks passed, part volume, SF, governing, time),
`message`, `hint`, and `analysis` for the last part analysed: allowables S/SF, the
analysis grid (refinement, cells, solid cells and volume against the mesh volume, R and
the contact radius), solver, per case and set the compliance (and the optimizer's), max
displacement, PCG iterations and residual, max von Mises, principal and interlayer index
outside the contact zone, SF per criterion and overall with locations, the contact-zone
maxima, bearing checks, the reactions of every case and set, warnings and timings.
In exact output `stress.vti` holds the last analysis on its grid (origin moved by the bed
shift, so it overlays `part.stl`): `sf` (cell minimum over cases and sets of the in-plane
and interlayer SF, capped at 1000, 0 on void), `von_mises_pa`, `max_principal_pa`,
`interlayer_index` (maxima over cases and sets), `solid`, and `contact` (in the contact
zone of some set). It is written on a fail too, to show where.

Measured (8 threads, `crates/topopt/examples/strength_check.rs` on the M2 reference
part with its M2 spec: the bonded foot underside, 4 cases): a 62 x 84 x 36 grid at h
(187,488 cells, 36,337 solid) in 1.02 s, peak RSS 302 MB; at h/2, 122 x 166 x 70
(1,417,640 cells) in 7.7 s, peak RSS 2.0 GB (most of it the GMG fine-level stencils).
SF 45.9 at h and 43.7 at h/2, compliance within 0.6%; 21-23 GMG-PCG iterations per solve.
With the M3 loads and the bolt-clamp variant (2 sets x 4 cases, 60-iteration scratch
design), the h/2 analysis of 1,377,136 cells took 16.7 s. The M3 reference mount
(`outputs/stage3-m3-20261102`, 500 iterations, vf 0.15), regenerated after the review
fixes: one attempt, SF 14.30 (belt_x on bolt_clamp, in-plane principal 2.80 MPa at the end
of the 3.75 mm web below the belt slot; 28.70 and 1.39 MPa before the fixes), lowest
contact-zone SF 9.36 at the -X washer patch edge, the h/2 analysis (1,377,136 cells, 2 sets
x 4 cases) 17.0 s of a 224 s run on 8 threads (peak RSS 2.48 GB measured before the fixes,
not re-measured); `REANALYSIS_COMPLIANCE_MISMATCH` on belt_z (part 40% stiffer than the
SIMP field: the exact part fills the 1 mm dilation margins along the large belt keep-out
faces). T8 (`tests/strength.rs`): a 10 x 10 x 60 mm bar at 10 MPa gives sigma within 1e-9
of F/A away from the ends, SF 2.0000 governed by S_z along printer Z and 4.0000 governed by
S_xy along X; `strength_bending_thin_and_thick`: 4 mm and 12 mm cantilevers at 30 MPa
nominal read 0.85 and 0.92 of 6FL/b^3 at the first cell outside the contact zone, tip
deflection 0.99 and 1.07 of beam theory, void share under 1e-6;
`strength_disconnected_piece_fails`: two bars 4 mm apart, SF 410 but `fail`.

### Material (M3)

`material` takes exactly one source (`SPEC_MATERIAL_INVALID` otherwise), plus an optional
`safety_factor` (1-10) that overrides the preset's:

- `{"preset": "pla-nominal-v1"}` (**published_nominal**, the default): E_xy 2.3 GPa,
  E_z 0.85 E_xy, nu 0.35, G = E/(2(1+nu)), S_xy 40 MPa, S_z = S_zshear = 20 MPa, SF 4,
  1240 kg/m3 (sources in `docs/stage-3-plan.md`). Unchanged since M1.
- `{"datasheet": {e_xy_pa, tensile_xy_pa, e_z_pa?, tensile_z_pa?, nu?, density_kg_m3?,
  label?}}` (**datasheet**): S_xy = `tensile_xy_pa`; **S_z = S_zshear = min(tensile_z_pa,
  0.5 S_xy)** (0.5 S_xy without a Z value); E_z = `e_z_pa` or 0.85 E_xy; nu default 0.35,
  G = E/(2(1+nu)); SF 4; density 1240. Choice: S_zshear follows S_z, as in the nominal
  preset. Every datasheet run warns `MATERIAL_DATASHEET_Z`: a datasheet "vertical", "Z" or
  "XZ" column is usually not interlayer tension (the bar often has its layers along the
  load), and the warning gives the S_z used.
- `{"file": "tuned.json"}` (relative to the spec): a preset JSON in the `MaterialPreset`
  layout, as `material-tune-beam` writes (**kitchen_table_tuned**). A file whose S_z or
  S_zshear exceeds `z_knockdown` S_xy is capped with the warning `MATERIAL_S_Z_CAPPED`.

Every preset is checked (positive moduli, strengths, density and SF; SPD stiffness;
`MATERIAL_INVALID`). `spec.resolved.json` and `report.json` carry the resolved preset;
`source` says which kind it is. Every report (`report.json` `material_assumption` and the
first `assumptions` entry, the summary line on stdout, `check.json`, and the
`material-tune-beam` output line) states the **material assumption**: solid print, 100%
infill, 4 walls, 0.2 mm layers, 0.4 mm nozzle; sparse infill invalidates the numbers.

**`gendesign material-tune-beam --input BEAM_JSON --out PRESET_JSON`.** Input:

```json
{"base": {"preset": "pla-nominal-v1"}, "orientation": "flat",
 "length_mm": 100, "width_mm": 10, "thickness_mm": 3,
 "points": [{"load_n": 1.96, "deflection_mm": 3.1}, {"load_n": 4.9, "deflection_mm": 7.8}],
 "id": "my-pla-flat", "label": "..."}
```

A cantilever clamped at one end with a weight hung `length_mm` from the clamp edge;
`thickness_mm` is the depth along the load, `width_mm` across it; deflection at the load
point from the unloaded position. `base` is any material source above (default the nominal
preset; a `file` is relative to the input). `flat`: printed lying flat, loaded across the
layers' plane, bending stress along the layers, so it measures **E_xy** (scales E_xy and
G_xy). `upright`: printed standing (length along Z), so bending stress crosses the layers and
it measures **E_z** (scales E_z and G_xz).

- Fit: delta = F L^3 / (3 E I), I = w t^3 / 12, least squares through the origin:
  c = sum(F delta) / sum(F^2), E = L^3 / (3 I c). Residual: rms of delta_i - c F_i, also
  relative to the rms deflection, and the largest; at least 2 points (`TUNE_BEAM_INVALID`).
- scale s = E_fit / E_base of that axis. **Strength is never raised:** when s < 1 the
  allowables of that axis scale by s (flat: S_xy and S_xy_comp; upright: S_z and S_zshear);
  then S_z, S_zshear <= z_knockdown S_xy is re-applied.
- A flat fit with s < 1 also scales E_z and G_xz by s, keeping the base E_z / E_xy ratio
  (`TUNE_Z_SCALED_WITH_XY`; review fix: before, a soft flat beam left E_z at the base value,
  1.9 x the tuned E_xy, which moved the governing point to an interlayer spot). E_z is never
  raised by a flat fit. `TUNE_E_Z_ABOVE_E_XY` warns whenever the result has E_z > E_xy.
- Warnings in the record and on stderr: `TUNE_FEW_POINTS` (< 3), `TUNE_LARGE_DEFLECTION`
  (> 10% of L), `TUNE_SHORT_BEAM` (L/t < 10: shear and clamp compliance make E read low),
  `TUNE_POOR_FIT` (relative residual > 5%), `TUNE_FAR_FROM_BASE` (s outside 0.5-1.5),
  `TUNE_ALLOWABLES_FINAL` (the final S_xy, S_z, S_zshear whenever tuning changed them, since
  a base datasheet note such as `MATERIAL_DATASHEET_Z` gives the values before tuning).
- Output: the preset with `source: kitchen_table_tuned`, `id` (default
  `<base id>-tuned-<orientation>`), a label, a `basis` sentence with the fit, and `tuning`
  (geometry, points, I, c, base and fitted modulus, s, residuals, whether strength was
  scaled, warnings). A spec uses it as `"material": {"file": "PRESET_JSON"}`.

Measured (`tests/material.rs`): synthetic deflections of a 100 x 10 x 3 mm beam with E =
1.9 GPa (flat) and 2.2 GPa (upright) come back to 1e-12 relative with zero residual; with
+-1% alternating noise the fit is within 1% and the relative residual is reported.

### optimizer (all optional)

| Field | Default | Meaning |
|---|---|---|
| `penal` | 3 | SIMP exponent. |
| `emin` | 1e-6 | Emin / E0. |
| `move_limit` | 0.2 | OC move limit. |
| `adaptive_move`, `min_move` | true, 0.001 | Per-cell move limit: × 0.7 when a cell's step reverses direction, × 1.2 otherwise (capped at `move_limit`). Reset when β changes. |
| `eta` | 0.5 | Projection threshold. |
| `beta_start`, `beta_max` | 1, 16 | Heaviside β continuation (doubling). |
| `beta_interval` | 40 | Double β after this many iterations, or earlier when the design has settled (see `change_tol`). β above 64 gives a warning. |
| `max_iterations` | 300 | |
| `change_tol` | 0.01 | The design has **settled** when max \|Δx\| < tol, or when, over each of the last `objective_window` iterations at the current β, max \|Δρ_phys\| < tol and the objective range is within `objective_tol` (relative). The second test ignores design variables whose filtered density is saturated by the projection, which can keep max \|Δx\| high indefinitely. Converged when β = β_max, the design has settled and at least `min_iterations_at_beta_max` (5) iterations have run at β_max. |
| `objective_tol`, `objective_window` | 1e-5, 10 | See `change_tol`; a window of 0 turns the stagnation test off. |
| `oc_volume_tol` | 1e-6 | OC stops its search for the volume multiplier when \|volume − target\| is within this. The search is warm-started from the previous multiplier (Illinois regula falsi in log λ, about 4 volume evaluations per update). Updates that cannot reach the target within the move limits are counted, logged per row (`oc_volume_error`) and warned about. |
| `rtol_early`, `rtol_late`, `rtol_final` | 1e-2, 1e-3, 1e-5 | PCG relative residual: early (β < 8), late (β ≥ 8), and for the final evaluation. Solves are warm-started from the previous displacement. |
| `max_pcg_iterations` | 20000 | Per solve. Non-converged solves are counted and reported. |
| `normalize_cases` | true | See the load case section. |
| `checkpoint_every` | 10 | Write `checkpoint.bin` every N iterations (0 turns this off). |
| `threshold` | 0.5 | Physical density at which a Design cell becomes solid in the part. |
| `overhang_filter` | absent (off) | `{"enabled": bool (false), "angle_deg": 45}`. Langelaar's layer-wise AM filter (M5, see below). Absent from `spec.resolved.json` when not given, so specs without it resolve and hash as before. |

### Overhang filter (M5, `optimizer.overhang_filter`)

Langelaar, "An additive manufacturing filter for topology optimization of print-ready
designs", Struct. Multidisc. Optim. 55 (2017) (2D: 54, 2016), implemented from the
equations (`src/am_filter.rs`; no code copied). The grid is in the printer frame, so layers
are k = const along printer +Z, printed from k = 0, which is taken as the bed. With x̃ the
density-filtered field (the blueprint) and ξ the printed field:

- layer 0: ξ = x̃ (the bed supports everything);
- above: ξ_i = smin(x̃_i, Ξ_i), Ξ_i = smax(ξ_j, j in S_i), with
  smax = (Σ ξ_j^P)^(1/Q), Q = P + ln N_i / ln ξ0, and
  smin(x, Ξ) = (x + Ξ − sqrt((x − Ξ)² + ε) + sqrt ε) / 2;
  P = 40, ξ0 = 0.5, ε = 1e-4 (the paper's values), N_i the supports inside the grid.
  smax is evaluated scaled by the largest support, so it does not underflow.
- S_i: the cells one layer down within horizontal distance h / tan(angle) of the cell
  below. 45° gives the cell below and its 4 face neighbours (Langelaar's 3D stencil): a
  wall may lean out one voxel per layer along x or y (diagonally 1.41 voxels, about 35°).
  Angles in (0, 45] are accepted; smaller angles give larger discs. Steeper limits would
  need supports several layers down and are refused (`OVERHANG_ANGLE_INVALID`).
- Frozen cells: Preserve cells print as 1 whatever lies below them and support the cells
  above (their own overhangs are as modelled and stay in the printability report).
  Obstacle and Outside cells are 0 and support nothing, so material cannot start above a
  keep-out.

The chain is x → density filter → overhang filter → projection → SIMP. The OC volume
constraint and the volume gradient use the printed field too. Sensitivities run the
adjoint layer by layer from the top (the paper's multiplier recursion); both passes gather
in a fixed order, so results do not depend on the thread count. `fd_sensitivity_overhang_filter`
(T2 with the filter on) matches central differences to 6e-8 relative; the unit tests check
the adjoint cell by cell and that floating or two-cells-out material is erased while
material on the bed, on a preserve body or leaning one cell per layer stays. The exact
output contours the printed field, so the surface is the filtered design. smin leaves
about 0.01 in unsupported cells (the sqrt ε term), far below the contour level.

Two properties of Langelaar's smax worth knowing (measured in the M5 review):

- **ξ can exceed 1 slightly.** Because Q < P, smax of several solid supports is above 1
  (5 supports at 1.0 give 5^(1/37.7) ≈ 1.044, and smin(1, 1.044) ≈ 1.004). Measured ξ
  reaches about 1.004. The Heaviside projection absorbs this at high β; early in the β
  continuation solid cells count about 1% stiffer and the volume is overstated by a
  similar amount. It is not clamped, because a clamp would break the adjoint.
- **The slope at zero density is near-singular.** With one nonzero support, smax ≈
  ξ^(P/Q) with P/Q ≈ 1.06, whose derivative goes to 0 only in the limit (0.41 at ξ = 5e-7).
  The code returns the limit 0, so finite differences and the adjoint disagree when every
  support of a cell is exactly 0 (relative error up to about 50 in a constructed case;
  3e-7 to 1.4e-4 on every other field tested). As OC updates are multiplicative, a design
  variable at exactly 0 stays 0, so an empty support region gets no gradient pulling
  material back under what it should carry. Not seen to matter in the M5 runs; if
  unsupported regions are ever seen to freeze, floor the design variables (e.g. 1e-3).
- **Preserve bodies count as support wherever they are.** A preserve body that itself
  floats (nothing under it in that orientation) still lets filtered material stand on
  it, so "filter on" does not mean the whole part prints without support: the preserve's
  own underside stays in the printability report and the score. `generate` warns about
  it (`OVERHANG_FILTER_FLOATING_PRESERVE`).

Demo (`outputs/stage3-m5-20261104/nema17-supportless`, the M3 mount spec with the filter
at 45°, strength gating on) compared with M3:

- overhang above the bed: 984 mm2 (M3: 2461);
- overhang over part material: 263 mm2 (651);
- flat down-facing: 131 mm2 (282);
- mass: 43.3 g (44.6);
- belt_x compliance: +11%;
- SF: 7.75 (14.30), passing the target of 4.

What remains:

- on the TO surface, 442 mm2 is at 35-45° tilt (the leaning limit after contouring);
- 178 mm2 is at 25-35°. This comes from the 5-point stencil: a diagonal lean of 1.41
  voxels per layer is about 35°;
- 174 mm2 is under 25°, where contouring and smoothing meet frozen bodies;
- preserve faces add 161 mm2. Mostly this is the flat foot underside at printer z = 12
  and the tops of the M5 holes, which the filter cannot change;
- keep-out roofs add 28 mm2.

8 and 3 threads give identical outputs.

## Orientation sweep and variants gallery (M5)

```
gendesign orient-sweep --spec SPEC_JSON --out DIR [--candidates +X,-X,+Y,-Y,+Z,-Z] [--bed-face REGION]
    [--screen-voxel-mm H] [--screen-iterations N] [--overhang spec|off|on|on:ANGLE] [--run-top N | --run-winner]
    [--threads N] [--solver jacobi|gmg|auto|cuda] [--progress] [--quiet]
gendesign variants --spec SPEC_JSON --out DIR --vf 0.10,0.15,0.20,0.25 [--overhang spec|off|on|on:ANGLE|both]
    [--strengthen] [--threads N] [--solver jacobi|gmg|auto|cuda] [--progress] [--quiet]
```

Code: `src/sweep.rs` (both commands) and `src/render.rs` (PNG renders). Both commands
write a derived spec per candidate (`DIR/.../spec.json`; mesh paths stay relative to the
original spec's folder) and run it as an ordinary `generate` into its own folder, one after
another. A candidate can therefore be reproduced with `generate`, and everything except
the `seconds` fields is bit-identical for any thread count (`tests/sweep.rs` checks the
parts and renders at 1 and 3 threads). Nothing changes for `generate`. Inside the sweeps,
a part below its strength target is kept as `part.rejected.stl` (the
`RunOptions::keep_rejected` flag; `generate` never sets it) so that it can be measured
and shown. It is never `part.stl`.

**Measured per part** (`PartMetrics`, from `report.json` and the STL on disk):

- mass and volume;
- SF achieved, plus the minimum in-plane and interlayer SF over cases and support sets;
- the governing mode;
- maximum displacement from the strength reanalysis;
- bed contact;
- overhang area beyond 45° and flat down-facing area (the printability rules);
- horizontal holes over 8 mm;
- extent and fit;
- the support column: the sum, over overhang triangles, of projected area × free drop to
  the bed or to the part below (a downward ray cast);
- print time = (part volume + 15% of the support column) / 9 mm³/s. This is crude; slice
  the part to know.

**orient-sweep.** Every candidate up axis (default all six) is screened by one short run
of the spec, with these changes:

- voxel 1.5 × the spec's voxel, or `--screen-voxel-mm`;
- the filter radius raised to 1.5 h if needed;
- at most 120 iterations, or `--screen-iterations`, with β doubling every N/6 iterations;
- auto-strengthen off and no checkpoints;
- the overhang filter as in the spec, unless `--overhang` says otherwise.

A turn about printer Z changes only the bed fit, because the material is the same in
every in-plane direction. So each axis is screened at 0°, or at 90° if 0° does not fit;
`+Y@90` forces a turn. `--bed-face REGION` (a plane region) keeps only orientations that
put that face pointing straight down and on the bed. The others are listed as
`infeasible` with the reason, as are orientations that exceed the build volume.

Ranking is by points, lower is better. One point is about one print hour:

- 1.0 × print hours (including support);
- 0.1 × overhang cm², for support scars and clean-up;
- 1.0 × target SF / interlayer SF: the share of the Z allowable used, the Z weakness;
- 10 × max(0, 1 − SF/target): strength shortfall at the spec's volume fraction;
- +1 if bed contact is under 150 mm²;
- +1 per horizontal hole over 8 mm, which needs bridging or support inside a bore that
  should fit.

Ties go to the earlier candidate. `orient-sweep.json` holds every term and metric, and
`orient-sweep.md` holds the table, a one-line explanation of why the winner beat the
runner-up, and two renders per candidate.

`--run-top N` runs the full spec for the N best screened orientations into
`DIR/full/<orientation>/`, using the spec's own voxel, iterations and auto-strengthen.
It scores those runs with the same formula and sets `recommended` to the best full-run
score (only parts that were written count). When the best two full-run scores are within
0.5 points (`sweep::TIE_POINTS`), there is no winner: `recommended` is null,
`no_clear_winner` names both, and the notes list what differs between them (overhang,
support column, interlayer SF, print time, horizontal holes) so the choice can be made on
what matters for the part. Full runs use the same `--overhang` setting as the screen.
`--run-winner` is the same as `--run-top 1`. Without full runs, `recommended` is the
screen winner, and when its lead is under 1.5 points a note says it is not confirmed.

**Use `--run-top 2` (or more) when the top screen scores are within about 1 point.**
Screen parts are coarse and short-run, so compare them with each other, never with a
full run. On the NEMA 17 mount (`outputs/stage3-m5-20261104/nema17-orient`):

- The screen's interlayer SF for +Z moved from 10.6 at 2 mm voxels to 4.1 at 1.5 mm. The
  full run gives 8.6.
- The screen's overhang for +Y was 1922 mm2; the full run gives 2461 mm2.
- So the screen order of the two leaders (+Y 3.34, +Z 4.21) does not survive at full
  resolution. That README has the details.

**variants.** For each overhang setting (`both` = off and on at 45°) and each volume
fraction, the spec runs at full resolution with only those values changed. Auto-strengthen
is off unless `--strengthen` is given, so each variant keeps its volume fraction, and a
variant below the SF target is shown as "below target (not written)". The setup step
(intake and classification, about 0.3 s on the mount) is the only work shared between
variants, and it is cheap, so each variant runs independently. Warm-starting one variant
from another would make results depend on the sweep order and no longer match a plain
`generate`.

The command writes:

- `variants.json`;
- `index.md`;
- `index.html`, a table plus cards with three renders each (iso front, iso back, from
  below), on one scale per view so sizes compare by eye;
- `lightest_passing`.

**Renders** are orthographic, z-buffered, 2×2 supersampled and flat-shaded per triangle.
Facets and any stair-steps therefore stay visible, and nothing is smoothed for display.
Overhang triangles are orange. They are written as PNG by a built-in encoder
(fixed-Huffman deflate), with no new dependency.

## Printability (M3)

`crate::printability::report` screens the part as written (`part.stl` on the bed, or the
rejected candidate when the strength check fails) for the Ender-3 S1 and the solid recipe.
`report.json` `printability` (exact and voxel output; nothing hashed changes) and
`check.json` `printability` hold:

- **Build volume:** box, extent against the usable 210 x 210 x 260 mm, within the bed
  margins, on the bed (`PRINT_OUTSIDE_BUILD_VOLUME`, `PRINT_NOT_ON_BED`).
- **Bed contact:** downward triangles with all corners within 1e-3 mm of z = 0
  (`PRINT_SMALL_BED_CONTACT` under 150 mm2; `generate` already warns `SMALL_BED_CONTACT`,
  so it does not repeat it).
- **Overhangs:** downward area steeper than 45 degrees from vertical (unit normal n_z <
  -sin 45), bed contact excluded, and the part of it within 5 degrees of horizontal (flat
  downward faces above the bed). Vertex-connected patches; the 10 largest are listed with
  area, flat area, centroid (part frame and bed frame) and box (`PRINT_OVERHANGS`).
- **Holes:** every cylinder selector in the spec, hole (facets face the axis) or boss, its
  diameter and axis elevation; a hole whose axis is within 30 degrees of the bed plane and
  whose diameter exceeds 8 mm needs bridging or a teardrop (`PRINT_HORIZONTAL_HOLE`). Holes
  that are not selectors are not seen; the box path has none.
- **Thin walls** on the re-voxelized part of the strength analysis (its grid, h/2 or h): an
  opening by a ball. A core cell lies at least rc = 0.6 mm + h/2 (centre to centre, exact
  separable EDT) from every void cell; a solid cell farther than sqrt(3) rc from every core
  cell is thin. A wall thinner than 1.2 mm has no core. The sqrt(3) reaches the corners of
  thick blocks, which a true opening shaves off (choice; it also lets a thin fin go
  unflagged within about 0.6 mm of a thick body). Volume, fraction, and 26-connected regions
  (10 largest with centroid and box, `PRINT_THIN_WALLS`). It is a voxel-resolution screen:
  at h/2 = 0.5 mm a 1.0 mm wall is 2 cells (thin), 1.5 mm is 3 (not); edges and tips of
  tapered members show too. Absent when no analysis ran.
- **Mass** at 100% infill (mesh volume x preset density), **print time** volume / 10 to
  volume / 8 mm3/s in hours (crude; slice to know), and the **recipe**: PLA, the printer's
  nozzle, 0.2 mm layers, 4 walls, 100% infill, supports per the overhang report, brim when
  the bed contact is small.

Printability warnings also go into `report.json` `warnings`. Measured on the M2 reference
part (`check-part`, 71,390 triangles, analysis grid h/2): 0.05 s; 2341 mm2 bed contact,
1836 mm2 overhang in 27 patches (the largest, 1660 mm2, spans the part's 60 mm width within
11 mm of the bed, mostly faces 5-18 degrees off horizontal at z = 2-6 mm; 10 mm2 flat; not
inspected in a slicer), M5 holes horizontal at 5.5 mm (no bridging), 14.2 mm3
(0.04%) thin in 33 regions (the largest at the plate's top edge, part z = 76 mm, where M2
noted one-voxel fins), 44.8 g, 1.0-1.3 h. On the box regression specs (voxel parts): the
cantilever (h = 1, 1-2 voxel members) is 50% thin at 0.5 mm voxels; every downward face of
a voxel part is flat.

## check-part (M3)

```
gendesign check-part --spec SPEC_JSON --part PART_STL --out DIR [--frame part|printer] [--z-shift MM] [--threads N] [--solver jacobi|gmg|auto|cuda] [--quiet]
```

Runs the strength reanalysis ([Strength check](#strength-check-m3)) and the printability
report on an existing closed part mesh (STL, binary or ASCII), under the spec's
orientation, material, loads, supports and support variants. The spec is built as for
`generate` (mesh intake, grid, selectors), without optimizing.

- `--frame part` (default): the mesh is in the spec's part frame (as modelled, or edited by
  the owner); it is rotated into the printer frame and its lowest point defines the bed.
- `--frame printer`: the mesh is as `generate` writes it, on the bed; it is moved down by
  `--z-shift`, or by `part.extraction.z_shift_mm` of a `report.json` next to it
  (`CHECK_Z_SHIFT_UNKNOWN` if neither).
- A part outside the spec's grid by more than 2 h is refused (`CHECK_PART_OFF_GRID`: wrong
  frame or shift). An open or non-manifold mesh is not analysed (`verdict: not_run`).
- The target SF is `strength.target_sf` or the material's. There is no auto-strengthen and
  no compliance comparison (there is no optimizer run).
- Writes `check.json` (name, spec and part files, frame, z shift, material and the material
  assumption, assumptions, the mesh check, `strength` {verdict `pass`/`fail`/`not_run`,
  target, SF, message, hint, governing, the full analysis}, `printability`, warnings, what
  is not modelled, timing, summary) and `stress.vti` (the analysis fields, bed frame).
  Earlier `check.json` and `stress.vti` in `--out` are deleted first.
- Exit status: 0 on pass; non-zero with `CHECK_PART_STRENGTH_FAILED` (with the governing
  location and the hint) on fail, `CHECK_PART_NOT_ANALYSED` when not run.

Measured on the M2 reference part (`.work/stage3-m3/baseline/nema17-m2-run/part.stl`, M2
spec, 8 threads): pass, SF 43.69 (in-plane principal, `belt_x`, case supports, part
(-29.8, 10.2, 1.2) mm), 1,417,640-cell analysis grid at h/2, 8.5 s wall, peak RSS 2.0 GB;
the same mesh moved to the part frame (`--frame part`, 3 threads) gives the same SF and
solid cell count. With every load of that spec times 20 it fails at SF 2.18 and exits 1.

## Classification (M1, boxes)

The rules apply in this precedence, highest first:

1. **Obstacle core**: any positive-volume overlap with an obstacle box. This is
   conservative: holes come out at least as large as modelled, rounded up to voxels.
   An obstacle cuts a preserve box, which is how a hole through a preserved pad is
   modelled.
2. **Preserve**: any positive-volume overlap with a preserve box. This is
   conservative, so thin features survive.
3. **Dilated obstacle**: overlap with an obstacle grown by `obstacle_dilation_mm`.
4. **Design**: the cell centre is inside a design box.
5. **Outside**.

Obstacle and Outside cells stay in the grid at Emin, and their nodes that touch no
Design or Preserve cell are pinned. Design cells within one filter radius of a Preserve
cell start at ρ = 1 (the collar); all other Design cells start at `volume_fraction`.
The filter averages over Design and Preserve cells only.

## Mesh bodies (M2)

`{"name": "...", "file": "bolt.stl", "object_id"?: 3}`. `file` is STL (binary or ASCII)
or 3MF, relative to the spec file's directory, in the part frame, mm. `object_id` is
required when a 3MF holds several objects and refused on an STL. Names are unique per
role.

Intake welds each body (`meshops::weld`, 1e-6 mm or two f32 epsilons of the largest
coordinate, whichever is larger; deterministic), flips a body whose whole-mesh signed
volume is negative (warning `MESH_BODY_INVERTED`), and refuses anything that is then not
a closed, manifold, consistently oriented solid without degenerate triangles
(`MESH_BODY_NOT_CLOSED_SOLID`, with the counts). A body may hold several shells. A shell
with negative volume must lie inside a positive one, where it is a cavity; otherwise it is
`MESH_BODY_SHELL_INVERTED`, with its box.

Each preserve/obstacle pair whose boxes share volume is intersected by boolean, in the
part frame. Overlap above 1e-3 mm³ + 1e-8 mm × (sum of both areas) is
`PRESERVE_OBSTACLE_OVERLAP [preserve / obstacle]`, with the volume. Touching is fine.
So in the mesh pipeline an obstacle does **not** cut a preserve body (unlike M1 boxes):
holes are cut in the preserve body itself.

The grid hull is the design ∪ preserve vertices after rotation. Rotations are signed
axis permutations and each axis gets one translation, so faces bit-identical on an axis
plane in the part frame stay so in the printer frame.

## Selectors (M2)

Regions resolve in the part frame to area-weighted surface patches on preserve-body
triangles, then rotate to the printer frame. All surface regions must match something,
used or not; a miss is `REGION_EMPTY [name]`. An unknown `body` is `REGION_BODY_UNKNOWN`.

- `{"plane": {"point", "normal"}, "within"?, "body"?, "tolerance_mm"?}`: all three
  vertices within max(chord, 1e-4) of the plane, facing along `normal` (facet normal dot
  ≥ 0.9). Opposite faces do not match.
- `{"cylinder": {"point", "axis", "radius_mm"}, "within"?, "body"?, "tolerance_mm"?}`:
  all three vertices within max(2 chord, 1e-3) of the infinite cylinder, facet normal
  radial at the centroid (dot ≥ 0.9, either sign, so inner and outer walls both match).
  A coaxial cap does not match. The area is that of the tessellation: a 0.005 chord on a
  4 mm radius is 4e-4 short of the true circle. Selected facets must stay within `chord_mm`
  (plus f32 rounding) of the stated radius at their corners, edge midpoints and centroids,
  or the run stops before optimizing with `REGION_TESSELLATION_TOO_COARSE`: check (c)
  measures against this tessellation, so a coarse one would read as near-zero error.
- `{"min", "max", "tolerance_mm"?}` with one thin axis: the M1 plane patch. In the mesh
  pipeline it selects coplanar triangles facing either way, cut to the rectangle.
- `{"min", "max"}` with no thin axis: volumetric, supports only, with the M1 node rule
  (default h/2). It selects no faces: it is not an interface (warning
  `SUPPORT_NOT_A_SURFACE`), cannot take a load, and listing it in `interfaces` is an
  error.
- `within: {min, max}` cuts triangles exactly (Sutherland-Hodgman), so a sub-rectangle has
  its true area even on a two-triangle face. A triangle within the selector tolerance of
  a bound on that side is not cut, so round-off cannot shave CAD triangles. A cut patch
  has `clipped: true`.

`tolerance_mm` is the support capture distance, not a selection tolerance.

**Loads on patches.** Each triangle is bisected on its longest edge until all edges are
at most h/4, and each piece's centroid carries its area. So the force share and the first
moment are exact, and slivers cost samples only along their length.

- `force_n` alone: uniform traction with this resultant, acting through the patch
  centroid (`kind: "force"`).
- `moment_nm` (any direction), `force_n` with `moment_nm`, or `force_n` with `at_mm`
  (M3): a **rigid-patch** distribution of the force F and the moment M about the area
  centroid c, where `at_mm` adds `(at − c) × F`. Per sample,
  `f_i = w_i (F / W + (J⁻¹ M) × (r_i − c))`, with W = Σ w_i and
  `J = Σ w_i (|r_i − c|² I − (r_i − c)(r_i − c)ᵀ)`. That reproduces F and M exactly for any
  patch, flat, cylindrical, with holes or cut by `within`. A direction in which J is below
  1e-9 of its largest eigenvalue (all samples on a line) cannot carry a moment component
  above 1e-9 |M| (`LOAD_MOMENT_PATCH_DEGENERATE`). `kind` is `moment`, `force_and_moment` or
  `force_at_point`; `intended_moment_nm` is the total about the centroid and `at_mm` is
  recorded (printer frame). Measured on a 40 x 30 x 10 plate: F within 3.4e-10 N and M
  within 2.6e-13 N·m on a plain plane patch, the face with a ⌀8 hole and the hole wall.
  The old restriction (moment along the normal or axis only) is gone. This is how a belt
  force acts at the pulley: on the reference mount `at_mm` adds the 0.70 N·m arm.
- A sample deposits on the active corners of its cell, renormalized. If none, it goes to
  the nearest cell with all corners active whose box is within 2h (ties to the lowest
  cell, counted in `relocated_points`, warning `LOAD_POINTS_RELOCATED`); else
  `LOAD_POINT_WITHOUT_ACTIVE_NODE`.
- Force reaching a fixed DOF is absorbed with the warning `LOAD_ON_FIXED_DOFS`, as in M1.
  A default-tolerance support captures nodes within h of its patch, so a load patch
  meeting a support face loses some load.

**Supports on patches.** Preserve-touching nodes within `tolerance_mm` (default h) of the
patch. All cases still need one support set.

## Classification (M2, meshes)

1. **Preserve**: cell centre inside a preserve body, or a preserve triangle enters the
   cell (triangle/box SAT against the box shrunk by 1e-6 h, so a face lying on a grid
   plane does not claim the neighbouring cell). This is the plan's "centre or any corner
   inside, or a triangle overlaps": a corner strictly inside means the whole cell is
   inside or the boundary crosses it, so it adds no cell. Testing corners directly would
   add a layer on grid-plane faces whose side depends on the ray offset, hence on the
   orientation. Every preserve vertex is in a Preserve cell.
2. **Obstacle**: centre or any corner strictly inside an obstacle (more than 1e-6 h from
   its surface), or within `obstacle_dilation_mm` of its triangles (plus 1e-9 h so
   symmetric points stay tied). `dilation_removed_cells` counts cells that would be Design
   but for the distance part. An obstacle thinner than the lattice spacing with zero
   dilation can miss every sample; the output boolean still removes it.
3. **Design**: centre inside a design body.
4. **Outside**.

Inside tests are scanline parity along X per (j, k) row, in parallel, collected in order.
The sample lattice is offset by (√5−2, √2−1, √3−1)/1000 of h. Edge tests are exactly
antisymmetric with a symbolic tie-break, and a row with an odd crossing count retries at
a larger offset (up to three times, then `CLASSIFY_ODD_CROSSINGS`).

Measured: 250,000 cells with a 101,760-triangle preserve sphere and a 101,760-triangle
obstacle sphere classify in 0.13 s on 1 thread and 0.06-0.08 s on 8, with the whole setup
including intake at 0.6 s (`timing_250k_cells_100k_triangles`).

## Booleans in the mesh pipeline (`meshops`)

`MeshBoolean` is implemented by boolmesh 0.2.2 through `crates/meshops/src/boolean.rs`,
default features off. Run booleans with the interface body as `a`: it stays exact and `b`
yields by a sub-chord offset (about 8e-5 mm at 82 mm) where they are coplanar within
round-off. Faces bit-identical on one axis plane are left to boolmesh's symbolic
handling, so an overlap thinner than about 8e-5 mm reads as zero. An empty result is an
empty mesh, not an error. Flat regions are re-triangulated canonically because boolmesh
iterates a seeded `HashMap`.

## Exact output (M2, `output = exact`)

1. **Field.** The filtered density (before projection), Design cells only, Preserve
   cells 1, contoured at the level the projection maps to `optimizer.threshold` (so the
   same cells are inside as in `rho_phys`). The near-binary `rho_phys` would put every
   crossing near an edge midpoint, and a wall sloped at 1 in n would come out as
   1-voxel terraces n voxels apart. Then a Gaussian (`field_smooth_mm`) over Design and
   Preserve cells, normalised by the weight on them so walls against obstacles and the
   grid edge do not move; Preserve cells keep their value. Before the blur, the field is
   carried into Obstacle and Outside cells for the obstacle dilation plus two voxels (each
   new layer takes the mean of its known face neighbours). That distance is straight-line,
   so the number of face-neighbour layers is ceil(sqrt(3) x distance / h): a cell that far
   away diagonally is up to sqrt(3) times as many face steps away (M3 fix: with distance / h
   layers the front fell short where the pulley cylinder meets the belt keep-out of the
   reference mount, leaving 1 mm stair-steps beside the exact cut on 26 face-outline edges;
   with the fix, 0; the M2 spec rerun gives the same holes, ripple and flat faces, volume
   36.15 against 36.17 cm3). The surface then runs past the
   voxelized, dilated keep-outs and the design-space boundary instead of stopping on their
   voxel staircase, and the exact booleans cut the real CAD faces there. Material can
   therefore fill the dilation margin up to the actual obstacle; check (d) still applies.
   The outer layer of Preserve cells first takes the mean of its Design neighbours
   (deeper Preserve cells stay 1). Otherwise nodes on a preserve face would average 1 with
   the design beside it, leaving a skin about half a voxel thick on the face wherever the
   design is mostly empty, with an outline on voxel lines. The surface now closes inside the
   preserve body, and the exact union shapes the junction.
   Taubin locks only vertices next to Obstacle or Outside cells the field did not reach, or
   off the grid.
   **Nodal field.** Mean of that over incident Design and Preserve cells; nodes with
   none are 0. Two extra lattice rings: the inner copies the nearest grid node, so the
   surface spills about 1.5 h past the grid and the design intersect cuts crisp faces
   there; the outer is 0, so the surface closes.
2. **Marching tetrahedra** (`mtet`), Kuhn 6-tet split at `optimizer.threshold`. A node is
   inside when strictly above it, so a value exactly at the threshold reads as outside:
   a void face on a preserve face stays inside the preserve body. Crossings stay 0.05 of
   an edge from both nodes, so no vertex lies on a grid plane and no triangle collapses.
   Closedness is checked, not assumed.
3. **Small shells.** Bodies and sealed voids under 0.5% of the volume are dropped
   (`TO_SMALL_COMPONENTS_DROPPED`); dropping a void fills it.
4. **Taubin** (`smooth_passes`). Vertices next to unreached Obstacle or Outside cells, or
   off the grid, are locked.
5. **QEM decimation**, only above `max_triangles` less the preserve and obstacle
   triangles (at least a quarter of `max_triangles`), error bound h/4
   (`DECIMATION_STOPPED_ABOVE_TARGET` if the bound stops it). CAD bodies are never
   decimated. The kept reference part stays under budget at h = 1, so it is not decimated.
6. **Booleans.** `M = (((M_to ∩ Design) − KeepOuts) ∪ Preserve) − Obstacles`, in the
   printer frame, interface bodies as the exact operand.
6b. **CAD slivers (M5).** Free space narrower than `SLIVER_MM` (0.1 mm) between two CAD
   walls (obstacle or design-space faces) holds no printable material, but M_to runs into
   such a gap and the exact subtraction leaves a fin there. On the M3 mount the belt
   keep-out's inside corner (part x = ±13, z = 74) lies 0.036 mm outside the M3 access
   cylinder, which left a 0.03-0.06 mm fin, 2.6 mm tall, standing on the face below the
   belt band. Voxels cannot see a gap that small, so it is cleaned on the mesh
   (`exact_output.slivers`, `CAD_SLIVERS_REMOVED`):
   - a part triangle (at least 1e-6 mm2) is thin when its centroid lies on a wall (within
     1e-6 mm) and its inward ray meets the part again within 0.1 mm on a wall. Triangles
     on preserve bodies, and gaps whose middle is inside one, are left as modelled;
   - thin triangles are joined across shared edges and across the gap (a triangle and the
     one its ray hit). A group is skipped when one of its edges borders a coplanar wall
     triangle that is still under 0.2 mm from another wall just across the edge: there two walls meet
     at an angle and the gap only narrows to a tip (a knife edge of a larger body, which
     is ordinary geometry; cutting it back would leave a step on the face). Where the
     thickness jumps at the edge (a fin standing on a face) the group is kept;
   - each group's convex hull (its vertices and the far-wall hit points), grown by 1e-3 mm
     so none of its faces is coplanar with a part face, is subtracted. The rest of the
     hull lies in keep-out space or outside the design. A cut that would remove more than
     twice the group's area x thickness is not applied (`slivers.rejected`,
     `CAD_SLIVER_KEPT`). Growing the hull cuts 1e-3 mm into the face a fin stands on.
     Without the growth boolmesh left sub-micrometre residue on near-coplanar faces whose
     triangulation changed between runs (non-deterministic output); with it the result
     was identical over repeated runs.
   On the M3 mount (re-extracted from its `density.vti`): both fins, 13 faces, 0.0085 mm3
   removed; 74,094 triangles (74,092 before), watertight, no degenerate triangles; holes,
   pitches, flat faces, screw seats and overhang area unchanged (worst hole vertex
   5.2e-6 mm off nominal). The M2 mount has no such gap and its part is byte-identical to
   the code before. Tips where a cylinder crosses a keep-out face at about 45° (M3 access
   against the belt band's lower face) remain as ordinary sharp edges. On the
   overhang-filtered mount (`outputs/stage3-m5-20261104/nema17-supportless`) the same two
   corner gaps are removed: 27 faces, 0.0084 mm3. There the +X fin tapers into the
   cylinder below it. The final taper rule requires that the far hit lands on a wall,
   so the fin is not taken for a knife edge. Cutting it leaves a step of about 0.03 mm.
7. **Fragments.** Other solids under 0.5% of the volume are dropped
   (`FRAGMENTS_DROPPED`), unless they carry preserve faces. Shells under 1e-3 mm3 are
   specks (`BOOLEAN_SPECKS_DROPPED`). Sealed cavities are filled
   (`ENCLOSED_VOIDS_FILLED`), because the output must be one surface for `inspect_3mf` and
   a sealed void does not print. One that holds or touches an obstacle, or is entirely
   preserve faces, is not filled and fails as `SEALED_CAVITY`, naming it.
8. **Placement.** The lowest point goes to z = 0 (`z_shift_mm`; `density.vti` moves with
   it), then `float32_safe` with 1e-5 mm collapse. A flat triangle left by f32 rounding is
   flipped; if flipping has not settled after 3 passes, its middle vertex is collapsed along
   the triangle's shortest edge, up to h/4 long, staying on the line through the triangle
   (`float32_collapsed_edges`). Check (c) measures the result.

**Keep-outs (addition to the plan's formula).** Voxels cannot resolve a bolt hole: every
cell of a 3.4 mm hole at h = 1 touches the wall, is Preserve, and the TO surface fills the
hole. Subtracting a slightly smaller shank then leaves a skin on the wall. Measured with
keep-outs off on the bracket fixture (⌀6.4 hole, ⌀6.2 shank):
`INTERFACE_COVERED [bolt]: 0.0000 of 60.2910 mm2 exposed`. So each cylinder interface
whose facets face the axis cuts M_to with a closed cylinder of radius r + 3 chord, over the
patch's axial extent + 3 chord, swept `hole_access_mm` further past each end (stopping at a
preserve face in the way). The preserve union restores whatever lay in the body. Measured
on a plate with a ⌀5 hole and no obstacle: 40% of the bore's section was capped just past
its end with the wall alone kept clear, none with the sweep.

- Only cylinder interfaces get one. A hole not listed as an interface, load or support
  can still be filled by M_to. The part is still written, with the warning
  `PRESERVE_WALL_COVERED [body]` and its box (see below). List every hole that matters.
- Past `hole_access_mm` M_to can still cross the axis. If no obstacle sits at that exit, the
  report warns `HOLE_AXIS_CROSSES_PART [region]` with the clear length. Model longer access
  with an obstacle.
- A boss (facets facing away from the axis) and a plane get none. If material covers
  them, check (c) refuses and names the region.

**Checks, on the files as written.** Any failure leaves no `part.stl` or `part.3mf`,
`part.written` false, the reasons in `exact_output.failures` and the summary, and a
non-zero exit status. All checks run, so all reasons appear together.

- (a) `part.stl` read back and welded exactly passes `meshops::check` (`PART_NOT_CLOSED`);
  `part.3mf` passes `inspect_3mf` with the same triangle count (`PART_3MF_INSPECT`,
  `PART_3MF_MISMATCH`).
- (b) One shell (`PART_NOT_ONE_COMPONENT`; `PRESERVE_UNCONNECTED [body]` when it carries
  preserve faces; `SEALED_CAVITY` for a cavity). `inspect_3mf` refuses any such mesh with
  `SURFACE_MULTIPLE_COMPONENTS`; that refusal is left to this check, so (a) stays true on
  a closed mesh, and `inspect_3mf_triangles` is 0 in that run.
- (c) Per interface: exposed area within 1e-4 relative of the CAD area
  (`INTERFACE_COVERED [region]`, which suggests an obstacle envelope), and deviation at or
  below `chord_mm` both ways, sampled at max(h/4, sqrt(area/5000))
  (`INTERFACE_DEVIATION [region]`). A sample set can only under-estimate the distance.
  A hole wall also needs line of sight: 25 rays over its section from mid-length, both ways,
  meeting no optimized material within `hole_access_mm` of the end (`HOLE_BLOCKED [region]`).
  Each end is in `interfaces[].bore_ends`. A preserve face closing the bore is CAD and is
  not a blockage. Rays can miss a feature finer than their spacing.
- (d) Intersection with each obstacle at most 1e-3 mm3 + 1e-8 mm x (sum of both areas)
  (`OBSTACLE_OVERLAP [name]`). An overlap thinner than about 8e-5 mm reads as zero
  (see Booleans). Boxes sharing no volume skip the boolean (`computed: false`).
- (e) Inside the usable build volume, inside the bed margins, lowest point at z = 0
  (`PART_OUTSIDE_BUILD_VOLUME`).

A step that cannot complete (a boolean error, for example) is `EXACT_PIPELINE_FAILED`, and
nothing is written.

**Covered walls (warning only).** Facets of a preserve body whose normal hits an opposing
facet of the same shell are a hole, slot or pocket wall. If such a connected wall is more
than 1e-4 short of exposed, the report lists it (`covered_walls`) and warns
`PRESERVE_WALL_COVERED`. It is not a failure, because filling an unlisted pocket can be
intended. Plain concave corners (an L section) are not reported. A hollow preserve body
ends up filled this way, since its cavity cells are Preserve and M_to fills them.

**How exposure is measured.** Output triangles in a patch triangle's plane within the
chord and facing its way (normals dot at least 0.9) are cut to its footprint, and the
pieces are summed. Whole-triangle matching would fail: the boolean re-triangulates flat
regions, so one triangle can run from a CAD face into coplanar TO material or across a
`within` cut. Material within one chord of a face counts as the face.

Output triangles carry no region tags in `part.3mf`; regions are recovered by geometry when
checked. The file does carry `ft:faces="1"` on the object and `ft:face="0"` on each triangle,
in a foreign namespace, because `inspect_3mf` requires them. Other readers should ignore
them; this has not been tried in a slicer.

## Outputs (in `--out`)

| File | Content |
|---|---|
| `part.stl` | Binary STL, mm, printer frame, on the bed. In exact mode, the boolean result above. Otherwise it is the blocky voxel part: thresholded density, made well-composed (edge or vertex contacts are repaired by adding a Design cell, or else removing one), and non-preserve fragments under 0.5% of the volume dropped. It is written only if it is closed, manifold, oriented, positive-volume, on the bed and inside the usable build volume. It is checked by reading the written file back. |
| `part.3mf` | Exact mode only: core 3MF plus the placeholder `ft:` attributes above, mm, object id 1, the same vertices and triangles as `part.stl`. |
| `density.vti` | VTK ImageData of cell fields `rho_phys`, `x`, `class` (0 design, 1 preserve, 2 obstacle, 3 outside) and `solid`. |
| `stress.vti` | Exact output with a strength analysis: the reanalysis fields, see [Strength check](#strength-check-m3). |
| `check.json` | `check-part` only: see [check-part](#check-part-m3). |
| `history.json` | One row per iteration: β, objective, compliance per case (J), volume and gray fraction, `change` (max \|Δx\|), `change_phys` (max \|Δρ_phys\|), OC trials and volume error, `solver` (backend name), PCG iterations and residuals per solve, `update_s` and `solve_s` (backend rebuild and solve wall time), and seconds. |
| `report.json` | Summary text, per-case final compliance and maximum displacement, `solver` (backend description), `solver_name`, `solver_info` (GMG: levels, Chebyshev bounds, coarsest DOF/bandwidth/shift, recoveries, block-Jacobi fallbacks and the config; null for Jacobi) and `solver_selection` (how it was chosen), PCG statistics, timing (with `update_s` and `solve_s`), mesh checks, mass, extent, `reactions` (per case: applied load, reactions on supports and inactive nodes, balance, per-patch forces and bolt bearing; see [Reactions](#reactions-m3)), `strength` (see [Strength check](#strength-check-m3)), `printability` (see [Printability](#printability-m3)), `material_assumption`, warnings, assumptions, and what is not modelled. Labelled F0/F1-nominal. In exact mode, `exact_output` adds checks (a)-(e), `failures`, triangle counts per step, step timings, per-body volumes, per-interface area and deviation, and per-obstacle overlap; `part.extraction` still describes the thresholded voxels in `density.vti`, apart from `z_shift_mm`. |
| `spec.resolved.json` | The spec with defaults, the transform, the grid, derived radii, class counts, the voxelized extent of each primitive, the load and support reports, and `support_variants` when the spec has any. |
| `checkpoint.bin` | `GDTOCKP2`, little-endian: iteration (u64), β (f64), iterations at this β (u64), OC multiplier (f64, NaN if none), case count m (u64), case normalizers (m × f64), cell count n (u64), then x, per-cell move limits and previous steps (3 × n × f64). The warm-start displacements are not stored, so a resume starts its solves cold. Resume: see [Host and service runs](#host-and-service-runs-m4). |

The gray fraction is the fraction of Design cells with 0.1 < ρ < 0.9.

## Host and service runs (M4)

A host study submits a **generation request** (`gendesign_contracts::generation::GenerationRequest`,
schema `schemas/v1/generation_request.schema.json`) with the service operation
`generation_submit`. It is this spec in another shape:

- `bodies`: name, role (`design_space`, `preserve`, `obstacle`) and source: `{"captured":
  {"object_id": N}}` (an object of the revision's captured surface 3MF, the `object_id` of the
  body's face-map bindings) or `{"box": {"min", "max"}}`.
- `regions`: the spec's selectors, unchanged. `load_cases`: grouped, each with its own loads
  and supports. `interfaces`, `orientation`, `material` (`preset` or `datasheet`, plus
  `safety_factor`), `target_sf`, `auto_strengthen`, `voxel_mm`, `min_feature_mm`,
  `volume_fraction`.
- `settings`: every other spec key, passed through (for example `optimizer`,
  `filter_radius_mm`, `support_variants`, `smooth_passes`); it may not repeat a modelled key.

`gendesign_topopt::generation::{spec_from_request, request_from_spec}` map the two;
`spec_from_request(request_from_spec(s)) == s` for any spec whose mesh bodies are objects of
`capture.3mf` (tested on the NEMA 17 mount and a box spec). Captured bodies become
`{"file": "capture.3mf", "object_id": N}` mesh bodies.

**Worker.** The service runs each job with `gendesign generation-worker WORK_DIR`
(`src/worker.rs`), one process for the whole loop. It writes `spec.json` (a CLI `generate`
of it is the same run), `out/` (the `generate` outputs), `history.jsonl` (one row per
iteration, tagged with the auto-strengthen attempt and its volume fraction target),
`previews/preview-NNNN.3mf` at every checkpoint (projected density contoured at 0.5 on the
optimization grid, printer frame; coarse, with voxel steps along frozen cells, no smoothing
or booleans: progress only, never the part), `progress.json` after every iteration and
`status.json` at the end. Exit code 0 means the run finished (whether a part was written is
in `report.json`), 3 that it stopped with a checkpoint, 1 that it failed.

**Cancel and resume.** Service `cancel` writes `WORK_DIR/cancel`; the worker stops after
the current iteration, writing `checkpoint.bin` for it, and copies it with
`resume/resume.json` (attempt, volume fraction target, iteration, four identities and the
SHA-256 of the copied `checkpoint.bin`; a checkpoint with a different hash is refused with
`GENERATION_RESUME_CHECKPOINT_MISMATCH`).
`generation_resume` requeues the job; the worker continues only when all four identities
match, otherwise it fails with `GENERATION_RESUME_IDENTITY_MISMATCH: <which>`:

| Identity | What it covers |
|---|---|
| study | SHA-256 of the spec JSON and of every mesh body file |
| grid | dimensions, spacing, origin and SHA-256 of the cell classes |
| backend | Resolved CPU solver (`jacobi` or `gmg`), or CUDA protocol/precision, CPU fallback policy, worker SHA-256 and device UUID, compute capability, driver/runtime/cuBLAS versions. CUDA resumes refuse changed or unavailable identities. Thread count is not included. |
| algorithm | crate version, `GDTOCKP2`, `run::ALGORITHM_REVISION` and `src=` the first 16 hex digits of a SHA-256 over the optimizer sources (`run::OPTIMIZER_SOURCES`: filters, OC, SIMP, solvers, problem setup, spec, run loop). Any edit to those files, even a comment, refuses older checkpoints, so nobody has to remember to bump the revision. |

A resume restores x, β, iterations at β, the OC multiplier, case normalizers, per-cell move
limits and previous steps, and the history rows before the checkpoint (the stagnation test
looks back over them). The solves restart cold and the GMG bounds are re-estimated, so a
resumed part is close to, not bitwise equal to, an uninterrupted one; `report.json` then
carries a `GENERATION_RESUMED` warning, and `strength.attempts` lists only the attempts
from the resumed one on. If the worker's parent (the service) goes away, the worker stops
the same way.

**Limits** (`GenerationLimits`, default 8 threads, 2 h wall, 16 GiB address space, 1 GiB
per file): the worker gets RLIMIT_CPU = threads x wall budget (57,600 CPU-s by default, not
the Stage 2 analysis default of 120), RLIMIT_AS and RLIMIT_FSIZE, set by the service with
`prlimit` right after spawn (the worker runs unlimited for that instant). If any limit
cannot be set, the service kills the worker and the job fails with
`GENERATION_LIMITS_NOT_APPLIED`. Over the wall budget the service asks the worker to stop (a
resumable checkpoint) and kills it after 120 s more. The wall budget is per worker run: a
resume starts a new run with the full budget, so it does not bound a whole job's time.

**Publish.** A finished run with `part.3mf` becomes a candidate. `part.3mf` and `part.stl`
are in the printer frame (oriented and placed on the bed). The worker therefore also writes
`WORK_DIR/part-design.3mf`: the same mesh and face tags mapped back to the part (design)
frame with the inverse of `spec.resolved.json`'s `transform`. That file is the candidate
`geometry` (model/3mf, what `study.import_candidate` imports), so an imported outcome sits
where it was designed, around its Keep and Keep out bodies; a work dir without it falls back
to `part.3mf`. `generation` records `part.stl` (the print file), `report.json`, the strength
verdict, SF achieved and target, the governing case, support variant, mode and location,
the strength message, the report warnings, the case names, mass, maximum displacement per
case, print time, volume fraction, iterations and `qualification: "F0/F1-nominal"`. A run
with no part (a failed check or strength) fails the job with the report's message.
`generation_progress` also returns `objective_history`: up to 200 evenly spaced
`[attempt, iteration, objective]` points from `history.jsonl`, for the panel's graph.

**Host setup and panel.** A study keeps its generation setup in `Study.generation`
(`GenerationSetup`): body roles (host bodies, or boxes in mm), picked faces with their
selectors, shared supports, grouped load cases, interfaces, orientation, material, SF,
auto-strengthen, voxel, volume fraction, the capture chord and pass-through settings.
The host commands `study.generation_body_role`, `generation_face`, `generation_case`,
`generation_remove`, `generation_options`, `generation_from_spec` and `generation_request`
edit it and turn it into a `GenerationRequest`. A picked face becomes a plane or cylinder
selector with a `within` box: exact on B-rep faces, fitted on mesh bodies (flat facets
grouped by plane, smooth facets fitted to a cylinder; other shapes are refused with
`FACE_SHAPE_UNSUPPORTED`). `study.generate` builds the request from the setup when none is
given. The host's "Make a part" panel (`crates/ui-egui/src/generative_study/make_part.rs`)
drives all of it.

## Example

See `outputs/stage3-m1-20261029/camera-bracket/spec.json` and
`outputs/stage3-m1-20261029/cantilever3d-48x16x8/spec.json`.

## Limits (M2)

- Boundary conditions are modelling choices. A support bonds its face in tension too: on
  the reference part, bolt-clamp squares alone instead of the foot underside give
  1.46-2.02x the compliance. M3 adds support variants for the strength check and forces
  at a stated point (see above).
- Frozen void cells keep Emin next to pinned inactive nodes, so reactions read at support
  nodes alone do not close: on the reference part 0.3% of the belt_x load goes to those
  nodes, and 1-2% on `part.stl` at h = 0.5. The stiffness effect is small. M3 reports
  reactions including those nodes ([Reactions](#reactions-m3)).
- Decimated parts can self-intersect slightly, and no check looks for it. Found on two
  reference-part variants: 2 hits at `max_triangles` 60000, up to about 0.26 mm deep, and 16
  at h = 0.5, none on interfaces. Not on the kept part, which is not decimated. Whether
  decimation alone causes them was not isolated.
- `crates/topopt/examples/make_nema17_mount.rs` writes the reference bodies and spec.
  The kept run is in `outputs/stage3-m2-20261101/nema17-mount/`.
- boolmesh leaves a run-dependent redundant vertex on straight creases. The meshops adapter
  removes these (`drop_crease_vertices`) so that output is repeatable across processes. This
  relies on observed behaviour: 8 repeats and 2 full runs matched, which is not a proof.
  *M5 review:* it was not enough. Whether a crease vertex can be collapsed depends on the
  triangulation around it, which is boolmesh's random one at that point, so on the NEMA 17
  parts one bed-plane vertex survived in some runs (design intersect 94212 or 94214
  triangles; M3 spec 98494 or 98496). The written parts happened to be identical. The
  adapter now repeats crease collapse and canonical flat triangulation until nothing
  changes (`canonicalize`): 10 repeats on the supportless part and 8 on the M3 part each
  gave one result, and `tests/exact_output.rs` `exact_stage_is_identical_across_runs`
  guards the exact stage across fresh threads (it did not reproduce the old variation on
  its small part, so it is a guard, not a reproduction). Still measured, not proven.
- Thin unloaded fins: with `filter_radius_mm` at the default 1.5 mm (h = 1) or 2.0 mm
  (h = 0.8), the NEMA 17 part kept one-voxel fins or tendrils of density near 1 at the
  plate's top edge, where they carry no load. 500 iterations did not remove them at
  1.5 mm. 2.5 mm at h = 1 gave none. No check catches them. The cause is not known.

## Limits (M3 strength check)

- It is a rough "won't break" screen on nominal allowables: linear elastic, small strain,
  no contact, no lift-off, no buckling, creep, fatigue or temperature. Sphere averaging
  lowers real peaks at sharp re-entrant corners as well as stair-step ones, and the
  contact zone hides what happens right at loaded and supported faces except through the
  bearing check. A stress concentration finer than about r_e is not resolved. On walls
  of few analysis cells the centroid stress reads bending low by about h/T (12% at 8
  cells); with the voxel stair-steps not averaged there, corners read high instead.
- The compliance flag compares against the optimizer's SIMP field, which is softer than
  the thresholded part wherever it is gray; a 30% difference on a converged design means
  something to look at, on an early gray design it is expected.
- Auto-strengthen raises the volume fraction everywhere; it does not move material to the
  weak spot. A weak spot that more material elsewhere does not help (a load path forced
  through interlayer tension, a thin preserve body) fails after the reruns, with the
  location.
- Reanalysis memory: about 2 GB at 1.4M cells (GMG). The h/2 cap of 1.5M cells keeps it
  near that.

## Limits (M1)

- Box specs with the default output: holes are square and voxel-accurate.
- Compliance and displacement in `cases` come from the SIMP field before thresholding, and
  they are ballpark; the strength analysis reports the part's own (box output: report
  only).
- Solver: with GMG (M1b), 300 iterations take about 20 s for the 96k-cell
  cantilever, 50 s for the 117k-cell, 3-case camera bracket and 40 s for a 256k-cell
  cantilever on 8 threads (see the M1b README). Jacobi-PCG takes 4-9x longer at those
  sizes. GMG iterations rise at β steps on designs with large frozen voids (up
  to about 120 per solve on the camera bracket, Jacobi about 700). The hard cap is 4M
  cells.
- On mirror-symmetric problems the topology can come out slightly asymmetric. The
  inexact early solves (`rtol_early` 1e-2) seed an asymmetry of about 1e-6 that the
  OC dynamics amplify, so the result depends on solver round-off (still bit-identical
  for any thread count). Compliance is unaffected to within about 0.1%. Set
  `rtol_early` to 1e-3 if symmetry matters.
