# Actual native meshes: global small-rounding certificate

[The exact research checker](../../outputs/stage2-native-global-map-20261029/check.py)
and [receipt](../../outputs/stage2-native-global-map-20261029/receipt.json) pass
for all four independently captured native meshes, totaling 352 Hex8 cells.
[The full derivation and hypothesis audit](../research/median-global-map-proof.md)
establish a sufficient global volume-map injectivity argument for this exact
reference/median construction. This advances the geometric evidence for S2-04;
it does not close the entire gate or install product admission.

The argument first establishes an exact convex reference tetrahedral and median
partition. It then bounds the actual rounding displacement on every reference
cell. Shared bilinear parameterizations establish continuity, and convexity of
the reference domain extends the local bound to all points. If its global
Lipschitz bound q is below one, distances under the actual map are bounded below
by (1-q) times reference distances. Thus actual cell interiors cannot overlap,
and shared contacts have precisely their reference identities. Positive local
Jacobian and exterior bilinear-pair checks remain independent cross-checks.

The [policy](../../outputs/stage2-native-global-map-20261029/policy.json) was
declared before evaluation and requires q<=1/2, with no inconclusive reference
triangle pair accepted. All arithmetic for the certificate uses exact rational
coordinates, actual dyadic node values and exact matrix inverses.

| Native case | Hex8 cells | Certified displacement Lipschitz upper bound |
|---|---:|---:|
| Triangle prism | 32 | 1.603e-14 |
| Pentagon prism | 80 | 1.832e-13 |
| Octagon prism | 176 | 4.376e-14 |
| Skewed pentagon prism | 64 | 1.994e-14 |

The reference-surface predicate checks **all** distinct triangle pairs, including
shared contacts. Exact supporting-plane separation confines each contact to its
indexed edge or vertex; a zero-area intersection with an unindexed contact is
refused. Together with the preceding native face coverage and manifold checks,
this establishes the geometric boundary complex required by the cone argument.
The strict interior center, complete parent cone identities, every median node
ancestry, every cell order and every shared quad parameterization are checked.

Eight negative controls pass: excessive rounding, wrong cell parameterization,
duplicate ancestry, unindexed triangle contact, overlapping triangles with a
shared vertex, an understated inverse constant, q>=1 policy and a policy allowing
inconclusive reference pairs. A valid shared-edge control passes. The initial
script syntax error was corrected before the first run; earlier passing receipts
before constant-policy hardening are retained separately rather than overwritten.

[Retained-byte replay](../../outputs/stage2-native-global-map-20261029/replay.json)
passes reexecution of the same checker on every cell and all eight controls.
The [closure manifest](../../outputs/stage2-native-global-map-20261029/closure.json)
binds52 input/helper/policy/proof files and verifies all180 retained root source
files remain unchanged. Reexecution checks reproducibility and byte closure;
it is not an independent second proof algorithm.

The result is an exact-arithmetic certificate plus a written mathematical proof,
not formal proof-assistant verification. This dated checkpoint is a Python
research checker. A [subsequent Rust implementation](rust-global-median-20261029.md)
recomputes the geometric conditions and matches all cell bounds; final source
and worker/service admission remain open. No root library, host, service,
dependency or lockfile changed in this increment. The previous 180-file root
snapshot remains the source checkpoint. The original source/correspondence
authority boundaries and geometry-error requirements still apply; the certificate
proves injectivity, not arbitrary CAD fidelity or physical calibration.

The next implementation work is to bring these explicit reference and error
conditions into strict source/mesh admission, connect immutable native region
selection and mounting-interface analysis, and complete refinement and the full
engineering lifecycle. Other adapter domains and the remaining Stage 2 material,
dependency/distribution and applicability gates remain required.
