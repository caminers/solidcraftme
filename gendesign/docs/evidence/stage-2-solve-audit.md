# Stage 2 solve benchmark audit

Recorded 2026-10-28. **S2-07's numerical benchmark criterion passes for the current
Rust Hex8 qualification target**, on the worker/importer identities in the
[machine audit](../../outputs/stage2-benchmarks/solve-gate-audit-20261028/summary.json).
The original criterion requires independent rigid-body, patch, extension, shear,
rotation and multiple-load-case benchmarks to pass their declared norms. The
numerical program additionally requires unit conversion, finite mounting-patch
resultants/moments, residuals, equilibrium and energy evidence.

The [audit program](../benchmarks/solve-gate-audit.md) retains the original fixture
and tolerance definitions in the [numerical specification](../benchmarks/stage-2-numerics.md).
The S2-03 source inventory identifies the original numerical execution-time snapshot.
Later [transport](prism-fine-refinement-20261028.md) and
[sealed-launch](sealed-worker-launch-20261028.md) audits retain subsequent source
deltas. Constitutive, assembly, solver and numerical field-import sources and Cargo
files remain unchanged. The sealed-package worker has a new executable identity;
it repeats the analytic/rank/refusal/non-affine checks and produces byte-identical
scientific outputs for the accepted MFEM/native-unit/fine-refinement studies.
The original checks below retain their frozen worker/verifier identities.
The same release worker and importer are used throughout the
numerical checks below. The native unit exercise additionally identifies the real
SolidCraft desktop and socket-service executables.

| Requirement | Authoritative current evidence | Result |
|---|---|---|
| Rigid-body constraints and zero controls | [Exact-rational rank sweep](../../outputs/stage2-benchmarks/solve-suite-20261028/rigid.json): 20 full-rank zero-load controls complete with exactly zero displacement; 20 deficient patterns are refused. A later deficient case leaves no complete study manifest. | Passed. |
| Principal-axis extension | [Three load-driven cases](../../outputs/stage2-benchmarks/solve-suite-20261028/extension.json): independent orthotropic compliance gives all nodal displacements and Gauss-point strain/stress; residual and force/moment gates pass through the worker and importer. | Passed. |
| Three shear planes | [Three load-driven shear cases](../../outputs/stage2-benchmarks/solve-suite-20261028/shear.json): independent analytic displacement, engineering shear and stress for G12/G23/G31, with distributed tractions and declared equilibrium scales. | Passed. |
| Rotated free-interior patch | [Two mixed-strain cases](../../outputs/stage2-benchmarks/solve-suite-20261028/rotated_patch.json): the composed 3D rotation uses independent tensor expectations, constrains exterior nodes and leaves all three interior DOFs free. All displacement/strain/stress records and residual/equilibrium checks pass. | Passed. |
| Non-affine load-driven fields and energy | [Distorted-mesh reference](../../outputs/stage2-benchmarks/solve-nonaffine-energy-20261028.json): independent NumPy tensor-energy assembly and free-DOF solution for two distinct loads; all displacement, reaction, strain and stress records pass. Strain variation is about 0.59 and 0.50, above the declared 0.01 floor. Energy and work match independent `0.5 u^T K u` and `f^T u` at relative errors below 2.3e-13. | Passed. |
| Independent 3D rotations and multiple cases | [Pinned MFEM frame suite](../../outputs/stage2-benchmarks/solve-mfem-pinned-20261028/suite.json): three frames, two resolutions and axial/transverse loads give 12 independent field comparisons. The [current importer](../../outputs/stage2-benchmarks/solve-mfem-imported-20261028/receipt.json) separately verifies all six retained studies and their force/moment gates. | Passed. |
| Native millimetre/metre conversion | [Native-unit refinements](../../outputs/stage2-benchmarks/native-unit-refinements-20261028/receipt.json): actual native documents express all point coordinates and extrusion lengths in explicit mm or m strings. Measured dimensions/volume, SI mesh bounds and identical converted physical study arrays pass. Every displacement/strain/stress record and work value agrees exactly between unit spellings at each mesh. | Passed on the declared native expression path. Both native captures truthfully retain millimetre provenance. |
| Finite mounting-patch transfer across refinements | The same two captures produce six jobs at 2, 4 and 8 divisions. Independently summed nodal loads equal `[0,-10,0] N` and moment `[1.875,0,-1.25] Nm` about the origin at every mesh, within 1e-10 N and 1e-12 Nm. Exactly 27, 75 and 243 fixed DOFs match the z=0 support nodes. The [current importer](../../outputs/stage2-benchmarks/native-unit-refinements-20261028/current-importer-receipt.json) verifies all six frozen attempts and fields. | Passed as numerical fixture verification. Qualified CAD-face correspondence remains S2-04/05 work. |
| Refusal controls and failure before completion | [Material/frame controls](../../outputs/stage2-benchmarks/solve-suite-20261028/material_refusals.json) pass two valid and seven invalid cases. [Tiny-load breakdown trials](../../outputs/stage2-benchmarks/solve-tiny-refusal-20261028.json) refuse both an isolated tiny case and a tiny case after a normal case without a complete manifest. Current non-finite/schema controls are retained in the [S2-03 audit](stage-2-constitutive-audit.md). | Passed for declared controls. |
| Load accumulation and constrained-load accounting | [Four-case cancellation check](../../outputs/stage2-benchmarks/solve-load-cancellation-20261028.json): equivalent ordinary and extreme-cancellation loads give identical displacement/reaction/strain/stress fields, with fixed-node reaction `-1e-5 N`. | Passed. |

