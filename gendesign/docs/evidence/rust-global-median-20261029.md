# Rust reference-partition and global-map checker

The new [Rust component](../../crates/analysis/src/global_median.rs) recomputes
the convex reference partition and global median-Hex rounding bound. The
[retained receipt](../../outputs/stage2-rust-global-median-20261029/receipt.json)
passes all four native meshes: every one of the352 per-cell rational bounds
equals the independently coded Python result exactly. This supplies executable
Rust geometric conditions for future admission; the versioned worker/service
does not call this component yet, and no complete Stage2 gate is newly closed.

The input `ReferenceCone` has a strict schema version, rational SI coordinates,
positive tetrahedral connectivity and an explicit common interior vertex.
The checker does not accept a caller's qualification flag. It:

- Parses reduced rational coordinates and actual dyadic binary64 node values
  onto one exact integer lattice. Multiplication by12 makes the required
  vertex-subset means integral; no new rational-arithmetic dependency is added.
- Checks positive tetrahedra, strict center inclusion, supporting halfspaces,
  unique/used vertices, duplicate tetrahedra and closed oriented surface edges.
- Checks every distinct boundary-triangle pair, including shared contacts,
  with exact convex-hull supporting-plane certificates. Inconclusive contacts
  are refused. The existing bilinear-quad separation kernel is generalized to
  triangles while retaining its quad behavior and shared-edge restrictions.
- Enumerates all supporting planes from boundary vertex triples, computes every
  exact projected convex-hull facet polygon, and requires matching supplied
  facets and complete nonoverlapping triangle area. Thus native face-coverage
  claims or summed volume are not accepted as substitutes for reference coverage.
- Reconstructs every median subset/cell order, checks exact affine inverse
  identities and shared bilinear parameterizations, and computes each actual
  rounding bound. It requires the documented global displacement Lipschitz
  constant to be at most1/2.

The [written global-map proof](../research/median-global-map-proof.md) supplies
the canonical inverse bound12 and explains how convex reference coverage,
matching restrictions and the small-rounding bound imply injectivity on the
entire closed volume. The Rust reference checker establishes the convex cone
domain itself; it does not establish that this domain is the authoritative
captured native model. Absolute source/geometry error remains separate.

| Native reference | Actual Hex8 cells | Convex hull facets | Maximum bound |
|---|---:|---:|---:|
| Triangle prism | 32 | 5 | 1.603e-14 |
| Pentagon prism | 80 | 7 | 1.832e-13 |
| Octagon prism | 176 | 10 | 4.376e-14 |
| Skewed pentagon prism | 64 | 7 | 1.994e-14 |

The [bounded example](../../crates/analysis/examples/global_median_probe.rs)
reconstructs the actual median mesh and invokes the checker. Its output binds
the original input bytes, canonical parsed reference and actual mesh by digest.
It refuses existing output paths. The driver verifies actual mesh equality with
the preceding construction, exact equality of all cell bounds, expected facet
counts and false native-authority/analysis-admission flags.

Eight CLI controls pass: unknown reference field, wrong schema, zero denominator,
unreduced rational, parent identity mismatch, invalid interior-node index,
unsupported cone center and existing-output preservation. Five new unit tests
cover complete/sheared/translated partitions, missing/duplicate parent faces,
excessive deformation, wrong ancestry, malformed rationals, precision exhaustion,
schema and nonfinite input. All207 default and229 exact-feature workspace tests
pass, including the existing quad/contact tests. Warnings-denied all-target
Clippy, formatting, the release example build and three-library exact-feature
wasm checks pass. Initial type-inference and Clippy range-loop failures were
corrected; the first Clippy log remains retained.

[Replay](../../outputs/stage2-rust-global-median-20261029/replay.json) verifies
the182-file before/after source snapshots, retained logs/inputs/outputs and all
352 reference bounds. Reexecuting the retained Rust binary produces four
byte-identical outputs. That replay uses the same executable; independent
arithmetic comparison comes from the separate Python implementation. No clean
environment rebuild or authenticated worker-execution claim is made here.

The fixed caps are20,000 nodes,2,500 reference tetrahedra,10,000 Hex cells,
80 decimal digits per rational integer, a2,048-bit joint denominator before
the factor12, actual exponent span256,1,000,000 hull triples,40,000,000 hull
halfspace dot products,1,000,000 reference pairs and40,000,000 pair-axis tests.
Coordinates must be finite and within1,000,000 metres. Limits and exhausted
work are refused. These resource caps do not establish engineering refinement
adequacy. Only the declared convex cone/median construction is covered; other
geometry requires its own qualified adapter, preserving the universal platform
scope.

No dependency, lockfile, canonical host overlay or service contract changed.
Earlier clean builds and native lifecycle evidence apply to their older frozen
source. The remaining implementation is to bind verified native source, complete
geometry-error and region identities to this checker in strict runtime admission,
then exercise mounting-interface solves, fixed-geometry refinement and the full
native engineering lifecycle. Physical calibration/applicability and remaining
dependency/distribution requirements remain open.

A subsequent [native-source adapter](native-source-adapter-20261029.md) now
derives its reference and exact named regions from bound literal native features,
and invokes this checker with a measured absolute source/mesh bound. It produces
different272-cell meshes; this352-cell checkpoint and its earlier source identity
remain preserved. Worker/service admission and the full engineering workflow are
still open.
