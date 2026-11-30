# Source-aligned native sweep: one refinement case passes

The [swept mesh study](../../outputs/stage2-native-swept-20261029/receipt.json)
completes 21 source-bound service/sealed-worker/export/offline lifecycles under
the original transverse loads, whole-face clamps and synthetic material. The
triangle now passes the required final **two** compliance and selected-displacement
changes below 2%. The pentagon, octagon and skewed pentagon still fail that
criterion, and their next levels are refused at the declared resource cap.
This advances native refinement evidence; it does not close a full Stage 2 gate
or enable engineering-prediction admission.

The new explicit `swept_triangle_median_v1` request method uses native polygon
fan triangles, three median quads per triangle and a Cartesian Z sweep. Its
base cell counts are 3/9/18/9, compared with 32/64/112/64 for the preceding
cone/median construction. Uniform refinement halves spacing in all three
parameter directions. Levels 0 through 5 are structurally supported, with
120000-cell and 135000-node caps; excess is refused, never silently coarsened.
These limits do not guarantee converged resolution for every source in the
geometric domain. The old method keeps its own level range and encoding.

[The separate proof](../research/swept-triangle-median-proof.md) establishes the
exact convex triangle-median prism partition, the canonical inverse bound 6,
matching face grids and an exact global rounding-displacement bound. This does
not pretend swept cells have tetrahedral cone ancestry. Sparse original native
vertex weights, denominator `6*divisions^3`, identify shared nodes. The checker
recomputes native Cartesian/convex geometry, every expected cell and exterior
lineage, requires global q<=1/2 and separately bounds source distance by
1/4000000 m. Version 3 geometry evidence retains the original source-bound base,
sweep lineage, report and native faces/regions. Registration, worker and import
freshly recompute the selected method; a supplied proof flag grants nothing.

[The independent polynomial checker](../../outputs/stage2-native-swept-20261029/geometry-verification.json)
uses expanded barycentric polynomials instead of the Rust eight-control weight
sum. It checks every grid cell, all node use, exterior quad incidence, native
face footprints, exact source coordinates, rational nodal load weights, force/
moment and full native-plane support sets. All 21 meshes pass. Its independent
conservative global q is at most 1.583e-12; maximum matching-parameter geometric
error is 1.641e-17 m. Maximum nodal force component disagreement is 9.403e-16 N.
All physical cell edges halve within the declared numerical comparison floor.

The [policy](../../outputs/stage2-native-swept-20261029/policy.json) retains the
existing 2% threshold and predeclares levels 0 through 4 plus an optional level 5
when needed and within resource limits. Each geometry uses one immutable service
revision. The selected point is the same first loaded native fan-triangle
centroid as in the preceding cone study, with identical retained coordinates.
Its identity is its exact original source weights; its array index can change
between swept meshes. No weighted-work displacement substitutes for this point.

| Native case | Completed cell counts | Final two compliance changes | Final two selected Uy changes | Convergence |
|---|---|---|---|---|
| Triangle | 3, 24, 192, 1536, 12288, 98304 | 1.902%, 0.569% | 1.668%, 0.486% | Pass |
| Pentagon | 9, 72, 576, 4608, 36864 | 2.684%, 0.871% | 2.594%, 0.771% | Fail |
| Octagon | 18, 144, 1152, 9216, 73728 | 2.011%, 0.673% | 2.822%, 0.974% | Fail |
| Skewed pentagon | 9, 72, 576, 4608, 36864 | 2.162%, 0.723% | 1.923%, 0.564% | Fail |

The triangle's final changes are levels 3→4 and 4→5; the other cases' are 2→3
and 3→4. Each of the three rejected level 5 preparations records
`SWEPT_HEX_CELL_LIMIT`, with no prepared input or bundle. Requiring two small
changes is preserved even where the latest change alone passes.

All 280863 evaluated cell solves have complete displacement, reaction, strain
and stress fields. Field chunks and identities, applied work against twice strain
energy, reaction force/moment and worker-reported residual checks pass. Maximum
reported residual is 1.022e-10; independent force imbalance is 2.031e-10 N and
moment imbalance 4.501e-12 Nm. The balance checker does not independently assemble
the residual. Explicit worker limits remain 12 GiB virtual memory, 300 CPU seconds
and 600 seconds wall time.

[Four MFEM comparisons](../../outputs/stage2-native-swept-20261029/mfem-reference/receipt.json)
at level 2 pass independent assembly and physical-gradient displacement/strain/
stress/work comparisons. Maximum field relative L2 disagreement is 3.300e-11
against 1e-6; both solvers' residuals pass 1e-8. This uses the same supplied mesh,
material and nodal loads. It establishes discrete agreement for the evaluated
synthetic isotropic cases, not continuum accuracy, orthotropic physical response
or an independently rebuilt MFEM environment.

The triangle's level 5 worker completed, then export failed because the system
`/tmp` tmpfs was nearly full. The completed run and its single analysis attempt
were retained. A local service socket reopened the same durable service, exported
that same run with `TMPDIR` on the workspace filesystem, and passed offline
inspection. No analysis was re-solved. The [recovery receipt](../../outputs/stage2-native-swept-20261029/triangle-level-5/receipt.json)
and original failure logs are retained. The temporary service is stopped. This
is actual completed-run/export recovery and socket evidence, not native desktop
interaction or a comprehensive restart/cancellation qualification.

[Validation](../../outputs/stage2-native-swept-20261029/validation.json) passes
209 default/243 exact-feature workspace tests, warnings-denied all-target Clippy,
formatting, release build and exact-feature three-library wasm checks. New tests
cover complete swept construction, altered lineage/boundary/rounding and resource
refusal; request/schema checks distinguish method-specific levels. All 193 root
source files match retained before/after snapshots, with no dependency/lockfile
change. [Five actual worker refusal controls](../../outputs/stage2-native-swept-20261029/controls.json)
reject source alteration, rebound geometry forgery, a different valid mesh method,
unsupported level and engineering-purpose bypass before creating output.
[Prior geometry versions 1 and 2 remain readable](../../outputs/stage2-native-swept-20261029/compatibility.json).
[Retained replay](../../outputs/stage2-native-swept-20261029/replay.json) rechecks
all 21 bundles, fields, independent geometry/transfer and exact convergence
outcomes. It hash-verifies MFEM reference files without rerunning that solver.

The first harness incorrectly required a fixed node array index across levels.
It stopped after the first five completed triangle runs; those terminal runs
were verified and reused with exact source-weight identity. The original harness
and interrupted receipt are retained. The initial compile/Clippy issues were
corrected without disabling warnings or changing numerical criteria.

Next work must qualify higher-resolution resources or improve meshing for the
three remaining native convergence cases under the same thresholds and physical
inputs. Raising the cap alone is insufficient: solver/input/geometry artifact
limits, memory, execution, export and replay must be assessed together. Native
desktop/package integration, current-source fresh builds, material/raw-data/
applicability, backend/component/dependency/distribution requirements and all
other original Stage 2 requirements remain open. The successful daily upstream
receipt reports 216 outstanding commits; no host update, remote write or
publication occurred in this increment.
