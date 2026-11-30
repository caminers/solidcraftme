# Native versioned numerical analysis: validated local integration

Stage 2 remains incomplete. This isolated host increment connects the versioned
numerical service and portable bundle verifier to the native application. It does
not admit engineering prediction or qualify geometry, boundary transfer or a
physical material/process recipe.

The isolated candidate `.work/solidcraft-versioned-analysis-20261029` was installed
from the verified pinned `506f79c0` archive. The matching overlay, patch and receipt
are now promoted together. A verified fresh install is active at `.work/solidcraft`;
the previous tree is preserved intact at
`.work/solidcraft-before-versioned-native-20261029`. The command/identity/format contract is in
[the native adapter specification](../benchmarks/versioned-native-analysis.md).

## Implemented behavior

Eight typed commands register, refresh, cancel, retry and export numerical runs,
inspect bundles and fields, and poll asynchronous operations. Native transport
performs file intake, network work and verification outside the window thread.
The numerical panel uses the stock UI kit and existing icon artwork. Complete
host locales have the new labels.

The design saves only the strict project/study/run/request identity. A pending
format declaration protects older readers. Reopening requires fresh service
status before generation-bound actions. Replies are fenced against changed
selection, study, operation and generation. Bounded terminal ticket outcomes let
programmatic callers distinguish an asynchronous failure from an older result.

Capture excludes only the validated root saved-selection metadata from geometry
fingerprinting. Original captured bytes retain that metadata; unknown fields,
nested copies and cross-study selections cannot hide geometry changes.

## Retained native lifecycle

[The actual native receipt](../../outputs/stage2-versioned-host-20261029/desktop/receipt.json)
records a 110,592-cell synthetic numerical run. The driver registers through the
host, observes the worker's actual executed image and solve-entry marker, samples
12 UI requests while the run is active and the case manifest is incomplete,
cancels generation 1 and explicitly retries generation 2. It saves and reopens
the selected run without entering its UUID, waits for completion, exports and
inspects displacement, reaction, strain and stress.

A later editor capture retains the saved selection. Historical export has the
same complete file hashes. Stress inspection with the service stopped returns
the same field record. Native screenshots retain the expanded numerical panel
and historical field context. The recorded UI p95 is 10.282 ms; this is one
recorded responsiveness check, not a comparative performance result.

The final app was rebuilt from the unchanged frozen CI source and this complete
native lifecycle passed again with that exact binary. Its SHA-256 is
`4a239df6a0c41dcfdce321bf000e8f81818fdb71311084bc0bd897256157e28e`.
The preceding successful lifecycle is preserved in `before-stock-icons/`.
All 9,533 workspace tests passed, with 69 existing skips. The original full CI
command returned 1 at its final browser gate: its long scratch path exceeded
Chrome's Unix socket pathname limit. A diagnostic launch retained the actual
`Socket path too long` failure. The browser/offline gate then passed using a
shorter scratch path and the installed Chrome executable, on the same unchanged
source. The [aggregate validation receipt](../../outputs/stage2-versioned-host-20261029/validation-receipt.json)
binds every result; it explicitly records that the single full command did not
pass. No source fix or broad test rerun was needed. The initial
blank raster capture, incomplete-locale check, unassigned-icon check and missing
nextest-PATH attempt are retained as unsuccessful attempts, without acceptance
claims.

The [replay tool](../../outputs/stage2-versioned-host-20261029/replay-native-evidence.py)
checks saved selection, receipt identities, executable hashes and every bundle
file, then independently invokes the offline numerical verifier and all four
field readers. It rechecks retained evidence; it does not rerun the GUI or
independently observe the recorded cancellation or service-stop assertions.

## Validation and remaining work

Root checks passed: 207 default and 218 exact-feature workspace tests,
warnings-denied owned-code Clippy, three-crate wasm and formatting. Candidate
focused tests passed: five engine, one document and one UI test. Individual host
lists, locales, layering, UI-container, skills and icon checks passed. Broad
owned-code CI Clippy, wasm and doc checks passed before the full test phase.
Vendored cgmath still emits its preexisting capped warnings.

The original full run is identified by
[its process record](../../outputs/stage2-versioned-host-20261029/ci-process.json)
and its unchanged source-before/after manifests. The final-source app rebuild,
native rerun, evidence replay and exact source archives pass.
[Promotion and fresh-install evidence](../../outputs/stage2-versioned-host-20261029/promotion.json)
records 109 integrated files, successful wrong-archive/corruption/no-clobber controls
and equality of all 3,403 fresh source files with the CI candidate. The prior
host tree was renamed intact; its files and lockfile were not overlaid.
[Two current-source fresh builds and clean-built native execution](current-versioned-clean-build-20261029.md)
now pass; distribution validation and the remaining original gates remain separate. Host/archive pins remain `506f79c0`; the successful 12:56 UTC upstream
comparison found 205 upstream commits pending isolated reconciliation.

All fields retain `analysis_admitted: false`, `source_authenticated: false` and
numerical-only qualification. The fixture uses synthetic material and mesh;
the solve-entry marker does not establish iterative-solver progress. The native
exercise uses the control channel on Linux/Xvfb, not manual pointer acceptance.
S2-02, S2-06, S2-09 and S2-11 remain open for the full planned engineering outcome.
