# Stage 2: verified baseline analysis

Status: In progress  
Started: 2026-10-26  
Scope: the complete Stage 2 outcome in the [architecture](architecture.md), including the previously unresolved backend, geometry and reference prerequisites. Stage 1 remains the durable integration baseline. This stage analyzes fixed captured geometry; candidate generation remains Stage 3.

## Required outcome

A user can supply an immutable SolidCraft revision, explicitly defined material/process data, loads and supports, and obtain a reproducible, independently inspectable 3D linear-orthotropic elastic analysis with displacement and stress/strain fields, per-case response, residual and equilibrium checks, mesh provenance, and explicit applicability. Invalid/ambiguous geometry, unsupported settings, deficient constraints, invalid tensors, nonconverged solves and out-of-envelope profiles are refused rather than silently approximated or marked passed.

The platform remains universal in its inputs and adapters. A reference geometry and recipe are qualification cases, not product-wide restrictions. The supported domain and its geometric error and refinement limits must be explicit; a reference fixture alone cannot prove arbitrary geometry support.

## Sequence and prerequisites

1. Investigate and record the [component/license/language decision](decisions/stage-2-components.md) and compare feasible backend routes on reproducible analytic bar and bending fixtures, including elapsed time, memory, packaging, cancellation and field output. Select a backend only on evidence. Audit enabled dependencies.
2. Specify units, tensor/engineering-shear convention, material-axis transformations, fixture equations, norms, nonzero reference scales, thresholds and mesh refinements before evaluating results. Include known-zero absolute tolerances and refusal tests.
3. Implement strict versioned material/process, analysis request, mesh, field, run and evidence contracts. Validate reciprocity, positive definiteness, frame handedness and explicit calibration applicability. Preserve raw source and measurement identities.
4. Qualify immutable native/3MF geometry and face-to-boundary transfer. Reject ambiguous/nonexact names, disconnected or invalid volumes, unresolved/overlapping regions, unsuitable mesh elements and excess geometry deviation. Integrate distributed loads and verify force and moment.
5. Run small-strain 3D orthotropic analysis in an isolated worker with durable jobs, cancellation/fencing, multiple load cases and immutable results. Surface limitations and evidence in the host, and export exact original inputs, mesh and fields.
6. Run the complete benchmark program independently: rigid modes, patch, uniaxial extension, shear, bending, rotated orthotropy, multiple cases, mounting-interface transfer, residuals, energy/equilibrium, units and refinement, with an independent analytic or alternate numerical reference where applicable.
7. Prepare a calibration specimen and traceability plan, ingest and preserve actual recorded raw measurements with immutable hashes and metadata, and distinguish measured and inferred constants. A public, attributable dataset may serve as a reference fixture only within its documented printer/recipe/test envelope; synthetic data cannot satisfy the recorded physical-data gate.
8. Exercise the native integration and lifecycle end-to-end, update usage/architecture, and audit every gate below against results and source identities.

## Acceptance gates

| ID | Required evidence |
|---|---|
| S2-01 | Versioned benchmark and component-policy/selected-backend record, with viable-backend comparison and dependency audit |
| S2-02 | Strict, versioned contracts; physical SI units and right-handed frame conventions; profile/calibration applicability and safe rejection |
| S2-03 | Full positive-definite orthotropic constitutive operator, reciprocity, engineering shear and rotation verified against isotropic limit and independent cases |
| S2-04 | Captured fixed geometry qualified and meshed with source/boundary identity, geometric error measures and ambiguity refusal |
| S2-05 | Physical patch force and moment transferred within predeclared tolerance, and support DOFs resolved without hidden point loads |
| S2-06 | Separate durable analysis worker, cancellation, recovery and stale-publication fencing; trustworthy per-case mesh and fields retained by digest |
| S2-07 | Independent rigid-body, patch, extension, shear, rotation and multiple-load-case benchmarks pass declared norms |
| S2-08 | Bending and fixed-geometry mesh-refinement results meet declared displacement/compliance convergence and equilibrium/residual gates |
| S2-09 | Stage 1 to native host end-to-end capture, analysis, field interpretation and exact historical evidence/export exercised; UI remains responsive |
| S2-10 | Written calibration specimen/measurement plan and provenance-preserved actual raw measurement data for a named recipe; inferred constants and untested envelopes remain explicit |
| S2-11 | Dependency/build audit, tests, restart/cancel/corruption checks and reproducible fresh build pass on the declared reference platform |

## Boundaries

No topology generation, slicing, physical strength, fatigue, creep, safety factor or universal real-printer calibration is implied by this stage. Verification demonstrates the numerical method on its qualified domain; it does not replace experimental validation. The physical raw-data gate requires actual measurements, not a fabricated dataset. Synthetic numerical fixtures are labeled and used only for code verification.

