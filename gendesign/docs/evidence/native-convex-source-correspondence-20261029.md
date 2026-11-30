# Independent native polygon-prism source/surface correspondence

Four independently authored nonrectangular native prisms now pass a bounded
source/surface correspondence investigation: triangle, pentagon, octagon and
translated/skewed pentagon. An independently captured concave prism is refused
under the declared convex domain. This is research evidence toward S2-04, not
a selected mesher, engineering admission or closure of S2-04/S2-05.

## Native captures and declared rules

[Actual captures](../../outputs/stage2-native-convex-captures-20261029/receipt.json)
use the first clean-built native host, since reproduced byte-for-byte by the
second build. Each case has its own immutable native source, study/revision IDs,
tagged 3MF, face map and native screenshot. The octagonal screenshot was inspected.
These are different native geometries, not relabelings of the old rectangular
fixture. The initial mistaken `F2:end` fixture binding is preserved separately;
the actual engine reports the upper cap as `F2:top`.

The [initial policy](../../outputs/stage2-native-convex-captures-20261029/source-check-policy.json)
predeclares the grammar, size/work budgets, exact geometry rules and reported-area
summary tolerance. The reader allows one fully fixed XY line polygon with 3–64
edges and one positive literal-mm new-body extrusion, with strict format, units,
fields, supported pending declarations and exact face identities. Parameters,
expressions, constraints, unsupported features/transforms and concave/degenerate
profiles are refused. Saved selection metadata is validated strictly when present.

The original exact-zero check passes the triangle but refuses pentagon/octagon
nonplanarity and a skewed-pentagon point outside its ideal face. Those refusals
remain in the results; captured geometry is not overwritten or silently repaired.

## Independently bounded correspondence

A separate [predeclared correspondence policy](../../outputs/stage2-native-convex-captures-20261029/correspondence-policy.json)
sets an experimental 0.00025 mm maximum distance. It equals the explicitly
requested capture tolerance, but the check independently proves the actual
bound rather than trusting a kernel tolerance claim.

```mermaid
flowchart LR
  A[Immutable native features] --> B[Exact ideal planes and face polygons]
  C[Original tagged 3MF vertices] --> D[Shared vertex correspondence]
  B --> D
  D --> E[Exact ideal face coverage]
  C --> F[Actual runtime SI surface parser]
  D --> G[Two-sided whole-surface distance bound]
  F --> G
  F --> H[Exact surface-pair diagnostic]
```

Each original vertex receives one exact-rational correspondence on the common
intersection of all incident ideal native face planes. Every shared vertex keeps
one identity. Exceeding the bound, collapsing distinct vertices or inverting an
actual triangle is refused. This produces an explicit derived reference, not a
replacement for any source/capture artifact.

The reference must have full exact native face coverage: planarity, containment,
positive oriented triangles, pairwise zero-area overlap, matching area vectors
and first moments, closed edge/vertex manifold topology, connectedness and the
same signed volume. Corresponding triangles retain identical indices. Matching
barycentric points differ by at most their largest vertex displacement, yielding
both directed whole-surface distance bounds.

The [results](../../outputs/stage2-native-convex-captures-20261029/correspondence-check.json)
retain both the exact-zero refusals and the separately bounded checks. Exact
millimetre bounds are zero for the triangle and at most
`1/140737488355328` mm for the other accepted cases. Thirteen semantic refusal
controls pass. Two additional controls accept a displacement below the declared
bound and refuse one above it. Seven [intake controls](../../outputs/stage2-native-convex-captures-20261029/intake-controls.json)
refuse wrong roles/media, coherently rehashed wrong units/duplicate model entries,
missing/corrupt blobs and wrong sizes.

## Actual SI parsing and surface checks

[Retained parser inspections](../../outputs/stage2-native-convex-captures-20261029/inspection-receipt.json)
match the exact hashes used by the clean-built service's pair diagnostics.
They show zero weld displacement and unchanged vertex/triangle counts.
Triangle indices and face tags remain identical. The independent reference is
converted exactly by `1/1000` and compared to the actual decoded binary64 metre
coordinates. Whole-surface bounds are at most `1/72057594037927936` m in the four
accepted cases, below the separately declared `1/4000000` m limit. Exact volume
deviations are reported as measurements, not a volume-mesh acceptance criterion.

The [exact parsed-SI pair diagnostic](../../outputs/stage2-native-convex-captures-20261029/surface-pairs-receipt.json)
reports zero intersections for all five original captures, including the concave
control. Its inputs are bound to the retained inspections and source digests;
this is not an independent proof of every predicate implementation. The concave
case still fails the declared adapter domain.

No Hex8 volume mesh, global element injectivity/contact check, physical load/support
transfer, field solve on these new meshes, refinement qualification or admitted
native engineering workflow has been implemented by this investigation. The
[median Hex8 proposal](../research/convex-faceted-hex-adapter.md) remains a separate
prospective construction. The original universal input/adapter scope remains in
force; these cases do not prove arbitrary native/3MF geometry support.


Subsequently, the [Rust median-Hex investigation](native-median-hex-20261029.md)
constructs actual volume meshes and runs boundary/field checks on these four
convex inputs. Those later results remain separate from this source/surface
checkpoint and do not yet admit a complete engineering analysis.
