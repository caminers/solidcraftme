# Packaged-worker constitutive sweep

Declared 2026-10-28 before execution. Reproduce the exact 256 orthotropic and 32
isotropic material/frame samples and four invalid samples from the seed-20261026
library sweep. Require the reconstructed sample-file SHA-256 to match that earlier
receipt, preserving its identity and limitations. Rebuild the packaged Rust worker
and separate importer verifier from the current locked source.

For each valid material, submit one unit Hex8 with six separately named cases. In
case k, prescribe the symmetric affine displacement for engineering strain
`1e-6 e_k` at every node, with zero forces. Use engineering order
`xx, yy, zz, xy, yz, zx`; shear displacement gradients are half the engineering
shear. Verify every emitted case through the importer. Independently rotate the
compliance tensor using NumPy, invert it and compare every Gauss-point strain
and stress component and every nodal displacement. Require relative field L2
error <=1e-6, using a nonzero reference norm; for known-zero components require
absolute error <=1e-12 m or strain, and <=1e-6 Pa for stress.

Reconstruct the complete stiffness from the six stress columns. Require coefficient
error <=1e-6 relative to the largest reference coefficient, symmetry error <=1e-10
relative to the largest actual coefficient, positive minimum eigenvalue and
successful compliance Cholesky. Compare all 32 isotropic matrices independently
with the closed-form Lamé matrix at coefficient error <=1e-6. For each basis case
require positive strain energy, energy and constraint-work agreement with
`0.5 strain^T C strain` and twice that value respectively at relative error <=1e-6,
free residual <=1e-8 and the importer's global force/moment gates <=1e-6.

Require the four original invalid material/frame samples to fail without a complete
study manifest. Retain exact inputs, results, verifier outputs, errors and source,
executable, reference and specification hashes, including failures. This is the
research qualification target through its packaged interface, not production
selection. Fully prescribed affine one-cell cases do not test a free-interior solve,
non-affine accuracy, mesh refinement, CAD/boundary transfer or physical calibration;
those remain separate requirements. NumPy is a floating-point reference, and the
importer shares project code with the worker.

Before the final replay, use the closed-form isotropic stress directly for its
field and known-zero checks, in addition to the rotated-compliance comparison;
do not let floating-point rotation noise hide analytically zero components.

Parser follow-up, declared before execution: use the retained valid first-material
input as a control, then replace its first Young modulus separately with raw JSON
tokens `NaN`, `Infinity`, `-Infinity`, `1e400` and the string `"NaN"`. Require the
control to complete and pass the importer. Require every mutated input to return
nonzero and produce no complete study manifest; retain exact inputs and stderr.
These test strict transport/schema refusal, not passage of non-finite values through
the JSON parser to the numerical operator.

Gate-audit follow-up, declared before execution: retain the original sample-file
identity and add one separate copy of the first orthotropic material with the
explicit right-handed 90-degree Z rotation `[[0,-1,0],[1,0,0],[0,0,1]]`. Apply all
six basis, field, matrix, symmetry, energy and verification checks to it. This
supplements the original sweep's identity and cyclic axis permutation; do not
describe that cyclic permutation as a 90-degree rotation. Report the 288 original
materials and this supplemental material separately, for 1,734 valid basis cases.
