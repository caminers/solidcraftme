# Global median-Hex map from an exact convex reference

This is an original sufficient argument for the bounded median construction,
with exact arithmetic certificates in the
[research checker](../../outputs/stage2-native-global-map-20261029/check.py).
It is not a formal proof-assistant result or a product admission implementation.
It proves global injectivity of the actual trilinear maps when **all** the
hypotheses below pass. Local positive Jacobians or exterior pair checks alone
are not used as a global inference.

## 1. Exact reference partition

Let the native reference be a compact convex polyhedron with nonempty interior.
Require complete outward boundary triangles forming a geometric simplicial
complex: two distinct triangles intersect only in their common indexed edge,
common indexed vertex or the empty set. Exact native face containment, oriented
coverage and combinatorial manifold checks are prerequisites; zero-area overlap
alone would not establish the geometric complex.

Choose one point strictly inside every supporting face plane. Cone the boundary
triangles to this point. Every ray from it meets the convex boundary in exactly
one point. Thus the closed cones cover the polyhedron and intersect only in
their expected faces, edges and vertices. This proves the tetrahedral partition,
rather than inferring it from summed volume. Exact total volume is an additional
cross-check.

In a positive reference tetrahedron use barycentric coordinates lambda0 through
lambda3. Split it into the four closed convex regions Pi on which lambdai is a
maximum. Their interiors are disjoint; ties give their common interfaces. The
four regions cover the tetrahedron. Each has one fourth of its volume, because
permuting barycentric vertices is an affine volume-preserving permutation of the
tetrahedron and exchanges the regions. Tie planes have zero volume.

## 2. The canonical map covers one complete median region

Use vertices 0,e1,e2,e3 and the standard unit-cube Hex order. The eight controls
for P0 are means of vertex subsets

`0; 01; 012; 02; 03; 013; 0123; 023`.

The trilinear map h has components

```
h1(u,v,w) = u * (1/2 - v/6 - w/6 + v*w/12)
h2(u,v,w) = v * (1/2 - u/6 - w/6 + u*w/12)
h3(u,v,w) = w * (1/2 - u/6 - v/6 + u*v/12).
```

Every control belongs to P0. The nonnegative unit-cube shape functions sum to
one, so h maps the entire cube into this convex region. Every Jacobian entry is
multi-affine. Checking its eight corners exactly establishes nonpositive
off-diagonal entries and, in every row, diagonal minus the sum of absolute
off-diagonals at least 1/12 throughout the cube.

For any u,v, integrate Dh along the parameter segment: h(u)-h(v)=M(u-v).
The average M retains these signs and the same strict row dominance. Choose an
index at which abs(u-v) is largest. That row gives

```
norm(h(u)-h(v), infinity) >= norm(u-v, infinity) / 12.
```

Thus h is injective on the **closed** cube, and its inverse on its image has
Lipschitz bound 12. The checker also verifies positive determinant Bernstein
coefficients (lower bound 1/108) and exact determinant integral 1/24. Injectivity
and the nonsingular Jacobian first give a diffeomorphism on the cube interior;
only then does the change-of-variables formula identify its image volume with
the integral. The polynomial images of the cube boundary have zero 3D volume.
These standard calculus steps are stated in the primary teaching references
[MIT, inverse mapping and triple-integral formula](https://math.mit.edu/~larsh/teaching/F2007/handouts/changeofvariables.pdf)
and [Toronto, n-dimensional change of variables](https://www.math.utoronto.ca/rjerrard/257/Week13.pdf).

P0 has volume 1/24. The compact image h(cube) is contained in P0 and has equal
volume. If a point of P0 were missing, its relatively open complement would
contain a positive-volume portion of this full-dimensional convex polytope,
contradicting equal volume. Hence h maps onto **all** P0. This establishes a
complete convex reference cell, not merely a positive local map with the right
volume.

Apply positive affine tetrahedron maps and the four positive vertex orders to
obtain the four median regions of each tetrahedron. Their faces are given by
equal maximal barycentric coordinates or a parent boundary plane. On a common
parent face the three surviving barycentric coordinates agree; median interface
regions therefore agree between neighboring tetrahedra. Vertex-subset means
give the same shared face/edge controls. The checker verifies the actual Hex
orders against these exact subset patterns, and shared quad cycles agree by a
square rotation/reversal. Restrictions are the same bilinear map after that
parameter change; shared edges and vertices agree as well.

## 3. Bound the actual rounding displacement

For each cell let R(u)=b+A*h(u) be its exact reference map, with A positive and
invertible. Let X(u) be the actual trilinear map whose controls are the retained
binary64 nodes interpreted as **exact dyadic rationals**. The actual map need
not preserve the planar reference faces. Set D(u)=X(u)-R(u), with nodal offsets
delta. Define the exact rational bound

```
L = max over output rows r of:
      sum over parameter axes j of:
        max over the four parallel cube edges (lo,hi):
          abs(delta[hi,r] - delta[lo,r]).
```

Each partial derivative of a trilinear D is a convex combination of those four
edge differences. Hence D is L-Lipschitz in the infinity norm on the cube. The
preceding inverse bound gives that E=D composed with R-inverse is Lipschitz on
the complete convex reference cell with bound

```
q_cell = 12 * L * norm(A-inverse, infinity).
```

No floating-point estimate or sampled derivative supplies this bound. The exact
inverse is checked by multiplication, and every node offset and edge difference
uses rational arithmetic. The checker refuses a policy constant below the proven
canonical inverse bound.

The matching reference/actual restrictions on every shared face imply E is
continuous across the complete reference partition. Take q=max(q_cell). For
any x,y in the native reference polyhedron, its convexity keeps their segment
inside the domain. The finitely many closed convex reference cells split that
segment into finitely many intervals; on each interval the local Lipschitz
bound applies. Adding the interval bounds, including segments lying on an
interface by continuity, gives

```
norm(E(x)-E(y), infinity) <= q * norm(x-y, infinity).
```

## 4. Global conclusion and limits

If q<1, the actual global map F(x)=x+E(x) satisfies

```
(1-q) * norm(x-y, infinity)
 <= norm(F(x)-F(y), infinity)
 <= (1+q) * norm(x-y, infinity).
```

It is therefore a homeomorphism onto its image with an explicit Lipschitz
inverse. Actual cell images meet exactly where their reference cells meet;
there are no additional interior or boundary contacts or interpenetrations.
This conclusion covers the entire closed volume, not only the exterior or
almost every point. Existing exact local Jacobian checks independently retain
the required positive element orientations.

This checker predeclares the stronger margin q<=1/2. It refuses inconclusive
reference triangle contact, wrong ancestry/parameter order, excessive rounding,
understated inverse constants or a policy allowing q>=1. A large uniform
translation can preserve injectivity; geometric fidelity must still be checked
separately against its declared absolute source/boundary error. Thin/ill-conditioned
reference cells amplify norm(A-inverse) and can fail this sufficient screen.

The proof requires a convex native reference and the exact median construction.
It does not extend automatically to concavities, cavities, curved CAD or other
meshing algorithms. It supplies a geometric certificate for the evaluated
artifacts; source authority, material applicability, physical transfer,
refinement, strict runtime admission and the full native workflow retain their
separate qualification requirements. Universal input/adapter scope is unchanged.
