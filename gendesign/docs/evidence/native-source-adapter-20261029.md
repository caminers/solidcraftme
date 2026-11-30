# Source-derived native polygon-prism geometry

[The Rust native adapter](../../crates/analysis/src/native_prism.rs) now derives
scientific reference geometry, a median-Hex mesh and exact named regions directly
from bound native source features. Four independently captured models pass
the [retained receipt](../../outputs/stage2-native-source-adapter-20261029/receipt.json)
and [producer/reference replay](../../outputs/stage2-native-source-adapter-20261029/replay.json).
This advances native source/region qualification; the versioned worker/service
does not invoke the adapter yet, and Stage2 remains incomplete.

## Authority and supported semantics

The scientific input is the immutable `source_cad` artifact, interpreted under
the checked host pin and format42 feature semantics. The adapter verifies source
and face-map descriptors, original byte hashes/lengths, canonical study equality,
revision units/scale and the host's geometry fingerprint. Fingerprinting uses the
same canonical JSON rule as the host, removing study and saved-analysis annotations.
JSON is bounded and duplicate-free; unknown document/feature geometry fields
are refused. The existing duplicate-free parser is exposed for reuse without
changing its parsing behavior.

The supported feature route is one fully fixed XY line polygon, three through
64 edges, followed by one positive literal-mm new-body extrusion with explicit
total-distance semantics. Document parameters, sketch constraints, unfixed points,
other planes/profiles/operations, additional features/transforms, taper and
expressions are refused. Exact binary64 native coordinates and the literal
distance are interpreted as rationals, then converted exactly from mm to SI.
All polygon sides must satisfy strict exact convexity; no repair, welding or
silently changed source is used. A new adapter is required for other native
geometry; the platform's universal input/adapter scope is unchanged.

[Eight retained host semantic source files](../../outputs/stage2-native-source-adapter-20261029/host-semantics.json)
match the preceding frozen clean-host source. Review covers fixed point constants,
literal length evaluation in mm, extrusion direction/extent, native cap and
curve-derived side naming, and fingerprinting. Heights inside the host's cap
naming tolerance are refused because they cannot supply a distinct native top
name. This is checked interpretation and content binding, not authentication of
who created the captured source.

Captured display3MF remains an original revision artifact. It is **not** used to
define this adapter's scientific volume or mesh. No display-tessellation
correspondence is claimed by this producer. The separate tessellation-derived
reference investigation remains a different checkpoint. The native source
route supplies its own exact face polygons and their triangulations.

## Geometry and named regions

The adapter constructs the source's exact bottom/top/side polygons, checks all
face-map names, bodies, indices, object IDs and exactness, and independently
checks reported area consistency against exact source area vectors. The
relative area-summary tolerance is1e-12; it does not replace physical load
integration. Every native face must be present exactly once.

It generates a convex cone reference from those exact polygons and their common
interior mean, constructs the actual binary64 median mesh, and calls the
[Rust global-map checker](rust-global-median-20261029.md). That checker recomputes
complete hull/face coverage, exact contacts, ancestry and the global rounding
bound. It now also reports the exact maximum squared Euclidean node error.
Matching trilinear weights bound every reference/actual cell point by that node
bound; the established global map and matching exterior restrictions give both
directed whole-boundary distance bounds. The adapter requires distance at most
`1/4000000 m`. The reference itself matches the interpreted native source exactly.

Every captured named region resolves to one exact source face and all its
descendant exterior quads/nodes. Unknown names/bodies and duplicate whole-face
region footprints are refused. Adjacent faces may share their boundary nodes;
that is not treated as an overlapping face interior. Region output is bound to
the original revision, source and face map. No point-load or support DOF
interpretation is added by this geometric region resolver.

| Native capture | New Hex8 cells | Faces | Resolved regions | Relative actual volume error |
|---|---:|---:|---:|---:|
| Triangle prism | 32 | 5 | 2 | 3.978e-17 |
| Pentagon prism | 64 | 7 | 2 | 3.293e-17 |
| Octagon prism | 112 | 10 | 2 | 1.189e-16 |
| Skewed pentagon prism | 64 | 7 | 2 | 5.584e-17 |

These272 cells use triangulations generated directly from the native polygons.
They differ from the preceding352-cell tessellation-correspondence meshes.
Earlier field and physical patch-transfer results do not qualify these new
discretizations automatically.

## Independent checks and remaining integration

[The driver](../../outputs/stage2-native-source-adapter-20261029/run.py)
independently reconstructs native faces from captured source, proves exact
reference coverage, compares every Rust cell bound with the separate rational
implementation, recomputes exact actual node error and integrated volumes, and
checks region node sets against exact native supporting planes. Actual volume
errors pass the declared1e-9 relative limit. All272 cells pass.

Twenty-one refusal/no-clobber controls pass, including the concave native
capture, unsupported feature semantics, ambiguous cap names, invalid face maps,
overlapping/unresolved regions, fingerprint/host/unit/scale mismatch and existing
output preservation. Semantic controls deliberately update artifact hashes and
the canonical fingerprint, so an old digest mismatch cannot masquerade as
semantic refusal. Four new unit tests cover source-bound generation and strict
semantic, identity, duplicate-JSON and numeric refusals. The canonical helper is
only used to prepare validly rebound refusal fixtures, not to grant admission.

All207 default and233 exact-feature workspace tests pass, as do warnings-denied
all-target Clippy, formatting and three-library exact-feature wasm compilation.
The188-file source snapshot matches before/after checks. No dependency or lockfile
changes. Retained producer replay emits four byte-identical outputs, reruns20
refusals and verifies the no-clobber hash. Independent arithmetic is recomputed
in Python; replaying the same Rust executable is a reproducibility check, not a
second implementation. No hermetic fresh-build or authenticated execution claim
is added by this checkpoint.

The adapter has an explicit eight-MiB source and one-MiB face-map limit, bounded
numeric coordinates/exponents and polygon size, plus the construction/global
checker's arithmetic and work caps. Scientific conversion rounding is measured
and refused if it exceeds the declared bound. Work/precision exhaustion is an
error. These caps do not establish fixed-geometry refinement adequacy.

Next, call this producer from strict native preparation and worker/service
admission, bind the generated mesh and region-derived loads/supports to the
immutable request, run mounting-interface and refinement checks, then exercise
the full native engineering lifecycle. Material/process applicability, actual
raw physical data and remaining dependency/distribution requirements remain
open. All analysis-admission flags stay false until the full gate is proved.

A subsequent [native versioned-worker checkpoint](native-versioned-worker-20261029.md)
now invokes this adapter for source-bound numerical requests, derives physical
load/support evidence and exercises actual service/worker/export/offline lifecycles.
This dated source-adapter checkpoint and its188-file identity remain preserved;
refinement, mounted-field accuracy and full engineering qualification stay open.
