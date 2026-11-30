# Integrated host builds, native lifecycle and startup correction

Recorded 2026-10-28. **Two fresh integrated host builds reproduce byte-identical
desktop and CLI binaries. The real native research workflow passes in the clean
Ubuntu 24.04 userland. A discovered missing-keyboard-library startup panic is fixed
and validated in a separate candidate. The baseline full CI finished with two localization failures; Stage 2 remains
incomplete.** The [combined audit](../../outputs/stage2-clean-host-build-20261028/audit/summary.json)
rechecks the completed proofs and explicitly records what remains.

## Source, pins and fresh builds

The baseline host remains `506f79c0922c1c25d0b3159f2b42485a1f2bccdb` with its local
integration. Full CI initially refused unformatted code in the shared study client
and sealed-worker UI test. The [formatting comparison](../../outputs/stage2-host-ci-20261028/formatting-check.json)
proves both corrections exactly match rustfmt output. Overlay, patch and receipt
were regenerated together on unchanged host/archive/contract pins. Both failed
attempts remain retained. The [baseline fresh installer](../../outputs/stage2-host-ci-20261028/installer-integrity.json)
reproduces all 100 integration files and passes no-clobber, wrong-archive and
modified-file refusal checks.

The [clean-build receipt](../../outputs/stage2-clean-host-build-20261028/builds/receipt.json)
proves two successful builds from a retained 3,535-file snapshot containing the
host, assets, patched vendor code and required root workspace dependencies. All
[584 registry sources](../../outputs/stage2-clean-host-build-20261028/vendor-receipt.json)
match locked archives and complete file contents. Only Cargo-omitted original Git
metadata was restored. Explicit offered MIT alternatives for `r-efi` and Apache-2.0
for `self_cell` were selected before vendoring; this is not complete licensing or
distribution approval.

Both runs use the pinned local Ubuntu 24.04 builder
`sha256:1bec01fd037eaffaabaf67436f91ce30a586a75cc53b8fd75a57decfebab329a`, non-root
UID, disabled network, read-only source/vendor/Rust toolchain, separate empty target
and temporary Cargo-home directories, two CPUs and a 12 GiB memory cap. No host
Cargo cache, home or credentials are mounted. Exact commands, compiler JSON, image
inspection, Dockerfile and installed system package versions are retained. Source
and toolchain hashes still match at completion. Total duration is about 1,718 s.

| Native `ci`-profile binary | Identical SHA-256 in both fresh builds |
|---|---|
| Desktop | `e0065fbc3f30f794acfd43d23954a86cfa270adcf09aa9e31c33e4fa1cd95464` |
| CLI | `f3f156d743572250c7c3faa721c0e4970131bd997f11239645a536ccc5db7b21` |

This verifies these declared host binaries, not arbitrary release profiles or
platforms. Kernel, architecture and the read-only Rust distribution are shared;
Rust/toolchain origin is unauthenticated. Recreating the Dockerfile against future
APT repositories does not promise identical image bytes.

## Actual native workflow in the clean userland

The [baseline native run](../../outputs/stage2-clean-host-build-20261028/desktop-48/receipt.json)
uses the fresh desktop, verified clean runtime package, exact original native
fixture and a 48³ mesh (110,592 Hex8 cells). It passes capture/preparation, a real
separate worker solve, sealed worker/launcher evidence, desktop close/reopen with
the same job, field interpretation and byte-identical historical export. Twelve
samples remain strictly inside an active solver case; p95 control-channel UI
latency is **55.9 ms**, below the unchanged 250 ms limit. Screenshots were inspected.

Execution is non-root, network-disabled and read-only except temporary/result
storage, in a pinned Ubuntu 24.04 test image. Its package comparison proves every
host-builder package version is preserved. Additional X11/keyboard, Python, Xvfb,
Mesa and font packages are recorded. Worker limits are explicit: 1 GiB virtual
memory, 60 CPU seconds and 256 MiB per output file, within the container's 12 GiB
memory cap. No engineering input or validation threshold was relaxed.

The [graphics observation correction](../../outputs/stage2-clean-host-build-20261028/graphics-observation-correction.json)
records actual APIs from application logs: both complete X11 research workflows use
software **OpenGL**. Early runner scope text incorrectly said Vulkan because its
Vulkan driver environment pointed to lavapipe; that setting did not force Vulkan.
The separate successful Wayland startup probes below use Vulkan. Original execution
records/hashes remain preserved; no full Vulkan research-workflow claim follows.

## Missing-library startup correction

