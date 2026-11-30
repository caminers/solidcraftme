# Versioned analysis request, run and result contracts

Implementation specification, 2026-10-29. This adds the contract layer needed by
the selected Rust Hex8 production path; it does not approve a material, geometry
or result, or replace the remaining Stage 2 requirements.

Requests bind canonical immutable revision bytes, project/study/revision IDs,
the frozen process, explicit material axes, the mathematical input and material
profile artifacts, common mesh identity and ordered analysis cases. Each analysis case explicitly pairs
one captured load case with one captured support case; these must resolve to the
appropriate captured region roles and force/constraint masks. Captured boundary
entries are not themselves independent solver cases. Purpose
is explicit: numerical verification or engineering prediction. No input field may
assert admission. Numerical-verification requests may omit geometry/material/boundary evidence.
Engineering-prediction requests require all three references and known rate and
humidity. These are pending inputs, not trusted qualification merely because
their shape is valid.

Operating conditions carry a version, Kelvin temperature, duration in seconds,
engineering strain rate per second and relative humidity fraction. Rate and humidity
must be explicitly supplied as numbers or null; omission cannot silently supply a
value. Reject nonfinite/negative values, humidity outside [0,1], nonpositive Kelvin,
unsupported versions, unknown fields, invalid IDs/digests, improper frames, duplicate
analysis cases or substituted captured-case mappings, wrong artifact roles/media/size and changed revision/process
or captured temperature/duration. Use the existing 1e-10 material-frame tolerance.

A separate declared-envelope screen compares all four condition axes. Unknown
conditions or bounds stay unknown, any outside axis takes precedence, endpoints
are inclusive, and within-declared-conditions is not calibration or admission.
Reject inverted/nonfinite or physically invalid bounds; do not infer ranges from
recorded minima/maxima or from a material/brand label.

Run records bind request identity, project/study/run IDs and positive generation.
Within a generation allow queued -> running/cancelled/failed and running ->
completed/cancelled/failed. Completed is immutable. Retry from failed/cancelled
requires exactly the next generation and queued state; reject generation skipping,
stale generations, changed request/run identity and reversed timestamps. Exact
idempotent repeats are allowed. Running/completed records reference execution
evidence, completed records reference result evidence, and failures carry explicit
bounded codes/details. References do not authenticate execution by themselves.

Result evidence binds the request, execution record, run/generation and every
ordered case. Each case references displacement/strain/stress manifests and a
numerical receipt on the same request mesh. Check descriptor lengths/hashes and
the completed run's exact canonical evidence digest. Avoid a request/run/evidence
hash cycle: evidence identifies the run by ID/generation, and the completed run
references evidence bytes. Byte/semantic field verification and physical
qualification remain service/importer responsibilities, not boolean input claims.

Expose JSON schemas and a bounded offline CLI validator that checks a request
against actual supplied revision bytes. Tests must exercise valid structures,
explicit null/missing distinctions, malicious admission flags, nonfinite/range and
frame controls, cross-revision/process/case substitutions, condition precedence,
generation/terminal fencing and completed-evidence substitution. These are contract
checks; production scheduler/admission integration and a qualified real reference
workflow remain outstanding until separately implemented and verified.

## Shared numerical execution records (2026-10-29)

`gendesign_contracts::analysis_execution` exposes `AnalysisLimits`,
`ExecutionRecord` (schema 1), `SupervisionReceipt` (schema 1) and `SupervisedCase`
(schema 2). These are the same serialized records used by the versioned numerical
service. `resource_observation` exposes the shared strict limit observation and
Linux limits-text parser; it performs no system calls. The service retains its
public `AnalysisLimits` re-export for callers.

Consumers must read referenced bytes using `analysis_contract::parse_artifact`,
validate the request and immutable run/evidence graph, then call
`ExecutionRecord::bind_run`, `SupervisionReceipt::bind_execution` and
`SupervisedCase::bind_case`. These check exact canonical execution/wrapper
identities, request/work-order/run/generation/case bindings, local sealed-image
observation shape, successful exit, resource caps and the sample interval. Both
nullable limit members must be present; finite soft limits must not exceed hard
limits. A schema-valid object alone is insufficient.

Four generated schemas are committed under `schemas/analysis/v1`: limits,
execution record, supervision receipt and limit observation. The fifth schema,
for the version-2 case wrapper, is under `schemas/analysis/v2`.

These checks establish record consistency. They do not authenticate a portable
bundle, observe a historical process again, verify source/dynamic libraries,
rerun field numerics or admit engineering prediction. Numerical receipts and field
bytes still require the independent verifier. The portable versioned bundle,
remote export and offline inspection are not yet implemented.
