# Stage 2 constitutive verification audit

Recorded 2026-10-28. **S2-03's constitutive numerical criterion passes for the
current Rust Hex8 qualification target**, identified by the executable and source
hashes in the [summary](../../outputs/stage2-benchmarks/worker-constitutive-audit-20261028/summary.json).
Stage 2 remains in progress. Production backend selection, geometry/boundary
qualification, material applicability, the remaining solve/refinement benchmarks,
distribution and complete product acceptance remain open under their own gates.

The [original gate](../stage-2-plan.md) requires a full positive-definite
orthotropic operator with reciprocity, engineering shear and rotation verified
against the isotropic limit and independent cases. The
[predeclared worker program](../benchmarks/worker-constitutive-sweep.md) and
[execution-time specification](../../outputs/stage2-benchmarks/worker-constitutive-audit-20261028/spec-at-execution.md)
apply those numerical criteria to the packaged worker and its emitted fields.
The [complete receipt](../../outputs/stage2-benchmarks/worker-constitutive-audit-20261028/receipt.json)
retains all inputs, outputs, field checks and importer results.

| Requirement | Current evidence | Result |
|---|---|---|
| Complete orthotropic operator and reciprocity | The source constructs symmetric normal compliance from E1/E2/E3 and nu12/nu23/nu31, including reciprocal entries, plus three independent engineering shear compliances. An independent NumPy compliance rotation/inversion is compared with all 36 stiffness entries reconstructed from worker stress fields. | Passed for all 256 original orthotropic samples and the supplemental quarter turn. |
| Positive compliance and energy | Scaled Cholesky refuses deficient/ill-conditioned compliance. Every reconstructed test matrix has a positive minimum eigenvalue and its symmetric inverse passes independent Cholesky. All 1,734 nonzero basis cases have positive energy and match independent energy/constraint-work values. | Passed. |
| Engineering shear and field conventions | Six independent engineering-strain basis cases prescribe symmetric affine gradients; shear gradients are half engineering shear. All eight Gauss-point strain/stress records and all nodal displacements are compared with independent expectations, including absolute known-zero tolerances. | Passed for all 1,734 cases. |
| Identity, principal-axis permutation and 3D rotations | The original sample file's SHA-256 matches the earlier 288-sample library sweep exactly. It contains identity, a cyclic permutation and general 3D frames. A separately declared right-handed 90-degree Z rotation passes all six basis cases. The current unit test also checks the explicit quarter-turn permutation of normal/shear stiffness entries. | Passed. The cyclic permutation is not described as a 90-degree rotation. |
| Independent isotropic limit | Each of the 32 rotated isotropic samples is checked against the closed-form Lamé matrix. Its closed-form stress supplies exact known-zero field components. Current unit tests independently check isotropic rotation invariance and an analytically rotated orthotropic uniaxial state. | Passed. |
| Refusals | Four original invalid sweep samples fail without a complete manifest. The separate current-worker control suite refuses zero/negative moduli, indefinite and ill-conditioned compliance, mirrored/non-orthonormal frames and an unknown material field. A valid-control parser trial refuses five non-finite, overflowing or incorrectly typed numeric inputs without a complete result. The library test separately checks NaN shear refusal. | Passed for the declared controls. |
| Current executable and source identity | The release worker and importer were rebuilt with the current lockfile and `exact-jacobian`; 82 all-feature analysis tests pass. Input/result manifests, execution-time specification, scripts and executable hashes are checked and retained with the workspace source inventory and logs. | Passed for these identities. |

The largest coefficient error was `5.04e-15` of the reference coefficient scale;
the largest symmetry error was `5.26e-16`. The smallest reconstructed stiffness
eigenvalue was approximately `2.58e8 Pa`. The largest closed-form isotropic
coefficient error was `1.44e-15`, and the largest relative energy error was
`5.06e-15`. The predeclared limits remain `1e-6` for coefficient/field/energy
comparisons and `1e-10` for symmetry. Every per-case field, known-zero, residual,
equilibrium and work value is retained in the receipt; no threshold was relaxed.

The [material-refusal receipt](../../outputs/stage2-benchmarks/worker-material-refusals-current-20261028.json)
and [numeric-parser receipt](../../outputs/stage2-benchmarks/worker-nonfinite-20261028/receipt.json)
use the same worker and importer identities. The latter checks strict JSON/schema
refusal; its malformed numeric tokens do not reach the constitutive operator.

These are fully prescribed affine, one-cell numerical fixtures with synthetic
materials. NumPy is a floating-point reference, and the importer shares project
libraries. Free-interior solves, non-affine accuracy, mesh refinement, CAD and
physical measurements remain separate evidence. This finite benchmark program
provides numerical verification on the declared cases; it supplies no universal
formal proof or physical calibration. A different selected backend or changed
constitutive/field implementation must repeat the corresponding verification.

### Later worker build, 2026-10-28

The [sealed-launch audit](sealed-worker-launch-20261028.md) records the subsequent
worker identity `14f5901d…`. Although constitutive/solver/field sources and Cargo
files are unchanged, shared contract compilation changed executable bytes. The
[complete repeated 1,734-case sweep](../../outputs/stage2-benchmarks/sealed-constitutive-20261028/receipt.json)
passes on that worker with the frozen verifier, original sample identity and
unchanged tolerances. Original execution artifacts remain intact. This carries the
constitutive numerical criterion to the named new build without production or
physical admission.