Every successful study is bound to the current worker and importer; refusal trials identify the current worker and retain their failure outcomes. The largest
field L2 discrepancy in the MFEM comparisons was `1.14e-10`, below the declared
`1e-6`; both implementations meet the `1e-8` residual limit. The importer checks
global force/moment at `1e-6`. Fixture-specific absolute force/moment and
zero-reference rules remain unchanged. Numerical constitutive verification and
absolute known-zero checks are retained under [S2-03](stage-2-constitutive-audit.md).

The initial native-unit harness used the unknown command `inspect.design`; its
[failed receipt](../../outputs/stage2-benchmarks/native-units-20261028/receipt.json)
is retained, and the command was corrected to `document.inspect`. The first MFEM
comparison ran after an identity check failed for a temporary executable. Its
[exclusion record](../../outputs/stage2-benchmarks/solve-mfem-frames-20261028/exclusion.json)
removes it from this gate's evidence. The accepted rerun uses the preserved binary,
reference source and archive identities from the retained local build receipt.
Those local identities provide traceability without independent source authentication.

Stage 2 remains incomplete. These are finite synthetic numerical cases; alternate
solvers share mesh/boundary inputs, and the importer shares project libraries with
the worker. CAD/mesher and face-transfer qualification, profile applicability,
physical calibration, distribution and complete production acceptance remain open.
The original unit fixture's 4→8 work change of approximately 13.45% remains a
failed coarse refinement. Its [8/16/32/48 continuation](prism-fine-refinement-20261028.md)
now passes the final two displacement/work transitions below 2%, with independent
fields and parsed-surface geometry checks. The subsequent [S2-08 requirement audit](stage-2-refinement-audit.md) verifies its
numerical bending/refinement criterion. General native geometry and boundary
admission remain open separately; neither comparison establishes a general continuum
error bound. A changed backend or numerical/field implementation requires the
corresponding benchmark program to be repeated.

The [sealed-worker continuity audit](sealed-worker-launch-20261028.md) records the
latest worker `14f5901d…`, the unchanged frozen verifier `c1079876…`, repeated
numerical checks and the exact-output bridge to the independently checked retained
reference results. The original MFEM calculations and native unit captures were
not replaced or relabeled as new calculations/captures.
