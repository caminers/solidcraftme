# Synthetic native capture for versioned lifecycle tests

`analysis-capture.json` is a portable `Capture` wire object, not physical
measurements or qualified geometry evidence. On 2026-12-09 the prior `/77`
fixture was reopened and freshly captured by host
`8f18802984636b8e91717bbe6b7b601b969e6326`, which writes `solidcraft/85` source
and fresh surface/map bytes. The study and material card were retained. The
fixture was captured again rather than relabelled. Source SHA-256:
`abe223804a07f3da81edf5d77d66369e1a31b01f287888aa9548a988be0f5356`.

The replay command is `experimental_capture --recapture-fixture INPUT OUTPUT`.
Input is preserved at `.work/reconcile-20261209/analysis-capture-before.json`;
actual replay output is `.work/reconcile-20261209/fixture-recapture/capture.json`.
The receipt is `outputs/upstream-sync/reconcile-20261209/fixture-recapture.json`.
The previous 2026-11-30 capture used host `7591b9ff4822093d2040529072602266506ccfd0`
(`solidcraft/77`) and is documented in
`outputs/upstream-sync/reconcile-20261130/fixture-recapture.json`.

This replay updates synthetic test data for the current host. It does not move
`SUPPORTED_HOST_COMMIT` or qualify the newer native geometry codec. Retained
analysis evidence under `outputs/` was not rewritten.

Lifecycle unit tests use a separate one-cell cube with the same explicit material
card. They deliberately do not assert its correspondence to the captured CAD;
all registrations are numerical verification, execution unavailable, and admission
false. Native-sized registration is exercised separately through the live socket.