The first minimal desktop image lacked X11 cursor support and returned a normal
startup error. A second image exposed a real panic: `xkbcommon-dl 0.4.2` uses a
panic-on-missing handle for `libxkbcommon-x11`. Adding the OS library permits the
workflow, but does not fix startup behavior when that library is absent.

The [isolated fix](../../outputs/stage2-clean-host-build-20261028/startup-source/.work/solidcraft/apps/solidcraft/src/startup.rs)
probes the existing MIT-licensed loader's optional base/X11 APIs before winit opens
the window. Missing required libraries return a clear error. If Wayland is available
and X11 was not selected, it forces the Wayland backend so winit cannot fall back to
the unavailable X11 path. Explicit X11 selection is preserved. The manifest adds a
direct dependency on the already enabled locked loader; no registry package/version
is added. Only the app manifest, app main/startup sources and the app dependency
entry in the host lockfile differ. Root scientific source and binaries are unchanged.

[Build, 17 startup tests and all-target desktop Clippy](../../outputs/stage2-clean-host-build-20261028/startup-checks/receipt.json)
pass. A subsequent [full desktop-unit run](../../outputs/stage2-clean-host-build-20261028/startup-checks/all-app-tests.json) passes all 113 tests, including the startup and backend-preference cases. The [negative regression](../../outputs/stage2-clean-host-build-20261028/startup-missing-keyboard/receipt.json)
uses the same image that panicked: the fixed binary exits 1 with the named-library
error and no panic. The [real Wayland checks](../../outputs/stage2-clean-host-build-20261028/startup-wayland/receipt.json)
prove both automatic and explicitly selected Wayland open, can be inspected and
screenshotted, and exit cleanly while both X11 keyboard library names are absent.
An explicit X11 request in that same live Wayland environment refuses clearly
without panic or a silent backend switch. These are actual Weston/native-window
checks, not only a simulated backend-selection matrix.

