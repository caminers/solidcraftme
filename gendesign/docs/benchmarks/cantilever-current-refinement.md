# Current-worker cantilever bending refinement

Declared 2026-10-28 before executing this continuation. The older 2026-10-26
cantilever values have been inspected: their last summary reports one transition,
not two successful final transitions. Preserve those observations and failures.
Do not infer a current-worker result from the old executable's output.

Use the original uniform-traction 8 × 1 × 1 m cantilever, synthetic isotropic
E=2e9 Pa, nu=0.3, fixed x=0 face and uniform total [0,-1,0] N on x=8. Use the
explicit structured Hex8 grids [4n,n,n] for n=8,10,12,16. Each original face quad
contributes one quarter of its exact area fraction to each node. The expected
resultant is [0,-1,0] N and moment [0.5,0,-8] Nm about [0,0,0]. Exactly
3(n+1)^2 support DOFs are fixed. Freeze every mesh/material/load/constraint input
and retain all worker fields and independent reference inputs/outputs.

Run the current packaged worker and frozen independent-process importer. Require
free residual <=1e-8, global force and moment imbalance <=1e-6 relative to 1 N and
sqrt(66) Nm respectively, and valid digest-bound field output. Record selected
Y displacement at [8,0.5,0.5] m and applied work (unit-load compliance). Require
positive work, the same displacement sign and stable response trends. Both final
10→12 and 12→16 relative work and selected displacement changes must be strictly
below 2%, normalized by the finer nonzero value. Earlier failures stay failures;
no solver/resource limits or threshold may be raised to obtain a pass.

Build a separate MFEM 4.10 reference with its standard isotropic
ElasticityIntegrator and native physical vector gradients. This replaces no
application code/dependency: it is an external research reference under the
previously recorded MFEM policy. Its lambda/mu and field reconstruction must use
nu=0.3 consistently, not the nu=0.25 prism reference. Verify the retained archive,
configured static library and build settings before compilation; retain compiler
command, source/executable hashes and all output. The same explicit mesh, forces
and supports are shared inputs, not independent geometry/loading validation.

At each grid compare every worker displacement and Gauss-point engineering strain
and stress record, selected tip displacement and applied work to MFEM at relative
L2/scalar differences <=1e-6 with nonzero reference norms. Require MFEM residual
<=1e-8. Keep the Euler–Bernoulli value 1.024e-6 m/N as an explicitly approximate
beam-theory comparison; 3D clamping, Poisson contraction and shear effects prevent
using it as an exact 3D discrete solution or a new acceptance threshold.

Keep per-process address space at 2 GiB and a 900 s run limit. Record elapsed time
without ranking performance under concurrent build/CI load. This is numerical
bending/refinement evidence, not CAD/mesher, physical profile, peak-stress,
production-backend or complete Stage 2 qualification.
