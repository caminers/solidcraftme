# Native length-unit equivalence

Declared 2026-10-28 before execution. In an isolated actual SolidCraft desktop,
create the same 250×125×375 mm rectangular prism twice using a closed XY polyline
and extrusion. In one document express every point coordinate and extrusion length
with explicit `mm` strings; in the other use explicit `m` strings for the same
physical lengths. Native SolidCraft coordinates and capture provenance remain
millimetres in both documents. Do not relabel a native document as metre-native.

Check one closed body, bounding box [0,0,0] to [250,125,375] mm and volume
11,718,750 mm³ at relative error <=1e-10 and coordinate absolute error <=1e-9 mm.
Bind exactly `F2:start` as the fixed support and `F2:side:a` as the uniform -10 N
Y load. Save before capture. Capture, generate 4×4×4 meshes, prepare with captured
cuboid and rectilinear guards, and solve using the same packaged worker and a real
socket service. Use synthetic E=2 GPa, nu=0.25 in both.

Require mesh bounds [0,0,0] to [0.25,0.125,0.375] m within 1e-12 m; require identical
converted mesh, material, nodal forces and constraints. Independently require
resultant [0,-10,0] N within 1e-10 N and moment [1.875,0,-1.25] Nm about the origin
within 1e-12 Nm, and exactly the three fixed DOFs on each z=0 node. Verify and export
both results, compare all displacement/strain/stress records at relative L2 <=1e-6
using nonzero scales, and compare applied work at relative error <=1e-6. Require
each free residual <=1e-8. Retain source documents, inputs, bundles, measurement,
native command results and executable/script identities, including failures.

This verifies the real native expression-to-capture-to-SI research path on two
unit spellings of one fixture. It does not establish arbitrary 3MF unit support,
CAD/mesher qualification, a physical material profile or production admission.

Follow-up declared before execution: repeat the complete preparation, force/moment,
support, solve, export and unit-equivalence checks at 2, 4 and 8 divisions per axis
for each of the two native captures. Retain one captured revision per unit spelling
and all six independent jobs. Keep every original tolerance. This supplies the
mounting-patch resultant and moment checks at each mesh refinement; record work
values without treating this unit-equivalence check as a convergence qualification.
