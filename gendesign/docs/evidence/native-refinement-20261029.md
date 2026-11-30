# Native uniform 3D refinement: execution passes, convergence fails

The [retained run](../../outputs/stage2-native-refinement-20261029/receipt.json)
completes 16 actual service capture/preparation/registration, sealed-worker,
four-field export and offline-inspection lifecycles. Each geometry uses **one
immutable revision** across levels 0 through 3, with unchanged material, transverse
force and whole-face clamp. All four cases fail the required final-two-change
convergence criterion. No full Stage 2 gate is newly closed and analysis remains
numerical verification only.

The new explicit request option has schema 1, method `uniform_hex_dyadic_v1` and
level 1 through 3. Each level halves the grid spacing in all three original Hex
parameter directions; all physical cell edges are checked to shrink accordingly.
Shared nodes use sparse base-node interpolation weights, never coordinate welding.
Complete grid, boundary and source lineage is retained. Geometry evidence uses
version 2; level 0 preserves the original version 1 canonical encoding. Omitted
refinement options preserve old request encoding. The qualified source codec is
now pinned independently of the mutable installed-host pin, so a future host
update cannot silently qualify new source semantics or invalidate old inputs.

The [proof extension](../research/dyadic-median-map-proof.md) bounds displacement
on the original cube grid before composing with the original median inverse.
It does not assume refined physical leaves are convex. Exact arithmetic bounds
cover the full volume and require global rounding q <= 1/2 and source distance
<= 1/4000000 m. The [independent checker](../../outputs/stage2-native-refinement-20261029/geometry-verification.json)
compares every cell and node against a separate existing uniform subdivider and
computes a conservative rational global certificate. The largest independent
q bound is 2.623e-12 and maximum refined nodal error is 1.372e-17 m. These are
geometric conditions, not solution accuracy or engineering admission.

The [policy](../../outputs/stage2-native-refinement-20261029/policy.json) uses the
existing [numerical specification](../benchmarks/stage-2-numerics.md): compliance
and a selected nonsingular displacement must each change by less than 2% on the
final **two** adjacent refinements. The selected quantity is Y displacement at
the first loaded native fan triangle's centroid, whose original node and exact
position are retained. The force-weighted displacement mentioned separately in
the policy is not substituted for this independent selected displacement.

| Native case | Cell counts, levels 0 / 1 / 2 / 3 | Compliance changes, 1→2 / 2→3 | Selected displacement changes, 1→2 / 2→3 | Final-two gate |
|---|---|---|---|---|
| Triangle | 32 / 256 / 2048 / 16384 | 8.136% / 2.894% | 7.250% / 2.312% | Fail |
| Pentagon | 64 / 512 / 4096 / 32768 | 2.433% / 0.829% | 1.940% / 0.551% | Fail |
| Octagon | 112 / 896 / 7168 / 57344 | 2.095% / 0.735% | 2.897% / 1.007% | Fail |
| Skewed pentagon | 64 / 512 / 4096 / 32768 | 2.198% / 0.802% | 1.472% / 0.377% | Fail |

All 159120 evaluated cell solves pass field completeness and work/energy, force
and moment balance. Maximum reported free relative residual is 9.981e-11;
independent force imbalance is 1.950e-10 N and moment imbalance 6.311e-12 Nm.
The residual is reported by the worker, not independently reassembled by the
balance checker. Worker limits are explicitly 12 GiB virtual memory, 300 CPU
seconds and 600 seconds wall time. Preparation refuses unsupported levels and
more than 120000 cells or 135000 nodes; these limits do not imply converged
resolution for every supported source. Levels beyond 3 are not silently clamped.

An [independent MFEM comparison](../../outputs/stage2-native-refinement-20261029/mfem-reference/receipt.json)
passes all eight cases at levels 0 and 2. Maximum displacement, strain or stress
relative L2 difference is 6.000e-11 under the predeclared 1e-6 limit; residuals
pass 1e-8. MFEM independently assembles the same supplied Hex mesh and nodal
loads and evaluates physical gradients. This checks discrete algebra and fields,
not continuum convergence, native source accuracy or physical calibration. The
existing MFEM executable and source are retained, but its build provenance was
not independently reconstructed in this checkpoint.

[Validation](../../outputs/stage2-native-refinement-20261029/validation.json)
records 209 default and 240 exact-feature workspace tests, warnings-denied
all-target Clippy, formatting, release build and exact-feature three-library
wasm checks. New tests cover complete refinement/conformity, altered lineage and
excessive rounding, resource refusal, and explicit bounded request options.
All 192 root source files match their retained before/after copies; dependencies
and Cargo.lock are unchanged. The [current reader accepts all four earlier native
version 1 bundles](../../outputs/stage2-native-refinement-20261029/v1-compatibility.json).
[Retained-byte replay](../../outputs/stage2-native-refinement-20261029/replay.json)
checks current-reader offline inspection, all field/balance results and complete
independent geometry reconstruction for all 16 runs, and preserves failed
convergence. It verifies retained MFEM files without rerunning that solver.

The earlier exploratory run used identical source bytes but a different service
revision ID at each level. It is preserved under `separate-revision-trial/` and
superseded by the fixed-revision run above. An initial 5% policy draft was corrected
to the authoritative 2% before any refined solve; the draft is retained. The
initial Clippy failure was fixed without weakening warnings. These histories are
not passing qualification evidence.

The next meshing work must obtain the two required small changes under the same
loads, geometry and thresholds. Current median bases make further uniform levels
exceed the declared resource/domain limits. A source-aligned swept quad mesh is
one possible efficiency improvement, but requires its own exact geometry and
lineage proof, integration and measured convergence before acceptance. Raising
limits alone would also require resource and execution qualification. Native
desktop/package integration, material/raw-data/applicability, backend/dependency/
distribution decisions and every remaining original Stage 2 requirement stay open.
No host update or publication occurred. The successful daily upstream receipt
still reports 216 outstanding commits requiring isolated reconciliation.
