# Source-bound native numerical worker path

The [native preparation component](../../crates/analysis/src/native_preparation.rs)
now derives physical patch forces and support DOFs from immutable captured case
pairings. Service registration, the separate worker and result import recompute
the native source/geometry/transfer evidence. Four actual supervised lifecycles
pass capture, preparation, registration, sealed child execution, all four fields,
export and offline inspection. The [retained receipt](../../outputs/stage2-native-versioned-worker-20261029/receipt.json)
records272 cells across four native geometries. Stage2 remains incomplete.

## Explicit source and case binding

Each `AnalysisCaseBinding` selects one captured load case and one captured
support case. The load region must have role `load`, with no fixed DOFs; the
support region must have role `support`, zero applied force and at least one
fixed axis. Unknown/duplicate/mixed definitions and overlapping face interiors
are refused. Cases are solved independently; other captured loads are not
silently combined.

The source adapter derives exact native face centroids as rational first
moments. Constant traction over the actual exterior quads supplies nodal forces;
the expected moment about the declared part-frame origin is centroid cross
force. Support DOFs cover every selected native support-face node on the
explicit fixed axes, with zero displacement. Forces remain in the part frame;
material rotation does not rotate applied loads.

The compiled transfer policy requires component force/moment errors below
`1e-10 N`/`1e-11 Nm`, plus `1e-10` relative error for nonzero reference components.
Known-zero references use the absolute tolerance alone. Geometry and boundary
reports retain source/revision/mesh/case identities and the measured transfers.
The complete numerical mesh, forces and constraints must equal independently
recomputed preparation; even a caller who rebinds artifact hashes cannot add
point forces or alter supports. Profile, material/frame and operating-condition
checks remain in the existing request binder.

The [preparation example](../../crates/analysis/examples/prepare_native_analysis.rs)
requires an explicit material profile and selected load/support names. It writes
the immutable input, request, source/face map and paired geometry/boundary
evidence. It prepares numerical verification only. Engineering prediction is
still refused by both registration and the worker.

## Registration, execution and portable evidence

When paired geometry/boundary evidence is present, registration reads the bound
source and face map, recomputes their evidence and checks both descriptors before
queue publication. It stores the recomputed bytes under project-owned references.
The supervisor stages those originals and evidence with the request/input/profile.
The exact-feature worker recomputes the same conditions before creating output.
Output verification repeats input checks, and export includes the complete native
source/evidence closure for offline reconstruction. With the exact feature
disabled, native-bound execution is explicitly unavailable.

The worker output additionally carries a `NativeInputBinding` receipt tying its
checker protocol to source, face-map and evidence hashes. Native-bound imports
require it; ordinary legacy numerical outputs retain their absent-field encoding
and remain compatible. A hash receipt is correlation, not proof by itself:
source/transfer recomputation and worker-image verification are still required.
This prevents a sealed older worker from silently completing a native request
without supporting the new protocol.

The [actual lifecycle example](../../crates/service/examples/native_analysis_lifecycle.rs)
uses the service API and real sealed worker/launcher child processes. It rejects
a deliberately altered force with validly rebound input metadata, then executes
the valid request and exports/reopens its bundle. This is service/worker evidence;
it is not a new desktop-window or socket integration run.

## Independent numerical evidence

[The driver](../../outputs/stage2-native-versioned-worker-20261029/run.py)
independently computes exact rational planar shape-function force weights from
native source faces and compares every applied nodal force. It derives support
node sets from exact native planes, checks all four field/chunk coverages and
hashes, and recomputes constraint-reaction force/moment and applied work from the
retained binary64 fields.

| Native geometry | Cells | Maximum nodal force error | Reaction force imbalance | Reaction moment imbalance |
|---|---:|---:|---:|---:|
| Triangle prism | 32 | 4.441e-16 N | 7.578e-11 N | 1.058e-12 Nm |
| Pentagon prism | 64 | 6.662e-16 N | 1.278e-10 N | 4.928e-12 Nm |
| Octagon prism | 112 | 2.221e-16 N | 1.044e-10 N | 1.306e-12 Nm |
| Skewed pentagon prism | 64 | 6.662e-16 N | 1.372e-10 N | 2.749e-12 Nm |

All cases meet the [declared policy](../../outputs/stage2-native-versioned-worker-20261029/policy.json):
nodal reference error `1e-11 N`, force/moment imbalance `1e-6 N`/`1e-8 Nm`,
relative energy imbalance `1e-7` with `1e-12 J` absolute floor, and reported free
relative residual `1e-8`. Displacement, reaction, strain and stress fields are
complete. The free residual is reported, not independently reassembled here.
Equilibrium and energy balance do not establish mounted-part displacement/stress
accuracy; no exact mounted-field reference or refinement result is claimed.
The material profiles remain the captured synthetic numerical fixtures.

[Eight actual refusal controls](../../outputs/stage2-native-versioned-worker-20261029/controls.json)
pass: altered source bytes, forged boundary evidence, rebound point force,
engineering-purpose bypass, worker without exact features, actual legacy worker
output, changed worker source binding, and a supervised legacy worker whose run
is failed before publication. No bundle is created for that failed run. The
pre-receipt native experiments are retained separately as intermediate protocol
artifacts; their missing-binding outputs do not satisfy the final native path.

All208 default and236 exact-feature workspace tests pass, including new native
preparation and worker-binding compatibility tests. Warnings-denied all-target
Clippy, formatting, release binaries and three-library exact-feature wasm checks
pass. The191-file source snapshot is stable across final checks. No dependency
or lockfile changed. Earlier clean builds/installed native host apply to their
older frozen source; this is not a fresh hermetic/distribution qualification.

Next are fixed-geometry refinement and stronger mounted-field references, then
current native UI/package integration and the remaining material/raw-data,
applicability, dependency/distribution and final gate audit. The original
universal input/adapter scope is retained. No complete Stage2 gate is newly
closed, and all analysis-admission flags remain false.
