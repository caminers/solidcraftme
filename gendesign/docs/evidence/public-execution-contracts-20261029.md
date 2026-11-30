# Shared numerical execution contracts, 2026-10-29

The execution plan, supervision receipt, version-2 case wrapper and resource
limits now live in `gendesign-contracts`. The numerical service uses the shared
binding checks; its existing public limits import remains available. This removes
private service-format knowledge from the future portable exporter.

The shared checks bind exact canonical artifacts to request, run, generation,
work order and case. They require a successful exit with matching worker digest,
ordered finite resource caps, and a process sample within the recorded execution
interval. Nullable soft/hard limit fields are required explicitly. Local sealed
image observations remain unauthenticated.

[Recorded validation](../../outputs/stage2-public-execution-contracts-20261029/receipt.json)
includes five new contract tests, all 196 default and 207 exact-feature workspace
tests, warnings-denied Clippy, three-crate wasm compilation, formatting, five
schemas with 57 refusal controls and a separate public-API compatibility probe.
The probe reads four retained completed runs (six cases) from the earlier real
supervisor exercise. Every execution plan, supervision receipt and case wrapper
round-trips to the original exact bytes/digests; binding succeeds without running
a service or worker. It does not rerun numerical verification. The extracted small
orthotropic record fixture is committed with its provenance.

This is a shared-contract and consistency increment. Portable bundle construction,
remote export and offline numerical inspection remain next. Engineering admission,
geometry/boundary/material qualification, new-runtime numerical qualification and
fresh full host/build/UI/distribution evidence remain outstanding. No Stage 2
gate is closed. Earlier complete host and supervisor results retain their frozen
source scope; current canonical edits do not inherit those full runtime proofs.
