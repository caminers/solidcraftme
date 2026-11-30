# Analysis input binding, 2026-10-29

Before scheduling a versioned request, verify the exact supplied mathematical
input and material-profile bytes against their descriptors: role, media type,
nonzero bounded length and SHA-256. Reject duplicate keys recursively, including
generic material-card metadata, trailing data and unknown typed fields. Input
bytes use the existing `HexStudy` schema; profile bytes use `AnalysisProfile`.

Bind the request to the captured immutable revision using the contract checker.
Require the typed mesh SHA-256 to equal the request mesh identity, using the
existing research convention `sha256(serde_json::to_vec(HexMesh))`. Require the
solver-case names and order to equal the explicit request mappings. Bind the
profile's exact canonical material card to the captured card, process digest to
the frozen process and material axes to the request. Assess that card using the
existing constitutive parser and require every input tensor parameter and axis
to equal the assessed tensor; numerical equivalence alone does not bind inputs.
Reject recorded process/envelope mismatches. Unknown physical provenance remains
unknown; no reference digest or reviewer string authenticates calibration.

Run the existing bounded block-study numerical input checks without solving:
element limits, sampled Jacobians, combinatorial topology, finite indexed loads,
constraints, rigid-mode restraint, force accumulation and constitutive validity.
These checks do not qualify global injectivity, CAD correspondence or captured
load/support transfer. Do not label a passing binding report as admission.

Expose this same implementation in a bounded offline CLI command and a read-only
service operation. The service obtains the revision through project-scoped storage
and verifies captured source artifacts before binding caller-supplied input/profile
bytes. It does not create a job or write admitted state. This operation is a
pre-scheduling seam for the required production path, not its replacement.

Verify correct isotropic and orthotropic bindings; stale hashes/lengths; coherent
rehashed mesh, case and tensor substitution; profile/card/process/axis substitution;
duplicate generic metadata; malformed numerical input; invalid material tensors;
and project isolation. Exercise a retained native synthetic export through the
CLI and live service. Production evidence validation, scheduling, physical
applicability and integrated native qualification remain required separately.
