# S2-08 numerical requirement audit

Audit plan recorded 2026-10-28 after inspecting the current benchmark receipts.
This introduces no new numerical threshold or replacement fixture. Original scope
is S2-08: bending and fixed-geometry mesh refinement meet declared displacement /
compliance changes, residual and equilibrium norms. The full Stage 2 outcome,
geometry admission and physical reference gates retain their original requirements.

Verify the exact current packaged worker and frozen importer identities, every
retained input/result/reference hash, original declarations, and local reference
build/archive/library records. Require all four current cantilever grids and all
four derived rotated-orthotropic prism grids to pass every field/scalar reference,
residual and equilibrium norm. Recompute both final transitions and trends from
retained displacement/work fields; do not trust a summary's name or flag.

For the cantilever additionally check the complete Cartesian mesh against the
mathematically declared 8×1×1 m box, the fixed x=0 support set, finite x=8 nodal
uniform-traction weights and fixed physical tip point. Report its geometry as a
mathematical benchmark, not as a native CAD capture. The new MFEM reference uses
standard isotropic elasticity, nu=0.3 in assembly and field reconstruction.

For the prism, prove each derived input retains exactly the original immutable
mesh, force and support arrays and only replaces the explicitly declared synthetic
material/case context. Check its native-feature/face/mesh and joint boundary receipt
bindings. Native geometry checks retain their ideal-feature/arithmetic assumptions;
they do not authenticate/certify a general CAD kernel or a material/process card.
The distinct-orthotropic MFEM reference must receive the retained exact rotation.

Also retain the original same-revision isotropic 8/16/32/48 refinement and its exact
scientific-output replay on the current worker. The older single cantilever
transition and the failed prism coarse transitions are not relabeled as passes.

If all required numerical items pass, record only S2-08's numerical component
criterion as verified for these worker, importer, declarations and fixture domains,
consistent with S2-03/S2-07. Keep S2-04/05, material/process applicability, physical
calibration, backend/distribution and the full Stage 2 acceptance explicitly open.
No general continuum-error, stress-maximum, arbitrary-geometry or physical stiffness
claim follows. Numerical/field/backend changes require corresponding reverification.
