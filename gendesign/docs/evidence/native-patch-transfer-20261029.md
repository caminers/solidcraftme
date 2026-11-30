# Native-face load and support transfer experiment

The [retained receipt](../../outputs/stage2-native-patch-transfer-20261029/receipt.json)
passes constant-traction force/moment and support-footprint checks on all 29 faces
of the four independently authored native prisms. This advances S2-05 research
evidence. Stage 2 remains incomplete; no gate is newly closed.

The [policy](../../outputs/stage2-native-patch-transfer-20261029/policy.json)
was declared before evaluation. The actual Rust
[probe](../../crates/analysis/examples/native_patch_probe.rs) calls the existing
`surface::integrate` on the actual binary64 meshes from the
[median-Hex construction checkpoint](native-median-hex-20261029.md). It has strict
JSON input, a 16 MiB intake limit, explicit axes and exclusive output creation.
It does not add a service contract or change a library/dependency/lockfile.

The [driver](../../outputs/stage2-native-patch-transfer-20261029/run.py)
groups exterior quads by their retained parent-triangle native face tag, retaining
each captured revision and exact native face name. No guessed face names or
nearest-node selection are used. All 5/7/10/7 native faces are covered.

The independent reference integrates bilinear shape functions times the signed
projected Jacobian using exact rational tensor Simpson quadrature on the ideal
planar reference. The projection scale cancels in normalized nodal force weights.
This differs from the Rust floating-point Gaussian area-norm algorithm. Native
polygon triangulation independently supplies area and centroid. Exact projected
quad areas and first moments must equal the native polygon values before force
comparison. Actual nodal forces are summed again to check resultant and moment
about the declared offset origin; the reported totals are checked separately.

For each patch the probe enumerates zero-displacement constraints for four axis
sets: XYZ, X, YZ and empty. The expected footprint comes independently from **all
exact-reference mesh nodes on the exact native supporting plane**. It must equal
the quad node union, and every expected node/axis occurs exactly once with no
extra constraints. Thus the check catches missing/additional patch nodes as well
as incorrect DOFs. These axis subsets are transfer cases, not claims that every
subset sufficiently constrains a structural solve.

| Comparison | Largest observed component error | Declared limit |
|---|---:|---:|
| Nodal force | 2.221e-15 N | 1e-11 N |
| Resultant force | 2.487e-14 N | 1e-10 N |
| Moment | 6.662e-16 Nm | 1e-11 Nm |
| Centroid | 7.633e-17 m | 1e-12 m |
| Relative area | 1.444e-15 | 1e-10 |

All 116 patch/axis runs pass. Duplicate faces, duplicate/invalid axes, unknown
input fields and bow-tie ordering are refused; an existing output remains
byte-identical. A [separate replay](../../outputs/stage2-native-patch-transfer-20261029/verification.json)
verifies retained input/output/source/capture hashes and recomputes discrete force
and moment with exact rational arithmetic on the actual binary64 node/force
values. Its largest exact resultant component error is 2.610e-14 N, and its
largest exact-versus-reported moment discrepancy is 1.409e-16 Nm; both pass the
same declared gates. The release example builds offline with the locked dependencies;
its Clippy check with warnings denied and workspace formatting pass. The
[180-file source snapshot](../../outputs/stage2-native-patch-transfer-20261029/source.json)
retains the new example and verifies that all 179 preceding source files remain
byte-identical. Previous 207/224 workspace test results apply to those preceding
library sources; this increment is checked through the actual example runs.
The earlier union-derived footprint run is preserved under
`initial-union-footprint/`; the final receipt uses the stronger native-plane check.

This is an explicit research probe, not an admitted product region resolver.
The source correspondence and reference construction remain prerequisites, and
the meshes still lack whole-volume qualification. No mounted-part solve, fixed
geometry refinement, calibrated physical prediction or host/service admission is
claimed. Physical region selection must still be connected to validated immutable
product contracts and exercised in the full engineering workflow before S2-05
can close. Prior clean-build binaries predate both this example and the preceding
median-mesh component.

A subsequent [global small-rounding certificate](native-global-map-20261029.md)
establishes global injectivity of these retained volume maps under its audited
reference hypotheses. It does not install the missing product admission path.
