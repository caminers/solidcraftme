# Versioned numerical supervisor, 2026-10-29

Explicitly configure a trusted worker and launcher to enable the versioned
numerical-verification queue. Registration alone remains non-executing. Keep
engineering-purpose admission refused. Reuse the existing sealed-ELF preparation,
process-group reaping and bounded stderr drain; do not weaken the legacy path.

Atomically claim one queued generation by storing a canonical work order and
planned execution record and appending running state. Store private per-generation
inputs before launching the sealed worker through the sealed launcher. Do not pass
the catalog to the worker. The worker is trusted; this is not a filesystem
sandbox. Apply inherited per-process address-space/CPU and per-file limits,
and check the wall deadline around worker execution and verification.

Use an explicit startup handshake in the versioned worker. Before releasing it to
parse/solve, verify the actual `/proc` executable digest and inherited resource
limits. Keep both sealed images alive through reap. A handshake timeout, wrong
image or missing/insufficient limit observation fails the attempt. These local
observations do not authenticate source or establish aggregate quotas/sandboxing.

Cancellation or changed generation/state must kill and reap the direct worker's
process group. Service/thread death uses the existing parent-death guard. Errors,
timeouts and orderly scheduler stop append failure only if the claimed running
record is still current; cancellation/recovery/newer generations win. Recovery
marks interrupted running attempts failed without changing their generation;
explicit retry advances exactly once.

After successful reap, independently verify/snapshot all output. Retain a strict
supervision receipt linking work order, execution plan, observed image, observed
limits, successful exit and exact output manifest. Wrap each original numerical
receipt with this supervision identity using a strict version-2 case receipt.
Construct canonical result evidence, validate every referenced artifact/field
chunk and publish its project references plus completed run record in one immediate
transaction guarded by the exact running head. No wire operation accepts arbitrary
completion. Read/export must refuse corrupt completed evidence or historical data.

The queue projection is rebuildable from immutable run history and never overrides
it. Verify real socket registration, sealed execution, ordered fields, immutable
completion across reopen, cancel/retry, crash recovery, stale publication refusal,
corruption, wrong worker/exit/timeout and source-replacement behavior. Keep the
engineering, host UI/export and final runtime qualification gates open until their
full requirements are separately proven.
