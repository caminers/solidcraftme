# Rust median Hex8 construction on independent native geometries

A bounded Rust median constructor now produces actual Hex8 meshes for the four
independent native convex-prism captures. Exact binary64 cell checks, conforming
topology, exterior bilinear-patch separation and manufactured full-field solves
pass. This is a meshing component and research verification, not a selected or
admitted engineering mesher. S2-04/S2-05 and the full Stage 2 outcome remain open.

## Implementation and ancestry

[The constructor](../../crates/analysis/src/median_hex.rs) accepts an explicit
positive tetrahedral partition and emits four median Hex8 cells per tetrahedron.
It does not select or qualify the Tet4 solver or an external tetrahedral mesher.
Shared midpoint/centroid nodes use canonical original-vertex subsets. Every node,
cell and exterior quad retains ancestry; each exterior parent triangle must map
to exactly three quads. CAD face names are supplied by the separately verified
source mapping, not invented by the constructor.

It rejects invalid/nonfinite/coincident/unused nodes, bad connectivity, duplicate
or nonpositive parent cells, unresolved parent face orientation, nonmanifold or
disconnected input and exhausted size/precision limits. Actual generated cells
must pass exact Jacobian positivity, the existing sufficient individual-cell
injectivity screen and combinatorial topology, including coincident-node checks.
Parent global geometry/source qualification remains separate.

The caps are 2,500 parent tetrahedra, 10,000 child cells, 20,000 output nodes,
coordinate magnitude at most `1e6` m and exponent span at most 256. A normalized
parent determinant at or below `1e-10` is refused. Existing predicate work caps
can impose a further refusal; no incomplete screen is treated as passing.

[Independent source/reference reconstruction](native-convex-source-correspondence-20261029.md)
provides the native ideal surface. A strict interior point cones its triangles
to a tetrahedral reference; exact volume agrees with the native model. The
retained parent JSON contains the actual binary64 SI inputs, while a separate
file retains rational ideal coordinates and the original source face tags.

| Native case | Parent tets | Nodes | Hex8 cells | Exterior quads |
|---|---:|---:|---:|---:|
| Triangle prism | 8 | 53 | 32 | 24 |
| Pentagon prism | 20 | 125 | 80 | 60 |
| Octagon prism | 44 | 269 | 176 | 132 |
| Skewed pentagon prism | 16 | 101 | 64 | 48 |

[Construction evidence](../../outputs/stage2-native-median-hex-20261029/construction-receipt.json)
checks every generated node against its exact ideal ancestry. Reference exterior
quads have exact original-triangle coverage, area vectors and first moments.
Matching bilinear shape weights bound both directed boundary distances by the
largest vertex discrepancy, below the declared `1/4000000` m limit. Exact
rational integration of each actual trilinear determinant gives positive cell
volumes; summed relative volume deviations are at most `1.20e-16`, below the
predeclared `1e-9` limit. These volume/distance checks do not alone prove global
injectivity.

## Actual bilinear boundary checks

[The new exact separator](../../crates/analysis/src/boundary_separation.rs) uses
the convex hull of each bilinear patch's four control points. Strict separating
planes certify disjoint hulls. Supporting-plane combinations certify contact
only at the declared common vertex or cyclic edge, with strict inequalities for
every other control point. Shared-node pairs are checked, not skipped. In-plane
axes handle coplanar patches; unsupported/inconclusive cases fail closed in the
probe. Work caps are one million candidate visits and forty million axis tests.

[All distinct exterior patch pairs pass](../../outputs/stage2-native-median-hex-20261029/boundary-receipt.json)
in the four actual meshes, with zero inconclusive pairs. This is a check of the
bilinear patches themselves, not their triangulated visualization. Per-patch
injectivity is supplied separately by the actual cell screen. No whole-volume
admission flag follows automatically.

Global inverse-map qualification still needs an explicit reference-domain and
hypothesis audit. [Krömer's primary paper](https://arxiv.org/abs/1912.11086) gives
global invertibility results with domain, regularity and boundary assumptions;
it is not a rule that any positive-Jacobian mesh is globally valid. This component
does not claim that theorem has been implemented as an admission decision.

## Independent fields and validation scope

The predeclared manufactured patch prescribes an affine displacement on the
complete exterior, with zero body forces and a synthetic fully coupled rotated
orthotropic material. The actual worker retains every displacement, reaction,
strain and stress record. The independent reference inverts compliance and
transforms the strain/stress tensors explicitly.

[Full-field replay](../../outputs/stage2-native-median-hex-20261029/affine-replay.json)
passes all four cases. Maximum relative L2 errors are `4.94e-11` displacement,
`7.58e-10` strain and `4.08e-10` stress, against `1e-7` limits. Reaction force,
moment and constraint work are recomputed from the retained records; energy also
agrees with the analytic uniform-field value. The reported free residual meets
its declared gate but is not independently reassembled by this replay. This is
not physical force/support transfer or a mounted-part prediction.

[The complete component receipt](../../outputs/stage2-native-median-hex-20261029/receipt.json)
records 207 default/224 exact-feature workspace tests, six new component tests,
warnings-denied Clippy, formatting and three-library wasm with the exact feature.
Six CLI controls refuse malformed/oversized inputs and existing output paths.
No dependencies or lockfiles changed. All 179 retained root source/license/fixture
files match before/after checks. Earlier intermediate construction results and
the initial Clippy correction are retained.

The preceding clean host/runtime builds remain tied to their frozen source
checkpoint; they do not contain this new component. Physical transfer/support
resolution, source/admission integration, global volume qualification, refinement
and full dependency/material/engineering requirements remain open. The original
universal input/adapter scope has not been replaced by these four qualification
candidates.

Subsequent checkpoints add [native-face transfer research](native-patch-transfer-20261029.md)
and [an exact global volume-map certificate](native-global-map-20261029.md) for
these same actual meshes. They preserve this component checkpoint and its source
identity; no product admission or complete Stage2 gate follows automatically.