The [fixed candidate's full X11 research workflow](../../outputs/stage2-clean-host-build-20261028/desktop-startup-fixed/receipt.json)
also passes the 48³-mesh lifecycle and exact historical export; its 12-sample p95 is
**60.5 ms**. Its binary SHA-256 is
`485dd9fb1a36b0d18a06e8bb1d292be7157fbf3627a992d5e5de6112c66b8a47`.
The workflow candidate was first built incrementally using an independent copy of
the completed target cache. Its own subsequent two fresh builds now match that
tested binary exactly. The baseline proof is not borrowed for the changed source.

A [separate regenerated candidate integration](../../outputs/stage2-clean-host-build-20261028/startup-source/integrations/solidcraft/receipt.json)
and [fresh 101-file installer/refusal check](../../outputs/stage2-clean-host-build-20261028/startup-installer-integrity.json)
pass. That candidate record is retained. The four startup files have since been promoted
with source identities checked, while preserving the two locale corrections below.
The canonical patch, overlay, lock copy and receipt were regenerated together, and
a [fresh 101-file installer/refusal check](../../outputs/stage2-host-ci-failures-20261028/installer-integrity.json) passes.
The complete final source differs from the reproduced startup candidate in the
locale addition and study UI only; the old binary proof does not cover these new
bytes. No remote publication or commit occurred.

## Retained failures and full-CI status

All failed desktop attempts remain: missing cursor library, missing X11 keyboard
library/panic, missing required launcher memory cap, and a 24³ solve ending before
all 12 responsiveness samples. The missing-cap refusal was independently reproduced.
The larger 48³ workload preserves sample count, threshold, execution checks and
resource caps. It supplies enough actual solver duration for observation; no delay
worker or fake running status is used.

The [full host CI receipt](../../outputs/stage2-host-ci-formatted2-20261028/receipt.json)
and adjacent logs retain exact commands, source hashes, runner and nextest identities.
Formatting, assets/icons, license declarations, lists, skills, layering, UI-container
checks and all-target Clippy passed. Nextest started **9,525 tests across 83 binaries**
with 69 existing skipped tests, including the heavy tests excluded from PR defaults,
no retries and no fail-fast. Two Cargo/nextest/Rayon/matrix workers bound concurrency.
Dedicated disk temporary storage avoids the nearly full host `/tmp`.

The 12-crate WebAssembly check and documentation tests also pass in this run.
The frozen baseline full run has now finished: **9,523 passed, two failed and 69
skipped** out of 9,525 executed tests. Source hashes before and after are identical.
The two failures are Japanese dialog checks for the Cancel button; they reproduce
in a serial localization-module run. The integration's English-only pending
`ui.gendesign.cancel` entry shadows the existing Japanese source-label translation.
The same alias pattern also affects Technical details and Job. The corrective
change reuses the host's existing message IDs and removes those redundant pending
aliases. The [failure record](../../outputs/stage2-host-ci-failures-20261028/baseline-ci-summary.json)
retains the terminal result. Corrected localization tests subsequently pass below;
complete corrected-source CI remains pending. The browser stage was not reached
in the baseline run; its later standalone check passes. No complete host-CI pass
is claimed.

S2-11 and Stage 2 remain open. Security/distribution, source/toolchain authenticity,
qualified native geometry/boundary transfer, physical measurement lineage and the
other original acceptance requirements retain their full scope. Software-rendered
control-channel tests do not establish manual-user or general hardware-GPU acceptance.

## Fixed-candidate fresh-build reproduction completed

The [candidate receipt](../../outputs/stage2-clean-host-build-20261028/startup-fresh-builds/receipt.json)
now proves two successful, separate empty-cache builds of the exact startup-fixed
source in the same declared pinned/offline Ubuntu environment. Both native
binaries are byte-identical between fresh runs, and the desktop matches the tested
incremental candidate SHA-256 `485dd9fb1a36b0d18a06e8bb1d292be7157fbf3627a992d5e5de6112c66b8a47`.
The native CLI remains `f3f156d743572250c7c3faa721c0e4970131bd997f11239645a536ccc5db7b21`.
Sources and toolchain are rechecked unchanged at completion. Total time is about
1,634 s. All 113 app unit tests pass on this source, including the 17 startup and
two backend-preference cases. The original full host CI remains live and its
source was untouched at that checkpoint. Canonical promotion is completed below;
final full-CI and final-source two-build acceptance remain open.

## Corrected final-source validation in progress

Both failing dialog checks now pass in the [complete 12-test localization UI
module](../../outputs/stage2-host-ci-failures-20261028/corrected-i18n.json).
Cancel, Technical details and Job now reuse existing host message IDs; their
redundant integration aliases are removed from all eight pending locale additions.
The separate [Chrome offline lifecycle](../../outputs/stage2-host-ci-failures-20261028/browser.json)
passes; this uses xtask stand-in sites and does not exercise the built wasm CAD app.

The [promotion record](../../outputs/stage2-host-ci-failures-20261028/promotion.json)
binds the exact four tested startup files, preserved locale edits and regenerated
canonical installer. No other host or numerical source was changed. The complete
corrected source is frozen for a [new full CI](../../outputs/stage2-host-ci-final-20261028/receipt.json),
with four nextest slots, the same full test selection, no retries and no fail-fast.
A separate [two-fresh-build run](../../outputs/stage2-host-final-builds-20261028/builds/receipt.json)
uses a retained 3,543-file final snapshot in the same pinned offline Ubuntu builder.
The first final-source clean build and its actual native research workflow now
pass, as recorded below; the second clean build and full CI remain pending. Earlier
baseline/startup-only build and workflow proofs
remain valid for their recorded bytes, rather than final-source acceptance.

The refreshed successful upstream comparison at 2026-10-29 05:53:59 UTC records
158 commits beyond the unchanged fork/pin. Isolated upstream reconciliation remains
outstanding. S2-11 and the complete Stage 2 outcome remain open.

## Final first-build native workflow passed

The [first final-source build](../../outputs/stage2-host-final-builds-20261028/builds/receipt.json)
completed in 14 min 47 s. Its desktop SHA-256 is
`1e3672a4b271f736e72cc6b0d1493170097bf3ed8216722acbbfe4007087756a`;
the CLI remains `f3f156d743572250c7c3faa721c0e4970131bd997f11239645a536ccc5db7b21`.
The complete 3,543-file source snapshot and canonical build inputs still match.
The second fresh build is running; byte-identical final-source reproduction is
not yet claimed.

The [actual final-source native workflow](../../outputs/stage2-host-final-builds-20261028/desktop/receipt.json)
passes capture/preparation, the real 48³ solve, desktop close/reopen with the same
job, sealed worker/launcher summary, independent displacement/strain/stress
inspection and exact historical export. All **202 exported files** match the
historical bundle byte-for-byte. All 12 responsiveness samples remain strictly
inside the active solver case; p95 is **61.824 ms**, below the unchanged 250 ms
criterion. Actual logs identify software OpenGL. The same immutable Ubuntu image,
non-root/read-only/network-disabled setup, runtime package and resource caps apply.
The [checkpoint](../../outputs/stage2-host-final-builds-20261028/native-checkpoint.json)
records verified identities and the remaining CI/build scope. Summary and historical
screenshots were inspected; the sealed hashes and historical status are visible.

A separate [readable native Japanese comparison](../../outputs/stage2-host-final-builds-20261028/japanese-dialog-font/visual-review.json)
uses the unchanged baseline and corrected binaries in that same image. The baseline
paints **Cancel** in the Japanese sketch dialog; the corrected build paints
**キャンセル**, in one line inside its button. These are real screenshots, inspected
side-by-side: [before](../../outputs/stage2-host-final-builds-20261028/japanese-dialog-font/baseline.png)
and [after](../../outputs/stage2-host-final-builds-20261028/japanese-dialog-font/corrected.png).
The repository's unmodified BIZ UDP Gothic font and its attributed SIL OFL 1.1
license are mounted read-only through the host's existing font-directory option.
No app source, binary, image package or user settings were changed for this probe.

The [initial screenshot attempt](../../outputs/stage2-host-final-builds-20261028/japanese-dialog/receipt.json)
is retained: the minimal image contains DejaVu fonts but no CJK font, so Japanese
labels were glyph boxes. Those images are excluded from readable translation
acceptance. The repeated probe makes the required font input explicit and records
its hash and license hash. Native locale deployment needs suitable fonts; neither
this font-backed probe nor the English workflow proves all locales or systems.
The Japanese capture logs identify Vulkan, whereas the complete research workflow
uses OpenGL; no full Vulkan research-workflow claim follows.

The [refreshed dependency review](dependency-security-20261028.md) separately records
current-lock advisory/registry evidence and maintenance findings. Final full CI and
the second clean build are live, with source frozen; security/distribution, selected
production execution, qualified CAD/boundary and recorded physical-data gates remain
open. All research results retain `analysis_admitted: false`.

## Both final-source fresh builds verified

The final [two-build receipt](../../outputs/stage2-host-final-builds-20261028/builds/receipt.json)
is now **passed**: both final desktop binaries are byte-identical at
`1e3672a4b271f736e72cc6b0d1493170097bf3ed8216722acbbfe4007087756a`, and both
CLI binaries are byte-identical at `f3f156d743572250c7c3faa721c0e4970131bd997f11239645a536ccc5db7b21`.
Both empty-cache offline builds, compiler artifact events, full logs, source and
toolchain identities pass the runner's terminal checks. Total duration is about
1,813 seconds. The exact native-tested final desktop is the reproduced binary.
All 3,543 canonical and retained source inputs match; no older baseline binary
proof is borrowed for the locale/startup changes.

The updated [native/build checkpoint](../../outputs/stage2-host-final-builds-20261028/native-checkpoint.json)
binds both final binaries and build logs to the successful native research workflow
and unchanged source. Full final-source CI remains live and must be read to terminal
before acceptance. Earlier paragraphs describing a running second build are
checkpoint history. Source/kernel/toolchain authenticity, distribution, geometry,
boundary, physical applicability and complete Stage 2 acceptance remain unproven.

## Final full host CI passed

The [final-source CI receipt](../../outputs/stage2-host-ci-final-20261028/receipt.json)
is now **passed**, exit zero, completed 2026-10-29 06:48:21 UTC (Oct 28 local),
in about 3,016 seconds. All **9,526 tests pass**, with 69 existing skips and
22 slow tests. The actual full test selection includes the heavy cases, no retries
and no fail-fast. Formatting, assets/icons, license declarations, lists, skills,
layering, UI containers, all-target Clippy, the 12-crate wasm check, doc tests and
Chrome offline checks all pass. The browser check uses stand-in cache/update sites;
it does not establish execution of the built wasm CAD application.

The receipt's stdout/stderr and source-before/after hashes verify. Source is
unchanged through terminal CI and still matches the two fresh-build snapshots.
The [combined host audit](../../outputs/stage2-clean-host-build-20261028/audit/summary.json)
now verifies both reproduced final binaries, native workflow, readable Japanese
comparison and terminal full-CI evidence together. The earlier two-failure baseline
run remains retained. Prior paragraphs saying final CI was running are checkpoint
history, not the current result.

This completes the final-host build/test/lifecycle portion of the recorded work.
S2-11 still requires the remaining dependency/source/security/distribution assessment;
the original geometry, boundary, physical-data and production-applicability scope
is unchanged. The [new source-complete runtime package](runtime-source-preservation-20261029.md)
fixes omitted legal metadata while preserving all three previously tested runtime
binary hashes. The [Rust Hex8 implementation decision](../decisions/stage-2-solver-selection.md)
records the chosen solver without admitting research results or declaring Stage 2
complete.
