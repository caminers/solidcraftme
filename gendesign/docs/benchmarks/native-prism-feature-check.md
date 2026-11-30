# Native prism feature and face check

Declared 2026-10-28 after inspecting the retained unit fixture, before implementing
or evaluating this checker. This is an exact predicate exercise, not a blinded
numerical experiment. It supplies an independently parsed native-feature link for
one explicit family; it does not replace the original general-geometry scope.

Accept only bounded, duplicate-free native JSON `solidcraft/42`, with millimetre
coordinates, no user parameters, exactly one unsuppressed XY origin-plane sketch
and one positive total-distance new-body extrusion. Require four unique straight,
nonconstruction edges forming the perimeter of one axis-aligned rectangle, no
additional curves/features/transforms, and no unsatisfied or unsupported constraints.
Only coincidence constraints already exactly satisfied by stored coordinates are
supported. Unused points must be the fixed origin coincident with a used corner.
All native coordinate/distance literals must be finite, bounded, exactly binary64
representable; reject unsupported grammar rather than guessing its semantics.

Independently derive the eight ideal prism vertices, the start/top rectangles and
four side rectangles from the source coordinates, extrusion distance, feature ID
and curve IDs. Face names follow the pinned host's documented persistent-name
roles: `F<id>:start`, `F<id>:top`, `F<id>:side:<curve>`. Compare to captured 3MF
coordinates and every face-map binding, by exact rational arithmetic, including
body/object identity, distinct face indices, triangle tags, complete rectangular
coverage, outward orientation and exact reported area. Do not trust an `exact`
boolean or a tessellation certification flag as proof. Verify every original blob
hash and byte count before parsing. Require a single untransformed direct mesh.

Require the actual worker mesh to pass the existing exact full Cartesian partition
check against that same source surface. Only then report zero ideal-declared-native
feature/surface/mesh deviation for this family and exact selected source face
correspondence. Preserve host-tessellation metadata unchanged. This is not a formal
proof of the CAD kernel, arbitrary feature semantics or authenticated source origin.
It does not admit engineering analysis or qualify a material/process profile.

Controls must refuse changed native distance, wrong sketch reference, extra feature,
unsupported constraints, moved/unsatisfied points, wrong face names/indices/body,
wrong source triangle tags, reversed triangles, duplicate JSON keys, nonfinite or
excessive numeric literals, missing/extra mesh cells and mismatched blob bytes.
Positive controls must include translated/scaled rectangles with independently
constructed surface/mesh data, not only the observed fixture. Record the source,
checker, persistent-name documentation/code identities and all limitations.

## Follow-up binding to retained boundary evidence

After the exact native/surface/mesh checks, reuse the independently retained
Cartesian boundary auditor without changing its complete quad-coverage, support-DOF
or 1e-11 N per-node force criteria. Bind each audit to the exact same frozen input,
source and mesh proof. Sum every stored nodal force and its cross-product moment
about the stored origin using rational arithmetic. Compare to the declared uniform
patch resultant and its ideal native rectangle centroid. Use the existing 1e-6
relative force/moment criterion, a nonzero resultant norm and the native prism's
bounding-box diagonal as moment scale; use squared rational inequalities rather
than introducing a new floating-point threshold. This is declared before computing
these joint boundary results. It verifies the named ideal source patches and frozen
arrays, not arbitrary CAD surfaces or physical calibration.
