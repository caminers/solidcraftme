# Synthetic native capture for versioned lifecycle tests

`analysis-capture.json` is a portable `Capture` wire object, not physical
measurements or qualified geometry evidence. On 2026-11-30 the prior `/77`
fixture was reopened and freshly captured by host
`7591b9ff4822093d2040529072602266506ccfd0`, writing `solidcraft/77` source and fresh
surface/map bytes. The study and material card were retained. Both hosts write
`/77`, but the host migrations and geometry implementation changed; the fixture
was captured again rather than relabelled. Source SHA-256:
`a2c4390a2d6add5af20c249fa8d9e5075d81149f7317784896d456534ed438c8`.

The replay command is `experimental_capture --recapture-fixture INPUT OUTPUT`.
Input is preserved at `.work/reconcile-20261130/analysis-capture-before.json`;
actual replay output is `.work/reconcile-20261130/fixture-recapture/capture.json`.
The receipt is `outputs/upstream-sync/reconcile-20261130/fixture-recapture.json`.
The previous 2026-11-29 capture used host `6e3ea97fc74c3caf3219e1b2b412b94b98b40363`
and is documented in `outputs/upstream-sync/reconcile-20261129/fixture-recapture.json`.

This replay updates synthetic test data for the current host. It does not move
`SUPPORTED_HOST_COMMIT` or qualify the newer native geometry codec. Retained
analysis evidence under `outputs/` was not rewritten.

Lifecycle unit tests use a separate one-cell cube with the same explicit material
card. They deliberately do not assert its correspondence to the captured CAD;
all registrations are numerical verification, execution unavailable, and admission
false. Native-sized registration is exercised separately through the live socket.
