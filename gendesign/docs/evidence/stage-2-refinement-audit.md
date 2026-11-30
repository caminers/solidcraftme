# Stage 2 bending and refinement audit

Recorded 2026-10-28. **S2-08's numerical convergence criterion passes for the current
Rust Hex8 qualification target**, on the worker/importer identities in the
[requirement audit](../../outputs/stage2-refinement-gate-audit-20261028/summary.json).
It verifies the original bending, fixed-geometry, selected-displacement/compliance,
residual and equilibrium requirements. S2-03/S2-07/S2-08 now have verified numerical
component criteria. **The other eight gates and Stage 2 remain incomplete.**

## Scope and retained declarations

The [audit program](../benchmarks/refinement-gate-audit.md) applies the unchanged
[numerical specification](../benchmarks/stage-2-numerics.md). The current packaged
worker is `843d2d9b497d22393db9c401f5a8021d36339f11d2cb62c802494545c82ac443`;
the frozen importer is
`c1079876bc30a92c71f2609ee49163d54580dfed22aa2f5417227a35837874f0`.
No numerical Rust/Cargo source, solver limit or convergence threshold was changed.
The new C++ programs are separately executed MFEM research references, not product
dependencies or a backend selection.

The old 2026-10-26 cantilever summary's `last_two_relative_changes` describes only
the last pair of meshes. Its earlier 6→8 transition exceeds 2%; it does not prove
two successful final transitions for the current executable. The original receipt
is preserved. The [current cantilever declaration](../benchmarks/cantilever-current-refinement.md)
therefore prospectively fixes four grids before new solves. The
[rotated-prism declaration](../benchmarks/current-orthotropic-prism-refinement.md)
also precedes its new material/geometry calculations. Neither threshold is selected
from these new results.

## Current cantilever bending

The [current bending receipt](../../outputs/stage2-cantilever-current-20261028/run/receipt.json)
uses the original 8×1×1 m uniform-traction cantilever, E=2 GPa, nu=0.3, fixed x=0
and total `[0,-1,0] N` on x=8. Its 3D meshes have `[4n,n,n]` cells per axis.
The physical tip point `[8,0.5,0.5] m` remains unchanged. Complete Cartesian
partition predicates independently verify the declared mathematical box; fixed
DOFs and every finite-patch nodal weight are checked. It is a mathematical fixture,
not a newly captured CAD body or manufactured specimen.

| n | Cells | Applied work (J) | Selected Y displacement (m) |
|---|---:|---:|---:|
| 8 | 2,048 | 9.97191064430e-7 | -9.97150614841e-7 |
| 10 | 4,000 | 1.00758097232e-6 | -1.00753334430e-6 |
| 12 | 6,912 | 1.01340968598e-6 | -1.01335698149e-6 |
| 16 | 16,384 | 1.01938797992e-6 | -1.01932897815e-6 |

| Required final transition | Work change | Displacement change | Strict <2% |
|---|---:|---:|---|
| 10→12 | 0.5752% | 0.5747% | Passed |
| 12→16 | 0.5865% | 0.5859% | Passed |

Work is unit-load compliance here. A newly compiled MFEM 4.10 reference uses its
standard isotropic `ElasticityIntegrator` and native physical gradients, consistently
with nu=0.3. Every nodal displacement and Gauss-point engineering strain/stress
record, work and tip value agrees within **2.14e-10 relative error**, below 1e-6.
Maximum worker/reference residuals are 6.37e-10/4.46e-10, below 1e-8. Independently
checked force/moment imbalance meets 1e-6 using 1 N and sqrt(66) Nm scales.

The Euler–Bernoulli value 1.024e-6 m/N remains an approximate comparison only;
3D clamp, Poisson and shear effects prevent treating it as an exact solution.
It is not used as a replacement acceptance threshold.

## Current rotated-orthotropic fixed prism

The [derived orthotropic study](../../outputs/stage2-orthotropic-prism-current-20261028/run/receipt.json)
preserves the exact captured-prism mesh, load and support arrays at 8/16/32/48
levels, replacing only the explicitly declared synthetic material/case context.
It uses three distinct Young moduli, three distinct shear moduli, three Poisson
ratios and a 0.6/0.8 XY rotation. The audit checks exact seed hashes, arrays and
[native-feature/face/mesh evidence](native-prism-features-20261028.md).
The selected physical point is `[0.25,0.125,0.375] m`.

| Divisions | Cells | Applied work (J) | Selected Y displacement (m) |
|---|---:|---:|---:|
| 8 | 512 | 5.19849189649e-6 | -1.23595855310e-6 |
| 16 | 4,096 | 5.50407315472e-6 | -1.30979680178e-6 |
| 32 | 32,768 | 5.58929194215e-6 | -1.33016743968e-6 |
| 48 | 110,592 | 5.60591299000e-6 | -1.33410188710e-6 |

| Transition | Work change | Displacement change | Strict <2% |
|---|---:|---:|---|
| 8→16 | 5.5519% | 5.6374% | Failed; retained |
| 16→32 | 1.5247% | 1.5314% | Passed |
| 32→48 | 0.2965% | 0.2949% | Passed |

Changes use the finer nonzero value as denominator. All cases have positive work,
negative selected displacement and stable response trends. At fixed load,
compliance is work divided by squared force magnitude, so its relative change is
the reported work change. The independent MFEM orthotropic reference is rebuilt
against the verified local library and receives the exact retained rotation file.
All displacement/strain/stress and scalar comparisons pass 1e-6; the largest field
error is **6.98e-11**. Maximum worker/reference residuals are 1.77e-10/1.42e-10.
Force and moment imbalance pass 1e-6 on the declared 10 N and bounding-diagonal
moment scale. All processes retain the 2 GiB address-space and 900 s limits.

The original [same-revision isotropic prism refinement](prism-fine-refinement-20261028.md)
remains separately retained. Its accepted scientific outputs replay byte-identically
on the current worker. The audit does not relabel old solver/reference runs as new
ones. All new reference inputs, displacements, gradients/fields, stdout and build
commands/source/executable/library/archive hashes remain available.

## Qualification limits

The earlier [10% exploratory cross-mesh field screen](../../outputs/stage2-benchmarks/cuboid-orthotropic-field-refinement-20261027.json)
remains failed on its original coarse pair; it is not relabeled or waived as a
stress-accuracy result. The original specification distinguishes that diagnostic
from the displacement/compliance criterion audited here. Within-mesh agreement
with MFEM is also distinct from cross-mesh field convergence.

This verifies finite numerical benchmark criteria, not arbitrary continuum error,
stress maxima, physical stiffness or general CAD support. The derived orthotropic
material is synthetic and does not claim correspondence to the captured native
isotropic material card or printer process. The native feature checker retains its
explicit grammar, stored-coordinate and exact-arithmetic assumptions. Those do not
constitute arbitrary CAD-kernel or source-authorship certification.

Shared mesh/load/support arrays limit what alternate assembly proves. Local build
records do not authenticate the reference/toolchain supply chain. General
CAD/mesher and face-transfer admission, material/process applicability, recorded
physical reference qualification, production backend/distribution and complete
native acceptance remain separate open gates. Numerical, field, backend, geometry
or transfer changes require the corresponding verification to be repeated.
