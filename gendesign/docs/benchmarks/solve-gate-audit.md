# Current-target solve benchmark audit

Declared 2026-10-28 before the final energy follow-up and gate assessment. Audit the
original S2-07 criterion against current packaged-worker/importer identities:
rigid-body refusal and valid controls, principal extension, all three shears,
rotated free-interior patches, distinct load cases and independent references.
Include the declared native mm/m conversion and mounting-patch force/moment checks
at 2, 4 and 8 subdivisions. Retain actual results and every failed/excluded trial.
Use the existing numerical specification's field L2 <=1e-6, residual <=1e-8 and
force/moment <=1e-6 gates; retain stricter fixture-specific limits unchanged.

Use the preserved MFEM frame executable identified by its local build receipt,
and require the current importer to verify all six retained studies/twelve cases.
The initial temporary-reference trial whose identity did not match that receipt
is excluded from gate evidence. Matching local hashes do not independently
authenticate MFEM's source archive or qualify it as a product dependency.

Non-affine energy follow-up, declared before evaluation: on the exact existing
distorted 2×2×2 Hex8 fixture and two load patterns, compare worker strain energy
with `0.5 u^T K u` and applied work with `f^T u` using the independently assembled
NumPy stiffness and solution. Require nonzero positive energy/work reference
scales, relative errors <=1e-6, and energy-balance error <=1e-6 normalized by twice
the reference strain energy. Preserve original field/variation/residual checks,
current importer force/moment gates and all inputs/results. No tolerance changes.

Assess the numerical benchmark criterion on the current Rust Hex8 qualification
target. Production selection, qualified CAD/face transfer, continuum refinement,
physical calibration, distribution and complete product acceptance remain governed
by the other Stage 2 gates. This program uses synthetic numerical fixtures and
shared discrete inputs for alternate-solver comparisons.
