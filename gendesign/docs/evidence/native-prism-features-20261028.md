# Native prism feature, face and mesh evidence

Recorded 2026-10-28. The [new checker](../../scripts/check-native-prism-features.py)
links the retained native feature declaration, all six captured face names, tagged
3MF, frozen analysis input and exported worker mesh for the explicit prism grammar.
The [combined receipt](../../outputs/stage2-native-prism-features-20261028/summary.json)
passes seven pytest cases and six retained study checks. **This is scoped evidence
for declared feature semantics; general CAD/geometry qualification, engineering
admission and Stage 2 remain open.**

## What is checked

The [prospective core specification](../../outputs/stage2-native-prism-features-20261028/spec-at-native-evaluation.md)
was written after inspecting the fixture, before implementing/evaluating the checker.
It is not blinded. Duplicate JSON keys, nonfinite/excessive numeric literals,
unsupported geometry fields, extra features, transforms, unknown format versions,
unsupported/unsatisfied constraints and ambiguous face names are refused.

Accepted geometry has native format `solidcraft/42`, millimetre coordinates, no
user expressions, one XY rectangle sketch and one positive, total-distance,
new-body extrusion. The checker derives start/top and side rectangles directly
from feature/curve identifiers and stored coordinates, without calling the CAD
kernel. Only coincidence constraints already exactly satisfied by stored points
are supported. It requires native literals to be exactly binary64 representable.
The source surface and worker mesh endpoints must also agree exactly in SI units;
other coordinates/meshes are refused rather than rounded into a zero-error claim.
This arithmetic domain is narrower than all possible rectangle dimensions.

All eight vertices and twelve outward triangles must form the declared six full
rectangles. Every face-map body/object/name/index, exact reported area and triangle
tag must identify its independently derived rectangle. Face roles follow the
pinned host's persistent-name writer/parser/tests; their file hashes are retained.
The host's `exact` label and `certified_cad_error_bound: false` metadata are preserved
and are not used as proof. The full Cartesian worker mesh must pass the existing
exact partition predicates, and its complete arrays must equal the digest-checked
frozen input mesh. Each source/surface/map/frozen-input hash is checked before use.

This strengthens the earlier [analytic source audit](../../scripts/audit-cuboid-source-analytic.py):
it removes the hard-coded `Bracket` body, supports explicit millimetre distances,
checks a defined native version and bounded grammar, refuses duplicate/unknown
input, checks outward orientation and all face areas, and binds the complete final
mesh and frozen input. It does **not** independently execute/certify another CAD
solver or prove every SolidCraft feature's semantics. Unsupported geometry stays
outside this diagnostic; the product's universal-input and adapter requirements
are unchanged.

## Retained studies

All six checks share the same original 4,422-byte native declaration, 3MF and face
map. The fine-refinement revisions replayed that capture; these are not six
independent geometries or newly manufactured parts.

| Retained study | Hex8 cells | Named faces checked |
|---|---:|---:|
| Earlier sealed desktop capture, 24³ | 13,824 | 6 |
| Fine refinement, 8³ | 512 | 6 |
| Fine refinement, 16³ | 4,096 | 6 |
| Fine refinement, 32³ | 32,768 | 6 |
| Fine refinement, 48³ | 110,592 | 6 |
| Startup-fixed candidate's actual desktop capture, 48³ | 110,592 | 6 |

For the accepted ideal declaration and parsed representations, both directed
feature-to-surface deviations and both surface-to-mesh deviations are exactly
zero. The declared body is 0.25 × 0.125 × 0.375 m. `F2:start` resolves to z=0 and
`F2:side:a` to y=0; the other four face identities and areas are checked as well.
These results are conditional on the explicit feature grammar, stored solved
coordinates and declared native-format semantics. They do not authenticate source
ownership, executed host origin or a physical material/process profile.

The [joint boundary chain](../../outputs/stage2-native-prism-features-20261028/boundary-chain.json)
reuses the retained Cartesian boundary auditor on these exact frozen inputs.
Complete patch quads, support DOFs and every nodal load pass its unchanged 1e-11 N
criterion. Exact rational sums of all stored nodal forces and cross-product moments
agree with the declared uniform patch and ideal native face centroid: maximum
relative force error is 6.17e-15 and moment error 3.17e-15, below the prospectively
retained 1e-6 criteria. No extra point load is introduced. This checks the frozen
arrays under the declared model; it is not physical calibration or arbitrary-surface
transfer qualification.

## Controls and reproduction

Seven pytest cases cover three translated/scaled synthetic rectangles, an already
satisfied origin-coincidence case, malformed geometry/constraints, changed native
distance/reference, altered body/face/index/area, source tag or winding corruption,
missing/extra cells, duplicate JSON keys, numeric limits, modified source bytes,
a rehashed frozen-input/worker-mesh mismatch and refusal to overwrite a report.
The synthetic controls are independently constructed and do not count as new
native captures. Earlier receipts before frozen-input binding are retained in a
separate historical directory; only the current bound receipts are used.

```bash
python3 -m pytest -q tests/test_prism_surface_equivalence.py
python3 scripts/check-native-prism-features.py \
  --bundle outputs/stage2-benchmarks/prism-fine-20261028/48/bundle \
  --output NEW_NATIVE_PRISM_REPORT.json
```

The output directory retains execution-time checker/spec/test snapshots, control
stdout/stderr, exact source/mesh identities and the combined verification runner.
The core specification hash is preserved separately from the later, prospectively
written joint-boundary follow-up. No original capture, result, benchmark threshold,
material claim, native runtime source or production admission policy was changed.
S2-04/S2-05 and Stage 2 remain open. The later [S2-08 audit](stage-2-refinement-audit.md) separately verifies its numerical convergence criterion; this native feature check alone does not close that criterion.
