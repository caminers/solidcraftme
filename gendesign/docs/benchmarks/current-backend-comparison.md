# Current worker/reference resource and direct-cancellation comparison

Declared before these runs. Reuse the exact current cantilever mesh/material at
n=8 and n=16: beam 8 x 1 x 1 m, grid 4n x n x n, E=2e9 Pa, nu=0.3. The bending
case retains its original supports, uniformly integrated -1 N y load and input
bytes. Construct a separate extension case on those same meshes: constrain ux on
x=0, uy on y=0 and uz on z=0, and integrate +1 N x traction over x=8 using the same
bilinear end-face weights. Its exact affine response is u=(x,-nu*y,-nu*z)/E,
strain=(1,-nu,-nu,0,0,0)/E, stress=(1,0,0,0,0,0) Pa and work=8/E J.

Use the current clean packaged worker (843d2d9b...), frozen independent importer
(c1079876...), and the newly source-bound standard MFEM isotropic reference from
the cantilever refinement audit. Verify the full identities before and after.
Retain all inputs, outputs, logs and timing files. Three trials per case/size
alternate execution order. Record wall time, GNU time peak RSS, output bytes,
input/output formats and importer time separately. Apply a 2 GiB address-space
cap and 900-second timeout per process. These are descriptive measurements on a
shared machine with concurrent host CI/builds, not a controlled speed ranking.

Require full displacement, strain, stress and work relative errors <=1e-6 and
both free residuals <=1e-8, with nonzero norms. For extension also compare both
solvers to the exact affine fields and work under those same norms. Preserve
the existing research-only importer status. These checks do not change the
constitutive/solve/refinement gate thresholds or add a physical claim.

For current-binary direct termination, create n=24 bending inputs (55,296 cells)
using the same original fixture. Three trials alternate worker/reference order.
After 0.25 s require the intended executable to be live, observe its /proc/exe
digest, CPU ticks, children and actual address-space limit, then send SIGTERM and
require reaping within ten seconds with signal exit and no success artifact.
Any partial worker directory is retained as incomplete. Require no child processes
at observation. This checks direct processes only: the phase may include parsing
or assembly, and no common numerical progress point, process-tree containment,
service cancellation/fencing or secure provenance equivalence is inferred.

Record executable sizes and readelf dynamic dependencies. MFEM remains an
external BSD reference, not linked into the app or offered as a packaged product
backend. A reference executable with a different I/O contract and no equivalent
portable importer is not a feature-identical product alternative. Selection must
consider the existing numerical, packaging, runtime/lifecycle and dependency
evidence; this comparison alone neither selects a backend nor admits analysis.
