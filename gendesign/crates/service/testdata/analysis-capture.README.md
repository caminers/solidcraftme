# Synthetic native capture for versioned lifecycle tests

`analysis-capture.json` is a portable `Capture` wire object, not physical
measurements or qualified geometry evidence. On 2026-11-29 the preserved prior
fixture was reopened and freshly captured by host
`bf6c37a1f19a3693b95d8cd786ded352cff644b7`, writing `solidcraft/76` source and new
surface/map bytes. The original study and material card were retained. The replay
source and log are in `.work/port-audit-20261129/recapture_analysis_fixture.rs` and
`outputs/upstream-sync/port-20261129/validation/synthetic-recapture.log`; its output is
`outputs/upstream-sync/port-20261129/analysis-capture.json`. The previous fixture
is preserved under `.work/port-audit-20261129/previous-workspace/`.

This replay updates synthetic test data for the current host. It does not move
`SUPPORTED_HOST_COMMIT` or qualify the newer native geometry codec. Retained
analysis evidence under `outputs/` was not rewritten.

Lifecycle unit tests use a separate one-cell cube with the same explicit material
card. They deliberately do not assert its correspondence to the captured CAD;
all registrations are numerical verification, execution unavailable, and admission
false. Native-sized registration is exercised separately through the live socket.
