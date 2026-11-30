# Prospective convex faceted-solid Hex8 adapter

Status: investigation, 2026-10-29. This is a proposed adapter domain and
qualification program, not a selected mesher or an admitted geometry path.
S2-04/S2-05 remain open. The platform retains the original universal input and
adapter scope; a bounded adapter must advertise unsupported geometry explicitly.

The current rectangular feature checker does not establish general CAD support.
A separate route worth evaluating is a conforming median subdivision of a
validated tetrahedral partition. Each tetrahedron supplies four Hex8 cells using
its vertices, shared edge midpoints, shared face centroids and cell centroid.
This would reuse the selected Hex8 solver without treating the experimental
Tet4 solver or an external tetrahedral mesher as qualified.

## Proposed domain and authority

Begin with a single closed, connected, consistently oriented, convex faceted
solid. The facets must represent the immutable authoritative model, with explicit
SI conversion, frame, object and face identities. Convexity is a proposed
capability boundary, not a material/printer restriction. Concave solids, cavities,
assemblies and curved native surfaces need their own qualified adapter.

A captured display tessellation is insufficient authority. Before implementation,
specify and verify the native faceted-feature serialization and transform chain
against the captured source. Preserve referenced blobs and original imported
files. Any claimed fidelity to a source 3MF or native curved surface needs its
own checked conversion/error evidence. Do not reinterpret a display mesh as an
exact scientific input or infer the source units from its dimensions.

There is a concrete current-host boundary gap. At pin `506f79c0`,
`kernel::mesh_body` merges equal vertices, drops index-degenerate triangles and
can unify/reverse winding. Mesh bodies expose one host face and assign triangle
face index zero. Thus a raw `MeshImport` is not already a set of independently
selectable exact native facets. Its import/evaluation operations and boundary
identity need explicit validation; do not invent native face IDs or treat these
host repairs as qualified preprocessing. A native polygonal-prism source verifier
could be evaluated separately because its planar B-rep face names already pass
through the existing capture map. Neither route is qualified by this proposal.

Require exact names, finite coordinates, nondegenerate oriented facets, one
two-manifold boundary, no duplicates/intersections and a nonzero positive volume.
Check the convex half-space conditions using exact predicates on the actual
stored coordinates. An interior point must pass strict side tests. Joining it
to all boundary triangles then proposes a tetrahedral partition; conformity,
coverage and nonintersection still require explicit verification.

## Construction and current mathematical check

Use vertex-subset identities for every shared midpoint/centroid, independent of
coordinate coincidence or encounter order. Preserve each source triangle's
identity through its three exterior quadrilaterals. Reject rather than weld
ambiguous coordinates, alter source facets or repair an invalid source silently.

The [exact-rational reference probe](../../outputs/stage2-median-hex-proposal-20261029/canonical-map.py)
constructs the four cells of one reference tetrahedron. All four local determinant
polynomials agree after positive orientation. Its 27 degree-(2,2,2) Bernstein
coefficients are strictly positive, with lower bound `1/108` on `[0,1]^3`.
Direct shape-derivative evaluations agree at all 27 interpolation sites. Integrated
cell volume is `1/24`, summing to the parent tetrahedron's `1/6`.

The probe also checks 15 shared node identities, six oppositely oriented internal
quadrilaterals and twelve exterior quadrilaterals. Each parent face has three
planar exterior quads with exactly the same oriented area and first moment.
These are exact-rational reference checks. They do not establish global
injectivity/nonintersection, actual native authority, binary64 generation or
engineering transfer. No production claim follows from a positive Jacobian alone.

## Predeclared implementation and qualification work

The first bounded prototype should refuse more than 2,500 source triangles,
10,000 generated Hex8 cells or 20,000 nodes, and impose a bounded exact-predicate
work budget. These are investigation resource caps, not demonstrated engineering
resolution limits. Record/refuse exponent range, arithmetic overflow, unresolved
classification and exhausted work. Never truncate the geometry or accept an
inconclusive predicate as passing.

Generate the actual binary64 mesh, then check its exact Jacobians, individual
injectivity, inter-cell intersections, shared interfaces, exterior closure and
source correspondence. Bound centroid rounding and full-surface/volume deviation
against an explicitly declared input tolerance. The rational reference calculation
does not supply that floating-point bound.

Before evaluation, declare load/support selectors, force/moment error scales,
element-quality limits, refinement levels and displacement/compliance acceptance
norms for the supported domain. Reuse the existing physical-patch integration
requirements; exterior area alone cannot establish the nodal transfer. Verify
support DOFs and overlap/refusal rules without hidden point loads. A job needing
more refinement than its resource caps allow must be refused.

Evaluate independently captured nonrectangular native faceted examples: tetrahedra,
octahedra, wedges, polygonal prisms and pyramids, including rotated/skewed/scaled
forms and alternate facet triangulations. Include concave/disconnected/cavity,
degenerate/thin, inverted, duplicate, open and self-intersecting refusal cases.
Require field/patch/reference and refinement checks on the resulting actual
meshes, then the full native immutable lifecycle. Successful synthetic local
maps cannot substitute for that source, transfer and application evidence.


## Subsequent source/surface investigation

[Independent native polygon-prism captures](../evidence/native-convex-source-correspondence-20261029.md)
now exercise triangle, pentagon, octagon, skewed-pentagon and concave-control
geometry. The exact-zero test refuses three convex captures. A separate explicit
correspondence check bounds their original and decoded-SI surfaces against the
ideal native faces, retaining every original artifact. Actual parsed surfaces
have zero reported exact-pair intersections and zero weld displacement. This
resolves neither volume meshing nor physical boundary transfer; the reference
median-Hex checks remain separate, and the complete original scope stays open.


## Subsequent Rust construction

[The implemented median-Hex component](../evidence/native-median-hex-20261029.md)
now constructs actual meshes on the four convex native references and passes
local exact cell/topology, bilinear boundary-pair, reference geometry and affine
field checks. This implements the bounded construction, not an admitted mesher.
Global reference-map qualification, physical transfer, refinement and integrated
source/admission rules remain required.

## Subsequent exact global map argument

[The written reference and rounding proof](median-global-map-proof.md), with
[four-case exact certificates](../evidence/native-global-map-20261029.md), now
establishes global injectivity for the352 retained actual median cells. Exact
reference boundary contacts, convex cone/median coverage, shared bilinear
parameterizations and a global displacement Lipschitz bound below one are
checked explicitly. This is an evaluated research certificate, not a selected
source adapter or runtime admission rule. The physical patch-transfer experiment
also passes; mounted-interface/refinement and integrated qualification remain.

[The subsequent Rust global-map checker](../evidence/rust-global-median-20261029.md)
now recomputes those geometric conditions and complete convex hull coverage,
matching all352 separate Python bounds exactly. It does not accept an external
qualification flag. Native authority, geometry-error and region binding into
the versioned worker/service, refinement and full engineering admission remain
required before selecting/admitting this adapter.

[The subsequent native-source adapter](../evidence/native-source-adapter-20261029.md)
now interprets bound literal polygon/extrusion features directly and derives its
own exact reference, native face/region identities and globally checked actual
meshes with explicit source error. These272 source-derived cells are a distinct
discretization from the earlier352 tessellation-derived cells. No display mesh
is substituted for native authority. Worker/service admission, actual physical
transfer on the new meshes, refinement and full engineering qualification remain.
