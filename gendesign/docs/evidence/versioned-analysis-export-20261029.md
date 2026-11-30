# Versioned historical export and offline numerical inspection, 2026-10-29

The versioned numerical service now exposes a project-scoped completed-run export
descriptor. The shared artifact client produces exact historical bundles; the CLI
can verify them and inspect field samples with the service stopped. The
[bundle specification](../benchmarks/versioned-analysis-bundle.md) defines the
closure, strict schema, snapshot/verifier path, bounds and trust limitations.

[Recorded evidence](../../outputs/stage2-versioned-export-20261029/receipt.json)
retains the release CLI, source snapshot, test logs, real service/catalog copy,
bundles, driver, refusal controls and replay verifier. The default CLI SHA-256 is
`40f37dafeaacab358e1fe7ad1382df76a1b7badfe90299b7c7d847ea022f6a83`.
No new dependency was added.

The actual Unix-socket exercise uses a copy of the retained completed supervisor
catalog and original blobs. It exports the two rotated-orthotropic cases (40
unique blobs, three history records) and the 110,592-cell native synthetic case
(117 blobs, six records, generation 2), then stops the service and verifies both
bundles. Offline verification recomputes the numerical receipts against exact
captured inputs; it starts no solver worker. Direct samples cover all four field
quantities and the native last stress integration point, record 884735. They
report explicit units, conventions and mesh entities.

A later capture changes the study title and the embedded CAD study consistently;
a service restart and re-export preserve every historical manifest/blob byte.
Wrong-project and no-clobber requests fail. Corruption, extra files and an
out-of-range field record fail with the service stopped. Scratch directories are
removed after the successful exercise.

Seven new in-process tests cover history/reopen/export, project scope and absent
references, incomplete runs/descriptors, changed downloads, missing/extra/corrupt
and symlinked files, exact field interpretation and coherent rehashing. Both
altered stress and zeroed displacement pass the graph's hash/identity checks but
fail the recomputed numerical checks. A changed numerical receipt claim with a
fully coherent graph is also refused. Supervision in these unit fixtures is
explicitly synthetic; real child-process evidence belongs to the previous
[supervisor exercise](versioned-supervisor-20261029.md).

All 203 default and 214 exact-feature workspace tests, warnings-denied all-target
Clippy, contracts/analysis/artifacts wasm compilation, formatting and 36 generated
bundle-schema refusal controls pass. A separate binary64 decoder and Hex8
coordinate reconstruction match all five retained field samples. The earlier frozen worker/importer artifacts and
supervisor receipt remain unchanged.

Two earlier driver attempts are preserved. The first exhausted the nearly full
`/tmp` filesystem during native export and published no native bundle. The next
used workspace scratch successfully but the test's newer capture changed the
study without changing the embedded CAD study; capture correctly refused
`SOURCE_STUDY_MISMATCH`. The final run corrects the fixture and passes. These are
retained failures, not omitted successful-run claims.

This completes the numerical portable export/inspection increment. It does not
exercise a new child-worker solve, current-source desktop controls or full host
CI/build/distribution, authenticate source or a bundle, qualify geometry/boundary
transfer, or establish material applicability/physical calibration. Engineering
prediction admission stays unavailable. Stage 2 and the full S2-02/S2-06/S2-09
requirements remain open; the earlier numerical qualification criteria remain
scoped to their frozen artifacts.
