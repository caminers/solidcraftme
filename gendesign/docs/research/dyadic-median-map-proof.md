# Uniform refinement of the exact median reference

This extends the [original median-map argument](median-global-map-proof.md)
for the uniform cube-grid construction in
[`dyadic_hex.rs`](../../crates/analysis/src/dyadic_hex.rs). It is a sufficient
exact-arithmetic certificate and written mathematical argument, not a formal
proof-assistant result or engineering admission.

Keep all hypotheses and checks of the original argument: the convex native
reference, complete geometric boundary complex, tetrahedral cones, four convex
median regions per tetrahedron, their matching face parameterizations, and the
canonical inverse bound 12. The original reference map on a median region is
`R(u) = b + A h(u)`. Divide each axis of its parameter cube into `d = 2^level`
equal intervals. A leaf map is the restriction of R to one such box, expressed
in the standard unit-cube coordinates. A restriction of a trilinear polynomial
is trilinear, so its eight corner values determine the complete leaf map.

The checker requires every box exactly once, every corner's exact sparse
base-node interpolation weights with common denominator d^3, and complete
exterior-face lineage. Neighboring original median faces have parameterizations
related by square symmetries. Their uniform grids therefore coincide. Identical
sparse weights give one shared actual node; no floating-point coordinate welding
supplies continuity. Cell/node counts and complete node use are checked as well.

Let X be the continuous piecewise trilinear actual map, with the retained
binary64 controls interpreted as exact dyadic rationals. Set D = X - R on the
original parameter cube. At each leaf corner compute delta against the exact
native reference, including the original median means and refined interpolation.
For a leaf define

```
L_leaf = max over output rows r:
           sum over parameter axes j:
             max over four parallel leaf edges (lo,hi):
               abs(delta[hi,r] - delta[lo,r]).
```

Each derivative in the leaf's unit coordinates is a convex combination of
these edge differences. In the original cube coordinates its bound is multiplied
by d. Thus D is `d * max_leaf L_leaf` Lipschitz in the infinity norm on the whole
original cube: split any parameter segment at its intersections with the finite
rectangular grid and add the leaf bounds. Segments on grid boundaries follow by
continuity. This step uses convex parameter boxes, **not** convexity of their
physical images. Refined physical reference leaves need not be convex.

The original inverse bound gives, on the complete original convex median region,

```
Lip(D composed with R^-1) <= 12 * d * max_leaf L_leaf * ||A^-1||inf.
```

Compute this bound independently for each original median region and take q as
their maximum. Shared-face restrictions agree exactly. The original convex
partition and straight-segment argument then give a global q-Lipschitz E on the
native polyhedron. For `F(x) = x + E(x)` and q < 1,

```
(1-q) ||x-y||inf <= ||F(x)-F(y)||inf <= (1+q) ||x-y||inf.
```

This proves injectivity on the complete closed volume and excludes extra cell
contacts. On each leaf the homotopy `R + t D`, 0 <= t <= 1, has nonsingular
derivative: the relative perturbation has infinity norm at most q < 1. Its
determinant therefore retains the positive reference orientation. Shared nodes
and faces retain their exact topological identities throughout.

The implementation requires q <= 1/2 using integer-lattice arithmetic; neither
sampled derivatives nor floating-point inverse estimates establish acceptance.
The common lattice includes the reference mean denominator and d^3. The separate
Python checker computes a more conservative sufficient bound
`72 * d * max_node ||delta||inf * max_original_cell ||A^-1||inf`, using edge
differences <= twice the maximum offset. It also checks every grid cell against
an independently implemented uniform subdivider.

At every parameter point the displacement from reference is a convex combination
of the corresponding leaf's corner offsets. Its Euclidean norm is bounded by
the maximum nodal Euclidean offset. The exact maximum squared nodal offset
therefore supplies a separate whole-volume geometric error bound; injectivity
alone would not bound translation or source distance. Native preparation
requires its square to be at most `(1/4000000 m)^2`.

The current implementation supports explicit levels 1 through 3, at most 120000
cells and 135000 nodes. Unsupported or excessive requests are refused. Level 0
retains the original version 1 encoding. This proof concerns geometry only;
solution refinement, independent field accuracy, physical calibration, broader
CAD domains and all other Stage 2 requirements remain separate.
