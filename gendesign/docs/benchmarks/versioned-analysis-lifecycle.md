# Versioned analysis lifecycle, 2026-10-29

Persist the selected solver's versioned requests, exact input/profile bytes and run
records independently of the legacy experimental wire format. Reuse the existing
immutable blob store and SQLite transactions. Do not relabel a research result as
qualified engineering evidence.

Registration is a development lifecycle seam, not execution availability. Validate
the captured revision and actual input/profile binding before writing anything.
Accept numerical-verification purpose; refuse engineering-prediction registration
until service-side geometry/boundary/material admission is implemented. An evidence
descriptor or caller label cannot authorize that purpose. Expose this limitation
in capabilities and registration/status responses. No scheduler is claimed by
request/run persistence alone.

Use the request UUID as a project-scoped idempotency key. An exact repeat resolves
to the same run; changed canonical request under that key is a conflict. Retain
the canonical request and the original exact input/profile bytes by digest and
project reference. Store the initial queued run at generation 1. A run's project,
study, request identity and ID remain fixed.

Retain an immutable sequence of complete canonical run records plus a latest-record
projection. Check the complete retained chain and blob identities on read, including
schema, request/input/profile relationships, record digest/length, contiguous
sequence and contract-valid successors. Do not trust a valid-looking latest record
if earlier history is corrupt. Bound registration count and per-run history before
publishing additional blobs. SQLite triggers prevent ordinary update/delete of
registered requests and history; this is local integrity, not authentication.

All state changes use an immediate transaction and compare the latest digest and
expected generation. Queued/running may cancel; stale callers cannot affect a
newer generation. A cancelled/failed run retries into queued at exactly generation
+ 1. Keep terminal records immutable, allow exact idempotent record repeats and
reject skipped generations, reversed timestamps and identity changes. Only
service-internal worker code may start/fail a run; no wire operation accepts an
arbitrary run state or completion record. Completed publication requires separately
implemented result/evidence verification and is not enabled by this seam.

Recovery records a failed state for running attempts, preserving their generation
and history; queued/cancelled/failed/completed records stay unchanged. Retry then
uses the next generation. Exercise real reopen/recovery, repeated registration,
conflicts, cancellation/retry fencing, concurrent transitions, project isolation,
corrupted history/artifacts and write-refusal triggers. Run the new wire operations
against an actual socket before claiming protocol integration.