## Scope decisions

The 2026-10-29 [owner scope decisions](decisions/stage-2-scope-20261029.md) set four choices:

- S2-10 uses the owner's own coupon tests.
- The S2-04/S2-05 domain includes holes, concave shapes and mounting faces.
- Linux is the S2-11 reference platform.
- Sign-off happens on the reconciled upstream host, after level-5 refinement completes on the current pin.

The 2026-10-29 [design-first pivot](decisions/design-first-pivot-20261029.md) parks the remaining Stage 2 verification. That includes S2-10 physical calibration, the level-5 convergence runs, and geometry/distribution admission, all of which move to deferred. Only the solver-limit and performance work continues. Stage 3 3D generation proceeds on the verified numerical foundation, using nominal material data.

## Completion record

In progress. The [working gate audit](evidence/stage-2-gate-audit.md) maps each requirement to its verification status, retained evidence and remaining work. The [current evidence](evidence/stage-2-progress.md) records a numerical prototype, partial surface inspection, public reference measurements, independent isotropic bending comparison and outstanding requirements. Final evidence belongs in `docs/evidence/stage-2.md`; retain failures and unverified items as such.

### 2026-10-28 numerical checkpoint

The [S2-03 audit](evidence/stage-2-constitutive-audit.md) verifies the original
constitutive numerical criterion for the current Rust Hex8 qualification target,
with 1,734 packaged-worker basis cases, independent references and current refusal
checks. This closes that component criterion on the recorded identities. At this
checkpoint, all other gates remained open and the Stage 2 outcome was incomplete. Backend or
constitutive/field changes require corresponding reverification.

### 2026-10-28 solve-benchmark checkpoint

The [S2-07 requirement audit](evidence/stage-2-solve-audit.md) verifies the numerical
solve-benchmark criterion for the current Rust Hex8 target, including native
unit conversion and patch transfer at three meshes, independent non-affine energy
and field references, and the current importer. S2-03 and S2-07 are now verified
component criteria on the recorded identities. Every other gate remains open.
The new unit fixture exceeds the 2% work-refinement criterion at 4-to-8 divisions;
its unit-equivalence result does not close S2-08 or qualify geometry/material.

### 2026-10-28 fine-refinement checkpoint

The [fixed-prism continuation](evidence/prism-fine-refinement-20261028.md) passes
the predeclared final two displacement/work transitions below 2% on one replayed
native capture, with independent MFEM fields/work and residual/equilibrium checks.
A strict parsed-cuboid proof gives zero bidirectional source-surface/mesh deviation.
Coarse failures remain retained. Native CAD/source and face-transfer qualification
are still outstanding, so S2-08 and the full Stage 2 outcome remain open. A bounded
client timeout correction leaves numerical sources, binaries and limits unchanged;
its exact source delta and build/test evidence are retained with that audit.

### 2026-10-28 runtime clean-build checkpoint

The [clean runtime audit](evidence/clean-runtime-build-20261028.md) verifies two
byte-identical CLI/worker/launcher builds in an offline Ubuntu 24.04 userland,
166 passing runtime library tests, package controls, runtime/restart/export and
scientific continuity. The Rust toolchain and host kernel are shared and explicitly
recorded. This fulfils the runtime portion of the fresh-build/test work; the
integrated SolidCraft clean build, full host CI, security/distribution review,
geometry/boundary and physical applicability requirements remain open. S2-11 and
Stage 2 are incomplete.

### 2026-10-28 bending/refinement requirement checkpoint

The [S2-08 audit](evidence/stage-2-refinement-audit.md) verifies the original numerical
bending/refinement criterion on the current packaged Rust Hex8 worker and frozen
importer. Both final cantilever and rotated-orthotropic prism work/displacement
changes are below 2%, with independent full-field/scalar, residual and equilibrium
checks. Failed coarse results remain retained. S2-03/S2-07/S2-08 numerical component
criteria now pass. The other eight gates, production admission and the complete
Stage 2 outcome remain open; original geometry, physical-data and backend scope
is unchanged.


### 2026-10-29 implementation-selection checkpoint

The [decision record](decisions/stage-2-solver-selection.md) selects the in-tree Rust
Hex8 solver and separate worker as the Stage 2 numerical implementation using the
completed comparative/numerical, packaging, clean-build, native-lifecycle and full
host-CI evidence. S2-01 remains open for its remaining dependency/policy/distribution
assessment. No mesher, geometry, material/process or production admission is implied;
all original acceptance requirements remain in force.
