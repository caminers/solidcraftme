# Exact native triangle-median sweep and uniform refinement

This is a sufficient geometric argument for `swept_hex`, separate from the
tetrahedral cone/median construction. It does not infer solution convergence,
physical calibration, arbitrary CAD support or engineering admission.

The existing native adapter binds the captured source, face map, revision, study
and fingerprint. It establishes a literal strictly convex counterclockwise XY
polygon and a positive Z extrusion. The sweep checker recomputes the original
reference certificate, then checks the Cartesian product layout, every source
side identity and strict convexity with exact integer arithmetic. The bottom has
z=0; the top has identical XY coordinates and one positive constant height H.

Triangulate the convex polygon by `[0,i,i+1]`, i=1 through n-2. Convexity gives a
complete nonoverlapping fan. In each triangle split the barycentric regions by
which of its three coordinates is maximal. These three closed convex quads cover
the triangle with disjoint interiors; ties identify their common interfaces.
Extrusion makes three convex median prisms, each topologically a Hex cell.

For the canonical triangle with vertices 0,e1,e2, the quad at vertex 0 has controls
`0; e1/2; (e1+e2)/3; e2/2`. Its bilinear map is

```
h(u,v) = (u*(1/2-v/6), v*(1/2-u/6)).
```

Its derivative has nonpositive off-diagonal entries. Each row's diagonal minus
the sum of absolute off-diagonals is at least 1/6 on the closed unit square.
Integrating along a parameter segment retains the signs and dominance, so
`||h(x)-h(y)||inf >= ||x-y||inf/6`. Hence the map is injective and its inverse is
6-Lipschitz on its image. Its determinant is `1/4-(u+v)/12 >= 1/12`, with integral
1/6. Its nonnegative shape functions place its image in the convex median quad,
whose area is 1/6. Injectivity, the nonsingular interior map and change of variables
give equal image area. A missing point in that full-dimensional convex quad would
leave a relatively open subset of positive area, contradicting equality. Thus
the map covers the entire median region, including its boundary by compactness.

The extruded canonical map is `(h1(u,v),h2(u,v),w)`. It has positive determinant
and inverse Lipschitz bound 6 in the infinity norm. For every triangle corner use
the cyclic positive order `(a,b,c)` and physical affine matrix with columns
`b-a`, `c-a`, `(0,0,H)`. Exact positive determinant is required. Consequently
the inverse physical map is bounded by `6*||A^-1||inf`.

Use d=2^level subdivisions of each parameter direction. Each leaf's reference
map is the restriction of the original map to a rectangular parameter box. Store
its exact source-node interpolation weights with common denominator `6*d^3`:
original quad controls are vertex, edge mean and triangle mean; top controls
are their translated source counterparts. Adjacent triangle medians and fan
edges have matching bilinear restrictions under square symmetries. Uniform grids
and identical sparse source weights therefore identify every shared node exactly.
No floating-point coordinate welding establishes conformity.

The checker validates every expected base triangle/corner, grid origin, cell node
weight, unique source key, complete node use and native exterior-face lineage.
It also checks combinatorial manifold/conformity conditions and refuses exact
coincident extra nodes. Native top and bottom are all cells at their terminal Z
parameter planes. A lateral native face occurs only on a source polygon edge;
fan diagonals and median interfaces are internal. Native face and region records
use these derived exterior quads, not old cone cells or display tessellation.

Interpret retained binary64 nodes as exact dyadic rationals. Compute their offsets
delta from the exact source-weighted reference positions. On each leaf define L
as the maximum output-row sum, over three parameter axes, of the maximum absolute
offset difference on that axis's four parallel edges. A partial derivative of
the trilinear offset is a convex combination of those edge differences. In the
original parameter coordinates the derivative bound is d*L. Segment subdivision
through the rectangular grid gives a global bound on the original parameter cube.
This avoids assuming refined physical leaves themselves are convex.

For each original convex median prism the physical displacement E has bound
`q_cell = 6*d*max_leaf L*||A^-1||inf`. Compute the inverse norm exactly with the
adjugate and positive determinant. Shared-face restrictions agree, so E is
continuous. The complete original convex prism partition lets one split any
segment in the convex source prism and add the bounds. Thus q=max(q_cell) is a
global displacement Lipschitz bound. If q<1, the actual map F(x)=x+E(x) satisfies

```
(1-q)||x-y||inf <= ||F(x)-F(y)||inf <= (1+q)||x-y||inf.
```

This establishes a homeomorphism onto the actual complete closed mesh and
excludes extra cell contacts or overlap. The derivative of the homotopy from
reference to actual has relative perturbation norm below one on each leaf, so
its positive reference orientation persists. The implementation requires q<=1/2,
using exact integer-lattice arithmetic. Per-leaf rounding cannot be excused by
an approximate or sampled Jacobian.

Every point's offset is a convex combination of its leaf corner offsets. Maximum
nodal squared Euclidean error therefore bounds the entire matching-parameter
volume displacement and the two directed source/mesh distances. The checker
requires this bound <= `(1/4000000 m)^2`, separately from injectivity.

The current explicit method supports levels 0 through 5, at most 120000 cells
and 135000 nodes. Resource excess is refused. These limits are not a guarantee
that every supported source converges before the cap. Existing cone method
versions keep their own behavior and encoding. No property here qualifies
nonconvex polygons, holes, curved features or other source codecs; universal
adapter scope requires separate qualified implementations for those domains.
