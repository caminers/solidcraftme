# SolidCraft upstream sync notes

## Daily maintenance

Check at least once per calendar day during active build work, beginning with the
first session. Run:

```sh
python3 scripts/check-upstream-sync.py --output outputs/upstream-sync/latest.json
```

Review the timestamp and compare `tangency-labs/solidcraft/main`,
`caminers/solidcraftme/main`, and the host pin in the integration receipt. A failed
network request leaves the check outstanding. Check again before publishing a host
update. This is a working-session policy; no unattended scheduler is installed.

For a host update, also review `SUPPORTED_HOST_COMMIT` in
`crates/analysis/src/native_prism.rs`. It is the native-codec qualification pin.
Move it only after re-qualifying native preparation against the new host, because
either pin change invalidates retained captures from the old pin. Then move `HOST_COMMIT` in `crates/contracts/src/lib.rs`, the
installer/generator archive pins, patch and receipt together. Rebuild the service
and host so captures declare the accepted revision. Reconcile in isolation and
validate the integration before installing a new tree.

## 2026-10-28: validated batch installed and fork fast-forwarded

The fork and local integration now use `506f79c0922c1c25d0b3159f2b42485a1f2bccdb`,
441 upstream commits after the prior `28689e78` pin. The non-forced push to
`caminers/solidcraftme/main` succeeded and was verified remotely. The local adapter
remains a reproducible patch/overlay on that upstream base.

Reconciliation preserved upstream desktop driver cleanup and focused-browser
behavior, included the saved study in document-reuse comparisons, assigned existing
icons to research commands, migrated the panel to shared UI controls, added command
catalog entries, and fixed an upstream native-only theme-drop call in the wasm
build. Runtime icon discovery added the existing Stop icon to its manifest.

The regenerated package has **99 integration files**. The [fresh-install and
corruption/no-clobber receipt](../outputs/upstream-sync/install-integrity-ready-20261028.json)
and [installed-host receipt](../outputs/upstream-sync/installed-host-20261028.json)
match the final patch and lockfile. The normal host is `.work/solidcraft`; its target
link reuses the build cache under `.work/solidcraft-before-upstream-20261028/target`.
The previous source tree is `.work/solidcraft-before-upstream-20261028`; prior patch/receipt/contract files are
under `.work/fork-merge-audit-20261028/previous-integration/`. The review checkout is
`.work/solidcraft-sync-20261028`.

Passed checks:

- 164 workspace library tests; 25 native study-command tests.
- 15 UI source guards, 78 locale tests, and the research-panel interaction/render test.
- Native desktop/CLI builds, all-target host Clippy and final UI Clippy, and wasm checks for all 12 crates.
- Browser offline/update checks and inspection of the original Stage 1 export.
- Real daemon/worker restart, cancellation and exact-export lifecycle.
- [Installed headless workflow](../outputs/upstream-sync/installed-headless-20261028/headless-evidence.json)
  and [final desktop lifecycle](../outputs/upstream-sync/desktop-ready-20261028/desktop-evidence.json),
  including capture, close/reopen, cancellation, import/undo/redo and historical export.
- [Live research socket lifecycle](../outputs/upstream-sync/research-20261028/run.json),
  including preparation, separate worker solve, export, field inspection and historical-revision checks.

**The broad upstream CI run was not clean.** Its wasm, icon-manifest and six UI
control/catalog failures were fixed and passed targeted reruns. A GPU readback test
failed in the concurrent run and passed in isolation. The GPU library sweep was
stopped after roughly 20 GB RAM use and near-exhausted swap; the long-running engine
library sweep was also stopped before all robustness goldens completed. The initial
UI library run finished with 3,168 passed, six failed and 14 ignored; all six failures
are covered by the passing targeted reruns. No full-CI acceptance is claimed.
Detailed logs and stop receipts are in `.work/fork-merge-audit-20261028/`.

The research extension's 234 message IDs use explicit English fallbacks in Arabic,
German, Hebrew, Japanese, Korean, Vietnamese and Chinese. These are not reviewed
translations; research-extension localisation remains outstanding. Existing
translations were preserved.

The final upstream check at 2026-10-28T20:51:29.802696+00:00 found **17 newer upstream
commits** after the validated snapshot, through `6ef3d71e`.
They remain pending review and validation. See the [latest comparison](../outputs/upstream-sync/latest.json)
and [machine summary](../outputs/upstream-sync/sync-summary-20261028.json).

Research results remain synthetic and unqualified with `analysis_admitted: false`.
All Stage 2 acceptance gates remain open.

## 2026-10-28: desktop research follow-up

The required fresh check at `2026-10-28T23:25:20.227964+00:00` found upstream
`c03dccabb609d1670895b8b4960435f10d9c0ce5`, now **75 commits beyond** fork main and
pinned host `506f79c0`. These commits remain pending isolated reconciliation and
validation. The earlier 17-commit count is a historical observation.

The local overlay now gives the study panel a vertical scroll area: real desktop
inspection exposed offscreen result controls. The existing render test and new
short-window field-scroll regression both pass. Patch, overlay, lockfile copy and
receipt were regenerated against the same verified host archive, without changing
any host/archive pin or replacing upstream source or dependencies. The fresh
[99-file install integrity check](../outputs/stage2-benchmarks/desktop-scroll-install-integrity-20261028.json)
passes identity, no-clobber, incorrect-archive and corruption refusal.

The initial [desktop research lifecycle](../outputs/stage2-benchmarks/desktop-research2-20261028/receipt.json)
passes capture, actual research solve, responsiveness, close/reopen, all three
field quantities, historical labeling and identical historical export. This is
synthetic control-channel evidence and does not close Stage 2. Full upstream CI
has not been rerun for this panel fix; the earlier broad-CI limitations still apply.

The [repaired desktop replay](../outputs/stage2-benchmarks/desktop-scroll-20261028/receipt.json)
then passed with reviewed current/historical field screenshots and 9.57 ms p95
control latency during the actual solve. The normal host target link now points
to `../desktop-research-target`; the formerly referenced target directory was
missing. [Build/test identities](../outputs/stage2-benchmarks/desktop-scroll-build-tests-20261028.json)
record the final binary and passing render/short-window regression tests.

## 2026-10-28: bounded large-input response waits

The successful check at `2026-10-29T00:28:42.541437+00:00` (still October 28 in
Los Angeles) found upstream `0a187f5cb1d7c318e68b0e8dbc31fd58485b3e2c`, **93 commits
beyond** fork main and pinned host `506f79c0922c1c25d0b3159f2b42485a1f2bccdb`.
These changes await isolated reconciliation, integration and validation. Earlier
17- and 75-commit counts describe earlier checks. No host base update was published.

The large-prism study exposed 30-second response-read timeouts during preparation
and submission validation. The native client now uses the shared bounded policy:
180 seconds for preparation, rectilinear boundary derivation and multi-case
submission; ordinary calls and write waits retain 30 seconds. Numerical and resource
limits are unchanged. Patch, overlay, lockfile copy and receipt were regenerated
against the same verified archive without changing any pin or replacing upstream
source/dependencies. The [fresh 99-file installer check](../outputs/stage2-benchmarks/prism-timeout-install-20261028.json)
passed identity, no-clobber, wrong-archive and corruption refusals.

The [source/build/test audit](../outputs/stage2-benchmarks/prism-timeout-audit-20261028/summary.json)
records 73 passing artifact/service tests, root CLI and native `ci` profile builds,
WebAssembly check, unchanged numerical binaries and the successful >30-second
submission regression. Full upstream CI was not rerun. The fine-prism numerical
screen passes; native geometry, physical material and production admission remain
open. S2-03 and S2-07 numerical component criteria remain verified on their frozen
identities; Stage 2 is incomplete.

## 2026-10-28: sealed-worker record displayed by the host

The native summary now distinguishes a sealed ELF worker/launcher snapshot from
legacy path observations and missing evidence. Hashes wrap in eight-character
groups so complete identifiers remain readable in the narrow inspector. Pending
locale text supplies explicit English fallbacks; reviewed translations remain open.
The reviewed screenshot and source/build/test identities are in the
[sealed-launch audit](evidence/sealed-worker-launch-20261028.md).

Patch, overlay, lockfile copy and receipt were regenerated together against the
unchanged verified `506f79c0` archive. The fresh 100-file installer/refusal check,
three UI tests, native `ci` profile build, i18n and list checks pass. The actual
sealed-chain desktop lifecycle passes again after fixing a test-harness cleanup
race; the prior falsely passed runner receipt is explicitly excluded. Full upstream
CI was not rerun and no release or base-host update was published. The last daily
comparison at `2026-10-29T00:28:42.541437+00:00` still records 93 upstream commits
pending isolated reconciliation beyond the fork/pin; this local integration change
does not resolve that divergence.

## 2026-10-28: full host CI and clean-userland build continuation

The [host-build continuation](evidence/integrated-host-build-20261028.md) records
formatter-only corrections to `apps/study_client.rs` and the sealed-worker UI test,
with overlay/patch/receipt updated together on the unchanged host/archive pins. A
fresh 100-file installation and refusal controls pass. All-target host Clippy
passes; full CI and two isolated fresh desktop/CLI builds remain in progress. No
full-CI, clean-host-build or Stage 2 acceptance is claimed. The latest successful
daily comparison remains 2026-10-29 00:28 UTC (2026-10-28 local), with 93 upstream
commits beyond the fork/pin awaiting isolated reconciliation. Nothing was published.

### Clean-host continuation results

The [completed-check audit](evidence/integrated-host-build-20261028.md) now verifies
two byte-identical fresh integrated desktop/CLI builds and the real 48³-mesh native
research lifecycle in Ubuntu 24.04. A missing X11 keyboard-library panic was found
and corrected in an isolated candidate; negative startup, 17 startup tests, Clippy,
real Wayland and full X11 workflow checks pass. Its separate 101-file candidate
patch/receipt/install are ready, but canonical promotion and final-source fresh
build/CI checks remain outstanding. The original host CI tree is untouched while
its 9,525-test run continues. No remote publication or new host pin is claimed.

### Terminal CI and refreshed upstream comparison

The baseline full host CI completed with unchanged source: 9,523 tests passed,
two Japanese Cancel-dialog tests failed, and 69 existing tests were skipped.
The browser stage was not reached. The integration's duplicate English-only
Cancel alias shadows the host translation; a local correction reuses existing
host message IDs for Cancel, Technical details and Job. Corrected-source checks
and startup-fix promotion remain pending; the failed run is retained in the
[host evidence](evidence/integrated-host-build-20261028.md).

A successful comparison at **2026-10-29T05:53:59.911251+00:00** (Oct 28 local)
finds upstream `6747ea0dcf2d05aa60388843932d354b04bf8e35`, **158 commits** beyond
fork/pin `506f79c0922c1c25d0b3159f2b42485a1f2bccdb`. The earlier 93-commit result
is historical. Upstream reconciliation remains isolated work; no pin change,
remote publication or merge occurred.

### Local corrections promoted; final source frozen

All 12 localization UI tests pass after reusing existing host message IDs. The
four validated startup files are promoted, preserving the two locale edits.
Canonical overlay, patch, lock copy and receipt were regenerated together against
the correct pinned archive; a fresh 101-file installer/refusal check passes.
The generator initially rejected the older `/tmp/stage1-solidcraft.tar.gz` by its
archive digest before writing integration files; regeneration used the verified
`.work/fork-merge-audit-20261028/solidcraftme-506f79c0.tar.gz`.
Corrected-source full CI and two fresh host builds are running. No final-source
CI/build/native acceptance, host-pin update or publication is claimed.

### Final first-build native acceptance checkpoint

The first clean build of the corrected source passes its actual native 48³-mesh
research workflow: capture, separate sealed worker, close/reopen, independent fields,
61.824 ms p95 control latency and exact 202-file historical export. A readable real
Japanese before/after dialog comparison verifies the translation correction, with
the repository's attributed CJK font supplied explicitly. The initial minimal-image
font gap remains documented. The second fresh build and full CI are still live on
frozen source; no pin update, publication, full-CI or Stage 2 completion is claimed.

### Both final clean host builds verified

Both fresh offline builds of the complete corrected source now pass and reproduce
byte-identical desktop (`1e3672a4…`) and CLI (`f3f156d7…`) binaries. All source and
toolchain checks pass, and the native-tested final desktop matches the reproduced
artifact. Full final CI is still live; no full-CI, Stage 2, pin update or publication
claim follows. The successful 05:53 UTC upstream comparison remains the current
working-day check, with 158 commits pending isolated reconciliation.


## 2026-10-29: successful daily comparison and completed host validation

The first working check of the new local day succeeded at
`2026-10-29T07:00:12.456192+00:00`. Upstream is
`d77b0434dd5b4d464cbd29bb2aeb96cce9e4bd27`, **171 commits** beyond fork/pin
`506f79c0922c1c25d0b3159f2b42485a1f2bccdb`. The previous 158-commit result is
historical. Fresh isolated reconciliation remains required; nothing was merged or
published and no host/archive/contract pin changed.

The [final host evidence](evidence/integrated-host-build-20261028.md) now includes
a passed terminal full CI: all 9,526 tests, 69 existing skips, wasm/doc/offline-browser
and preliminary checks, with identical source-before/after hashes. Both final
clean builds reproduce the exact native-tested desktop and CLI. The earlier failed
baseline is retained. The [source-complete runtime package](evidence/runtime-source-preservation-20261029.md)
corrects six omitted legal metadata files while preserving all runtime binary
hashes; package/restart/source-tamper checks pass. Rust Hex8 is selected as the
numerical implementation; production qualification and the full original Stage 2
outcome remain open.


## 2026-10-29: native versioned-analysis local integration

The pre-activation upstream comparison succeeded at
`2026-10-29T12:56:07.436405+00:00`: upstream
`07d692ee0db66331df5b17dffa2f49331151148a` is **205 commits** beyond fork/pin
`506f79c0922c1c25d0b3159f2b42485a1f2bccdb`. This supersedes the earlier
199-commit daily comparison. Isolated upstream reconciliation remains outstanding;
no remote merge, publication, host pin or archive pin changed.

The [versioned native integration](evidence/versioned-native-analysis-20261029.md)
is promoted locally with 109 receipt-listed files. All 9,533 host tests pass
(69 existing skips), and the browser/offline gate passes separately after a
diagnosed overlong scratch path prevented Chrome startup. The original full CI
command's nonzero receipt is preserved; all source manifests match. The final app
passes the actual numerical lifecycle and retained field replay. Fresh-install,
wrong-archive, corruption and no-clobber controls pass, and all 3,403 installed
source files match the validated candidate. The verified fresh tree is active at
`.work/solidcraft`; the previous tree remains intact at
`.work/solidcraft-before-versioned-native-20261029`. Independent fresh reproducible
builds, distribution review and full Stage 2 engineering qualification remain open.


## 2026-10-29: clean current-source builds and refreshed drift

The read-only comparison succeeded at `2026-10-29T14:08:44.444262+00:00`. Upstream
`be8bd43a18c456ba33806ebdd3bcbd1e9416dab2` is **216 commits** beyond fork/pin
`506f79c0922c1c25d0b3159f2b42485a1f2bccdb`. This supersedes the earlier205-commit
comparison for current drift. Isolated upstream reconciliation remains required;
no merge, remote publication, host/archive pin or integration source changed.

[Two current-source clean builds](evidence/current-versioned-clean-build-20261029.md)
now reproduce all six native/runtime binaries, including the versioned analysis
worker. Source/toolchain hashes and before/after vendor identities match. The
clean-built native lifecycle/offline replay pass. This is reproducible local
numerical evidence, not full Stage2 or distribution/geometry/material admission.

## 2026-10-29: refreshed drift and second pin added to the checklist

The comparison at `2026-10-29T18:40:33Z` succeeded. Upstream
`43a22bed46d2a6f201064e066a0c11c3e757e68c` is **266 commits** beyond fork/pin
`506f79c0922c1c25d0b3159f2b42485a1f2bccdb`. This supersedes the earlier 216-commit
count. No merge, publication or pin change occurred.

Under the [owner scope decisions](decisions/stage-2-scope-20261029.md), level-5
native refinement finishes on the current pin. Reconciliation then runs in an
isolated checkout, and final host evidence is redone before Stage 2 sign-off.
`AGENTS.md` and the host-update procedure above now also cover the native-codec pin
`SUPPORTED_HOST_COMMIT`.

## 2026-11-04: host reconciled to upstream f8a98eed (Stage 3 M4 prerequisite)

The check at `2026-11-04T20:16:38Z` found upstream `f8a98eed` **1,756 commits**
beyond fork/pin `506f79c0`. The integration was ported in an isolated git checkout
(`.work/solidcraft-reconcile-20261104`, commit `0c9dee9c`; it sits directly under
`.work` because the host's `../../crates` path dependencies require that depth).
Logs, tools, the pristine upstream worktree and the previous integration are in
`.work/reconcile-20261104/`. Summary: [reconcile receipt](../outputs/upstream-sync/reconcile-20261104.json).

The old patch and overlay were applied to `506f79c0` and verified against the old
receipt. The result was then cherry-picked onto `f8a98eed`. The nontrivial
resolutions were:

- **Kernel.** Upstream replaced truck with the solidcore record B-rep.
  `Body::research_face_line_loops` was rewritten on `record.faces/loops/edges`. Loops
  still run as the face faces, and line points follow the loop direction. The test
  now also checks counter-clockwise loops about the outward normal. Upstream's
  `planar_face`, which now returns `solidcore_record::Plane`, is kept. A misplaced
  `FaceInfo` doc comment was fixed.
- **cgmath dropped.** Upstream no longer depends on cgmath, so the vendored copy,
  its `[patch]` entry, README section and attribution note were removed (43 files).
  `scripts/test-vendored-cgmath.py` no longer applies.
- **Capture.** `tessellate(tol)` became `mesh(&MeshTolerance::chord(tol))`. Capture
  now refuses a mesh that leaves any face out, because the new mesher skips faces it
  cannot mesh. `world_state()` can now fail. The capture maps that failure to
  `GEOMETRY_EVALUATION_FAILED`, and the examples were adapted.
- **Merges with upstream additions.** The `solidcore-record` dependency lines, new
  modules, `Session::execute`'s panel guard and profiler span, and the UI `logic`
  resume handling all sit beside our hooks. The upstream raster helper is kept, with
  `paint_tall`/`raster_tall` built on `paint_at`. The exhaustive Document comparison in
  `render_workspace_setups.rs` now includes the two gendesign fields.
- **Lockfile.** We took upstream's `Cargo.lock` and let Cargo add only our crates and
  their dependencies. `uuid` rose from 1.27 to 1.29, the minimum that satisfies gendesign's 1.28.

**Checks.** The full `xtask ci` ran on the frozen candidate with source unchanged.
fmt, assets, icons, licences, lists, skills, layers, ui-containers, mesh-decisions,
all-target Clippy `-D warnings`, the wasm check (14 crates) and doc tests passed.
Nextest ran 12,295 tests: **12,260 passed, 35 failed, 58 skipped**. All 35 failures
**also fail on pristine upstream `f8a98eed`**, at the same 33 panic sites. They are
SMLib fillet/shell/boolean, a tap-search cost test, the action-matrix sample and one
UI scenario timeout. They are pre-existing upstream failures, not integration
regressions, so **full CI is not green**. The web-offline gate passed in a separate
run, because the CI run stopped at nextest. The fresh install equals the CI candidate
byte for byte, and its install-integrity controls pass
([receipt](../outputs/upstream-sync/install-integrity-reconcile-20261104.json)).
These checks passed on the installed tree, built with the new pin:

- Focused tests: engine study/analysis 30, kernel 1, io 209, UI generative panel 4.
- The headless study lifecycle: capture, candidate, import/undo/redo, reconnect and
  exact export ([evidence](../outputs/upstream-sync/installed-headless-20261104/headless-evidence.json)).
- gendesign tests: 211 default and 100 exact-jacobian. Clippy and fmt are clean, and
  the box regression is 8/8 OK.

The desktop (GUI) research lifecycle was not rerun.

**Pins.** `HOST_COMMIT`, the installer and generator archive pins, patch, lock and
receipt now name `f8a98eed`. The archive is upstream's
`tangency-labs/solidcraft/archive/f8a98eed….tar.gz`; its prefix is `solidcraft-<rev>/`
and its sha256 is `41332447…`. It reproduces byte-identically and matches `git archive`.
The receipt lists 66 integration files. The service capture fixture's `host_commit`
was moved to match.

**`SUPPORTED_HOST_COMMIT` stays at `506f79c0`.** The new host writes `solidcraft/51`
designs, but the native prism codec is qualified only for `solidcraft/42`. New-host
captures are therefore refused by native preparation (`NATIVE_PRISM_REVISION_UNSUPPORTED`)
until the codec is re-qualified. Stage 3 generation does not use this path.

**Evidence tied to `506f79c0`** stays reproducible only with the old host and the
old `HOST_COMMIT`. That covers 474 retained JSON files across 28 `outputs/` directories
(inventory: `.work/reconcile-20261104/pin-evidence-inventory.txt`). Most are in the
`stage2-native-*`, `stage2-versioned-*` and `stage2-benchmarks` directories. Derived
captures that reuse `revision.host_commit` (the refinement chains in
`crates/service/examples`) are now refused by the service. *Corrected later the same
day:* the three steps first written here (old tree, old archive and integration, the
saved old `crates/contracts/src/lib.rs`) do not build, because today's service needs
contracts the old `lib.rs` lacks. The tested recipe is `scripts/prepare-old-pin-workspace.py`;
see the entry "old-pin rebuild recipe tested" below.

No Stage 3 output depends on the host pin.

The fork was **not** fast-forwarded (no remote writes). The re-check at
`2026-11-04T23:00:57Z` finds upstream `8b4fe109`, **24 commits** beyond the new pin
and 1,780 beyond fork main `506f79c0`.

## 2026-11-04 (later): Stage 3 M4 backend integration change, pin unchanged

Two overlay files changed on the reconciled f8a98eed host; the host pin, archive pins,
Cargo.lock and `SUPPORTED_HOST_COMMIT` are unchanged. `crates/engine/src/cmd/study.rs`:
`study.bind_selection` binds a support as a region only (it no longer creates its own load
case), new `study.generate`, `study.generation_progress` and `study.generation_resume`
commands (service generation jobs), and an imported generated outcome is labelled as such.
`apps/study_client.rs` accepts `generation_available: true` from the service. The patch and
receipt were regenerated with `scripts/generate-host-patch.py` (66 effective files). Checked:
host fmt, Clippy `-D warnings` on solidcraft-engine and solidcraft (all targets), the 31
engine study tests (one new), and the headless host lifecycle with the mock path. The two
files are committed locally on branch `m4-backend-20261104` of
`.work/solidcraft-reconcile-20261104`. Full host CI, desktop and live research lifecycles
were not rerun for this change. The new commands have no input/output schemas yet (the host
coverage test only warns). Nothing was pushed.

## 2026-11-04 (evening): Stage 3 M4 host panel, integration change, pin unchanged

The overlay gains the "Make a part" panel and its setup commands on the same f8a98eed host;
`HOST_COMMIT`, the archive pins and `SUPPORTED_HOST_COMMIT` are unchanged, and nothing was
fetched or pushed. New overlay files: `crates/engine/src/cmd/study/generation_setup.rs`
(setup commands `study.generation_body_role`, `generation_face`, `generation_case`,
`generation_remove`, `generation_options`, `generation_from_spec`, `generation_request`),
`crates/ui-egui/src/generative_study/make_part.rs` (the panel),
`assets/locales/pending/generative-generation.json` (its strings; English text in all eight
locales) and `crates/engine/examples/generation_workflow.rs` (headless run). Changed:
`crates/engine/src/cmd/study.rs` and `study.rs` (generate from the setup, progress, jobs,
outcomes), `crates/io/src/gendesign_capture.rs` (face selectors from picked faces),
`crates/ui-egui/src/generative_study.rs` (the panel first; the Stage 1-2 research tools in
a closed section), `crates/ui-egui/tests/generative_boundary.rs`, and `generation: None` in
ten engine example Study literals (the contracts' `Study` gained the optional `generation`
setup). The patch, receipt and Cargo.lock were regenerated with
`scripts/generate-host-patch.py` (70 effective files). Checked on the host: fmt, Clippy
`-D warnings` (solidcraft-io, -engine, -ui-egui, solidcraft; all targets), the engine study
tests (33) and hostile-parameter tests (54), the generative UI tests (5), `cargo xtask`
lists, mesh-decisions, layers, ui-containers, wasm (14 crates) and web-offline-test, a
headless host run and a real desktop run on the NEMA 17 mount
(`outputs/stage3-m4-20261104/host-panel`). The 70 files are copied into
`.work/solidcraft-reconcile-20261104` (branch `m4-backend-20261104`) but **not committed**:
the host rule asks for a full `cargo xtask ci` before a commit, and it was not run. The new
commands have no input/output schemas yet (the coverage test only warns).

## 2026-11-04 (night): old-pin rebuild recipe tested; M4 panel follow-ups

**Old-pin evidence.** The host tree has no pin of its own: it depends on
`../../crates/contracts` by path and stamps captures with
`gendesign_contracts::HOST_COMMIT`. A host tree's claimed pin is therefore only as good
as the contracts crate it was built against: the intact old tree, rebuilt next to
today's workspace, would stamp `f8a98eed` on `506f79c0` geometry, and the service
would accept it. `scripts/prepare-old-pin-workspace.py --dest DIR` lays out the
minimal recipe instead:

- a copy of today's gendesign workspace with only `HOST_COMMIT` set to `506f79c0`, and
  the old service capture fixture;
- a copy of `.work/solidcraft-before-reconcile-20261104` at `DIR/.work/solidcraft-506f79c0`,
  so its `../../crates` paths resolve to that copy;
- two edits to the old host copy, both forced by later gendesign additions and neither
  touching geometry or capture: `generation: None` in ten example `Study` literals, and
  `apps/study_client.rs` accepting `generation_available: true`.

Tested in `.work/stage3-m45/oldpin`: `cargo check --locked` of the old host engine and
all its examples, `cargo build --locked --profile ci --example study_workflow` (6 min),
and the headless host lifecycle against that workspace's service. Every capture and
revision in it says `host_commit` `506f79c0`
([evidence](../outputs/upstream-sync/old-pin-rebuild-20261104/headless-evidence.json)).
The old `Cargo.lock` was enough (`--locked` passed). Not done: rerunning any of the 474
retained evidence files or the service refinement-chain examples with it, and anything
that depends on gendesign algorithm changes made after the pin, which this recipe does not
restore (it restores the pin, not every line of old gendesign code).
`scripts/test-vendored-cgmath.py` was retired into
`.work/reconcile-20261104/previous-integration/scripts/`.

**Host overlay follow-ups (pin unchanged).** `crates/io/src/gendesign_capture.rs` gains
its first unit tests: a box and a cylinder capture tag every B-rep face (read from the
3MF's `ft:face` attributes), out-of-range tolerances and empty states are refused, and
`face_selector` turns each box face into a plane selector (normal, area) and a cylinder
wall into a cylinder selector (radius 5, axis +Z, "round boss"). The refusal of an
unmeshed face has no test: no public kernel call builds a body the mesher skips. The
panel shows the preview count without the raw service path (the path is in the hover
text), says under "Use this outcome" that keep and keep-out bodies can hide the part,
and labels print time as "part only, no supports" and the bend as the optimizer's
estimate.

**Host CI with the follow-ups.** The full host CI run (`scripts/test-host.py`, log and
receipt in `.work/stage3-m45/host-ci/`) had 38 failures against the 35-failure baseline;
all 35 baseline failures are among them. The 3 new ones:

- `ui-egui i18n_ui_tests::japanese_dialog_keeps_english_scenario_handles` and
  `translated_dialog_buttons_do_not_wrap`: caused by us. The pending generation strings
  gave English text ("Cancel", "Remove", "Keep", ...) to every locale, and those tests look
  translations up by English text. Fixed: a pending key whose English text equals an
  existing catalog string now carries that string's translation in every locale (for
  example `ui.gendesign.make.cancel` takes `ui.cancel`). `i18n_ui_tests` 104/104 and
  `generative_boundary` 5/5 pass after the fix; the full CI was not rerun.
- `kernel boolean_props commutative`: a proptest on random inputs whose minimal case
  (cylinder intersect sphere) fails in SMLib's seam check ("Face boundary illegally
  crosses a surface seam"). We do not touch the kernel, and two other `boolean_props`
  tests with the same kind of failure are already in the baseline, so this is treated as
  the upstream kernel flake. Not reproduced on the pristine tree. The seed that CI wrote
  into `crates/kernel/tests/boolean_props.proptest-regressions` was reverted.

Patch and receipt regenerated (70 files); the reconcile checkout matches `.work/solidcraft`
(`diff -rq` empty, excluding `target` and `.git`).

## 2026-11-15: remote fork fast-forwarded to upstream main

At the owner's request while awaiting the print test, `caminers/solidcraftme/main`
was fast-forwarded from `506f79c0922c1c25d0b3159f2b42485a1f2bccdb` to
`f35909ecbffee698f6bcdd697cbf756ced701854`, adding 6,366 upstream commits.
An isolated repository at `.work/upstream-sync-20261115/solidcraft` verified
ancestry and the push dry-run before the non-forced push. The pre-publication
comparison succeeded at `2026-11-16T02:12:40Z`; the post-push comparison at
`2026-11-16T02:13:26Z` and a subsequent remote-ref check confirm that fork and
upstream main are identical, with no outstanding fork divergence.

This updates the remote fork only. The local integration remains pinned to
`f8a98eed33b4ba7879e603eda5032c37ea3d161c`, now 4,610 commits behind upstream;
porting and validating that integration remains outstanding. `SUPPORTED_HOST_COMMIT`
remains `506f79c0`, with the native-codec qualification restriction described above.
The patch, lockfile and overlay match their receipt, and preservation hashes verify
that both pin files, installer/generator, patch, lockfile and receipt are unchanged.
No host was installed or built, and no build, desktop or native-codec qualification
is claimed for the newly synced upstream revision.

Evidence: [sync receipt](../outputs/upstream-sync/fork-sync-20261115.json),
[pre-publication comparison](../outputs/upstream-sync/pre-publish-fork-sync-20261115.json),
and [post-push comparison](../outputs/upstream-sync/latest.json).

## 2026-11-15: local integration port installed on f35909ecb

The requested port is installed at `.work/solidcraft`, based on
`f35909ecbffee698f6bcdd697cbf756ced701854`. Its `target` link uses the persistent
build cache in `.work/solidcraft-port-20261115/target`; that checkout retains the
reviewable integration diff. The previous 70-file package and source are preserved
under `.work/port-audit-20261115/previous-integration/` and
`.work/solidcraft-port-base-20261115`.

The old integration was reconstructed and matched against every receipt hash before
three-way application. The port retains upstream document/plugin fields, newer-file
recovery, kernel changes and universal workspace layout. The study inspector now
reserves space before viewport layout. Translation/theme imports, tooltips and widget
IDs use current APIs; body-role labels remain readable in a narrow inspector.
Persistence tests cover old `/51` documents and future-format recovery. The existing
Stop artwork is registered in the relocated runtime icon inventory.

`HOST_COMMIT`, installer/generator archive pins, patch, lock and receipt now agree.
The archive SHA-256 is
`ec9c49b9d71a11fe104c7788e9ef43f9192c9004a82b2bb1e9649fcaa577163a`;
all 15,565 Git tree entries match it. The final package has **71 effective files**;
its patch SHA-256 is
`c50f2f63723bcb8f1330fbd07627de72174d627822001fd7aade8e7ecdadbd28`.
The entire installed source tree equals the candidate, excluding Git/build metadata.
Fresh installation, no-clobber, wrong-archive and corruption controls pass.

Passed validation:

- Native desktop, CLI and study/generation example builds, including the final
  rebuild after correcting the icon inventory.
- Root workspace: 356 tests passed, four ignored; exact-Jacobian run: 119 passed.
  Root and host all-target Clippy `-D warnings` pass.
- Formatting, assets/icons, sorted lists, layering, UI-container and mesh-decision
  guards; licences/skills; 16 independently extracted shared crates.
- WebAssembly checks for all 30 crates, documentation tests, and browser
  offline/update checks.
- UI library: 5,741 passed, zero failed, 22 ignored. All five generative-panel tests
  and the corrected normal icon audit (four tests) pass.
- Installed headless and desktop study lifecycles: capture, close/reopen, cancellation,
  import/undo/redo, historical labeling and identical export.
- Real headless generation and the installed desktop Make-a-part workflow:
  Generate, Cancel, Resume, previews, outcomes, import and undo. The real headless run
  also verifies exact export. These use a separate bounded **2 mm, 30-iteration**
  NEMA regression fixture, not a replacement print design or strength qualification.
  Exported captures declare `f35909ecb` and `solidcraft/58`.

**Full CI is not green.** The frozen native run completed all 115 test binaries:
**17,118 passed, 15 failed, 73 ignored**, plus one proc-macro launcher error.
Thirteen test failures exactly match upstream's `tests/KNOWN_FAILING_TESTS`
(CLI corpus/action matrix, six kernel, one SMLib and four engine tests). The CLI's
five failing corpus designs and its lid-ribs shell action were reproduced on pristine
`f35909ecb`, with identical failure messages. The GPU device-lifetime test segfaulted
on the RTX 5070 Ti and also failed on three pristine isolated repeats after one pass;
this is intermittent upstream/environment behavior, not clean GPU qualification.
An earlier concurrent shared-GPU run also segfaulted; its isolated and serialized
77-test reruns pass.

The fifteenth assertion failure was our missing Stop inventory entry. It is fixed;
regeneration and the normal four-test audit pass. No Rust source changed after the
full run; final native builds, source guards and installed workflow replays pass
after the one-line inventory correction. The full native suite was not repeated
for that data-only fix. The proc-macro launcher error came from invoking the runner
without Cargo's Rust shared-library path; a normal Cargo rerun succeeds (zero tests).
A direct icon replay also hit the shell's smaller test-thread stack; the repository's
8 MiB setting completes correctly. These runner errors are retained in the logs.

`SUPPORTED_HOST_COMMIT` remains **506f79c0**, qualified only for `solidcraft/42`.
The `/58` native geometry codec is not requalified. Its regression test confirms
that a host-pin update or rebinding source hashes cannot authorize new semantics.
Retained evidence was inventoried without rewriting it. The previous `/51` workspace
is `.work/oldpin-f8a98eed-20261115`; its host source matches the old package and its
own contracts pin remains `f8a98eed`. Rebuild historical captures there, not by
building old host source against current root contracts. No old `/42` host tree is
present in this session, and historical native evidence has not been rerun.

The successful pre-install comparison at **2026-11-16T04:48:32Z** finds fork main
and installed pin at `f35909ecb`. **30 newer upstream commits** have landed through
`3612a8e0473fba44c4523630db4e836004d5769d` during validation. They remain pending a
separate reconciliation; the fork and local host were kept on this validated
snapshot. This supersedes the earlier zero-divergence observation. No further remote
writes or native-codec pin changes were made.

Evidence: [final validation summary](../outputs/upstream-sync/port-20261115/validation/summary.json),
[full-CI classification](../outputs/upstream-sync/port-20261115/validation/full-ci-summary.json),
[final installer controls](../outputs/upstream-sync/port-20261115/install-integrity-final.json),
[installed headless study](../outputs/upstream-sync/port-20261115/installed-headless-study/headless-evidence.json),
[installed desktop study](../outputs/upstream-sync/port-20261115/installed-desktop-study/desktop-evidence.json),
[installed desktop generation](../outputs/upstream-sync/port-20261115/installed-desktop-generation/desktop-generation-evidence.json),
and [pre-install comparison](../outputs/upstream-sync/port-20261115/publish-upstream.json).

### 2026-11-16 working-session comparison

The successful check at **2026-11-16T23:12:26Z** finds fork main and installed host
at `f35909ecbffee698f6bcdd697cbf756ced701854`, with upstream main at
`e7ad2366bfa39c203ababa43db97eb929486f9de`: **238 newer upstream commits**, no
fork-only commits. This supersedes the 30-commit pre-install observation above.
Reconciliation, porting and host validation for these newer commits remain pending.
Today's work is the independent Stage 3 CUDA solver experiment; host and codec
pins, integration package and existing print-test artifacts remain unchanged.
Receipt: [daily comparison](../outputs/upstream-sync/latest.json).

## 2026-11-28: clean non-forked upstream main checkout

At the owner's clarified request, upstream `tangency-labs/solidcraft/main`
was fetched and checked out cleanly at `0275dbf3ad98c4b9669fb8538c26384595628381`
in `.work/solidcraft-upstream-20261128`, tracking `origin/main`. The remote
ref was verified. No remote write occurred; the proposed fork push was only
a dry-run. The installed integration, package and both qualification pins are
unchanged, verified by preservation hashes. This is a source checkout only;
no new host build or runtime validation was performed. The daily comparison
reports the fork and installed host 10,226 commits behind this upstream snapshot.

Evidence: [checkout receipt](../outputs/upstream-sync/upstream-checkout-20261128.json)
and [daily comparison](../outputs/upstream-sync/latest.json).

### Clean upstream release build completed

`cargo build --locked --release -j 4 -p solidcraft -p solidcraft-cli`
completed in 30m 10s on the clean upstream checkout at `0275dbf3a`.
Both executables report/build version 0.51.2. The CLI created a 2 × 3 × 4 mm
box, saved and reopened it (24 mm³ volume, 52 mm² area, closed body), and
exported STEP. The desktop sample launched under Xvfb on NVIDIA Vulkan,
answered the control channel, produced a reviewed screenshot and exited cleanly.
An initial harness readiness failure and display-teardown panic are retained;
viewport polling and orderly shutdown pass, including a fresh-profile replay.
One vendored egui deprecation warning was reported. Full CI was not run.
The upstream source remains clean; preservation hashes confirm the installed
integration package and pins are unchanged.

Evidence: [build and validation summary](../outputs/upstream-sync/upstream-build-20261128/summary.json),
[build log](../outputs/upstream-sync/upstream-build-20261128/build.log),
and [desktop screenshot](../outputs/upstream-sync/upstream-build-20261128/desktop.png).


## 2026-11-28: generative-design port to non-forked upstream

The extension is reconciled in isolated checkout
`.work/solidcraft-port-20261128` against official
`tangency-labs/solidcraft` commit
`fae1c6faa9830e53eb8292cf6e2293c13f7e10f5`. This is the upstream main snapshot
selected when the port began, rather than fork main. The upstream startup graphics
probe/watchdog, document fields, module registries, dependency versions and new
startup tests are retained. No remote branch was changed.

The host contract pin, official archive pins, patch, lockfile, overlays and receipt
move together. Archive SHA-256 is
`5d9a2477ab6b7989a56038b31a44857d7383d698400b35abc445554a899b56a4`;
patch SHA-256 is
`2c20575ca1f5b607b1b53ce972144595396cb651eefef22001e740758c2fb0c3`.
The receipt lists 71 effective files. The official archive was checked against
19,177 Git entries; the final fresh install matches all 19,222 source-tree entries.
Installer refusal tests cover nonempty destinations, wrong archives and modified
installed files.

Port adaptations propagate the new fallible plain-JSON save API and reject captures
containing binary plugin data without submitting a job or losing the design data.
Diagnostic example entry points return errors under the new stderr lint. An unused
direct UI dependency on `solidcore-tess` is removed to satisfy the layering guard.
Generation replay now waits for a rendered pointer-hover frame and for committed
body roles before advancing, so its clicks test the current UI reliably.

The native-codec qualification pin remains
`506f79c0922c1c25d0b3159f2b42485a1f2bccdb` (`solidcraft/42`). Current `/75`
geometry preparation is **not qualified**. The guard test rejects both `/58` and
`/75` even if host/source hashes are rebound. The service's synthetic test fixture
was genuinely recaptured through the new host, with source format `/75`, rather
than retagging an old export. Retained scientific captures and revision chains
were not rewritten. The historical workspace, including its old contracts pin,
is preserved at `.work/port-audit-20261128/previous-workspace`; its old host source
was audited against the old receipt and Git base. Rebuild historical captures
there, not against the updated root contracts.

Selected validation passes: 247 root library tests with `exact-jacobian`; 1,907
document tests (two upstream tests ignored); 29 study command tests; two capture
IO tests; one native line diagnostic; five generative panel tests; 17 locale tests;
and 37 startup tests. The NVIDIA Vulkan desktop generation replay checks role
selection, capture/submit, cancellation, resume, outcome import and undo. These
are functional checks on a coarse synthetic generation spec, not strength or
printing qualification.

**Known source-guard failure:** `cargo xtask app-geometry` flags `face_selector`
and `tagged_surface` in `crates/io/src/gendesign_capture.rs`. That adapter is
byte-for-byte unchanged from the previous integration (SHA-256
`d6a4830db1cc9dd4a102633952a3edc3221e91c9f51a2c1bf8ca13bce5642f01`).
Its research geometry calculations still need relocation to qualified Core
primitives and numerical revalidation. No ledger waiver was added and the guard
is not reported green. Assets, icons, lists, skills, layers, UI containers and
mesh-decision guards pass; Python guards require `PYTHONNOUSERSITE=1` here to
avoid an unrelated user-installed `tests` package shadowing repository tests.
Full upstream CI is not claimed.

Final installation, runtime and drift results are recorded in
[the port summary](../outputs/upstream-sync/port-20261128/summary.json).

### Final installation and runtime results

The verified fresh package is installed at `.work/solidcraft`; its `target` link
points to the isolated port build. The previous canonical host is preserved at
`.work/solidcraft-before-port-20261128`. Final desktop/CLI/workflow and service
builds, all-target host Clippy with denied warnings, wasm engine/UI checks,
licence checks, formatting and patch whitespace checks pass. Vendored egui and
existing wasm warnings remain in the logs.

Installed-path checks pass for headless study/capture/export, desktop persistence
and import/undo/redo, headless generation cancellation/resume/import/exact export,
and normal NVIDIA desktop generation role selection/generate/cancel/resume/
outcome/import/undo. Rendering used Vulkan on NVIDIA GeForce RTX 5070 Ti; this
port does not add a CUDA solver backend. The installed outcome screenshot was
reviewed. Native numerical codec qualification and the architecture debt described
above remain open.

The successful pre-install comparison at **2026-11-29T04:33:32Z** finds upstream
main at `f2e24183025e6df275121a9b74aff4f975961bf8`, **190 commits newer** than
this validated port. Fork main remains `f35909ecb` (**10,537 behind** upstream,
zero fork-only commits). Newer upstream reconciliation and the fork sync remain
pending. No remote writes were performed.

Evidence: [installed port summary](../outputs/upstream-sync/port-20261128/summary.json),
[installer controls](../outputs/upstream-sync/port-20261128/install-integrity-ready.json),
[source comparison](../outputs/upstream-sync/port-20261128/full-source-comparison-ready.json),
[final compiler checks](../outputs/upstream-sync/port-20261128/validation/finish-checks.json),
[installed runtime checks](../outputs/upstream-sync/port-20261128/installed-checks.json),
[installed NVIDIA generation](../outputs/upstream-sync/port-20261128/installed-desktop-generation/desktop-generation-evidence.json),
[reviewed outcome](../outputs/upstream-sync/port-20261128/installed-desktop-generation/08-outcome.png),
and [pre-install drift](../outputs/upstream-sync/port-20261128/pre-install-upstream.json).


## 2026-11-29: upstream 0.52.0 reconciliation and installation

At the owner's request, the official upstream main snapshot checked at
**2026-11-29T22:21:14Z**, `bf6c37a1f19a3693b95d8cd786ded352cff644b7`, is ported
and installed. It incorporates 1,352 upstream commits beyond the previous
`fae1c6fa` host. No remote branch was written. Reconciliation used a fresh official
clone in `.work/solidcraft-port-20261129` and a full-index three-way application
of the verified previous extension. The older worktree's common Git metadata had
been removed during the owner's disk cleanup; its source and receipt remained
intact. A full audit of the preserved old host checks 19,177 upstream entries,
19,222 installed entries, all 71 receipt-listed files, modes and four symlinks.
The matching old contracts, source and package are preserved at
`.work/port-audit-20261129/previous-workspace`. The old canonical host is now
`.work/solidcraft-before-upstream-20261129`.

The installed host remains `.work/solidcraft`, with its `target` link pointing to
the isolated port build. `HOST_COMMIT`, the installer/generator archive pins,
lockfile, patch, overlays and receipt were updated together. The official archive
matches all 19,311 Git entries; its SHA-256 is
`a15db6993e72cb711c8cf41c40951e6dff4b3e8002d919cf1ee1e9f25176da37`.
The final patch SHA-256 is
`502b971e2f54cdde3556a95f5a90cb2ea52eba0d9e7780a01ebe8c140dacc67a`, covering
74 effective files. The final fresh install matches all 19,356 source entries.
Installer tests pass for fresh verification, no-clobber refusal, wrong archives
and modified installed files. An earlier 73-file package predates the runner fix
below and is superseded by the final receipts.

The port preserves upstream's new CLI library entry point and installs the study
client before both the standalone CLI and desktop `--cli` dispatch. Both paths
were tested without a display: a configured socket registers the client and
returns a study ticket; no socket produces the expected `SERVICE_UNAVAILABLE`.
Network completion is covered separately by the real host/service workflows.
Study numeric admission now follows upstream's streaming JSON validator and typed
serializer: root study SI values remain finite/depth checked without the CAD
coordinate limit. Ordinary geometry and nested fields named `gendesign_study`
keep the coordinate limit. Tests cover `/51`, `/58`, previous `/75`, future-file
salvage, nonfinite values and excessive nesting. The lockfile retains upstream
package versions/checksums except `uuid`: upstream's 1.27.0 cannot satisfy the
root integration's `^1.28` requirement, so the existing integration's 1.29.3 and
its required random-number dependency remain. See the lockfile audit for details.

The default upstream native window runner exposed an input-loss bug during the
real GPU replay. Logic-only ticks called the app's raw-input hook, then discarded
its queued synthetic pointer events before painting. Read-only control requests
could therefore lose a press or release. The fix in
`crates/window-gpu/src/runner.rs` retains hook input for the painted pass,
preserves ordering/current window state, and requests repaint even for the last
release. A regression first reproduced three expected events becoming an empty
list, then passes with the fix: the real egui button activates once, with no replay.
All 15 runner library tests pass. The final default-native NVIDIA workflow passes
without an eframe fallback, focus workaround, click retries or weakened assertions.
The replay retains click-target and failure-state diagnostics.

Validation passes: **329 root workspace library tests**, **2,101 document tests**
(three upstream tests ignored), **five panel tests**, and **15 native-runner
tests**: **2,450 Rust tests passed**. Locked native desktop/CLI/workflow and service
builds, root and host all-target Clippy with warnings denied, wasm engine/UI
checks, licences, formatting and whitespace checks pass. Vendored egui and
existing wasm warnings remain in their logs. All ten real service lifecycle
checks pass. Installed-path headless study/capture/export, desktop reopen and
import/undo/redo, generation cancellation/resume/import/exact export and NVIDIA
desktop role/generate/cancel/resume/outcome/import/undo checks pass. Rendering uses
Vulkan on NVIDIA GeForce RTX 5070 Ti; this update does not activate a CUDA solver.
These are functional checks with a coarse synthetic generation spec, not strength
or printing qualification.

Assets, icons, lists, skills, layers, UI-container and mesh-decision guards pass.
**The app-geometry guard remains red for exactly two carried-forward sites:**
`face_selector` and `tagged_surface` in `crates/io/src/gendesign_capture.rs`.
That file remains byte-for-byte unchanged (SHA-256
`d6a4830db1cc9dd4a102633952a3edc3221e91c9f51a2c1bf8ca13bce5642f01`).
No ledger waiver was added. Relocating these calculations to appropriate Core
primitives and revalidating them remains outstanding. The guard also reports
upstream stale-ledger warnings. Full upstream CI was not run and is not claimed
green.

`SUPPORTED_HOST_COMMIT` stays at **506f79c0**, qualified for `solidcraft/42` only.
The synthetic lifecycle fixture was genuinely reopened and recaptured by the new
host as **`solidcraft/76`**, retaining its study/material card. Its source SHA-256
is `8272ad308794753faddb5cdae894b5a68e63cd8e89378a1dbd6d97838c9bfd4a`.
The codec guard explicitly rejects `/76` as well as `/58` and `/75`, even with
rebound provenance hashes. Historical scientific captures/revision chains were
not rewritten. No unfinished retained native-analysis job was found; the old
level-five evidence records completion or terminal resource-limit refusals, not
new qualification. The current native geometry codec remains unqualified.

The successful pre-install comparison at **2026-11-29T23:10:47Z** finds upstream
main at `5bc7fcb3fd08198aded492790acdef145074e582`, **66 commits newer** than the
validated snapshot. Those commits landed during validation and remain pending a
separate reconciliation. Fork main remains `f35909ecb` (**11,765 behind** upstream,
zero fork-only commits). The local live service was restarted after confirming
zero jobs/research jobs. A connected **0.52.0** window is open on the user's
desktop; its screenshot was reviewed and **Create study** is visible at top right.
The live service answers protocol/capability checks with generation available.

Evidence: [final summary](../outputs/upstream-sync/port-20261129/summary.json),
[host checks](../outputs/upstream-sync/port-20261129/validation/host-checks.json),
[native-runner regression](../outputs/upstream-sync/port-20261129/validation/native-runner-checks.json),
[final installer controls](../outputs/upstream-sync/port-20261129/install-integrity-final.json),
[final source comparison](../outputs/upstream-sync/port-20261129/full-source-comparison-final.json),
[lockfile audit](../outputs/upstream-sync/port-20261129/lockfile-audit.json),
[installed runtime checks](../outputs/upstream-sync/port-20261129/installed-checks.json),
[live desktop](../outputs/upstream-sync/port-20261129/live-desktop.json),
and [pre-install drift](../outputs/upstream-sync/port-20261129/pre-install-upstream.json).


## 2026-11-29 — CUDA desktop selection and local runtime

The accepted host stays at `bf6c37a1f19a3693b95d8cd786ded352cff644b7`
(0.52.0). The isolated `.work/solidcraft-cuda-20261129` adds a saved **Compute
with** choice in Make a part → Print and strength: CPU automatic/Jacobi/multigrid
or NVIDIA GPU (CUDA). The existing study settings command records the choice;
undo/redo, saving/reopening and a 900×640 window are verified. The automatic CPU
default is unchanged. The viewport continues using Vulkan on the RTX 5070 Ti;
CUDA serves the generation linear solver.

`scripts/build-topopt-cuda-runtime.py` builds a source-bound local runtime. The
CLI/service discovers its sibling `gendesign-cuda-worker`; an explicit environment
override remains authoritative. CUDA runtime/cuBLAS and the driver remain external
requirements. The package targets `sm_120` and is not an approved portable
distribution. The idle live service now runs from
`.work/cuda-desktop-20261129/runtime/bin/gendesign`, without an environment override.
The new native window was launched and control-verified on the user's display;
it was no longer running at the final check.

Both real desktop workflows pass: 41 GPU solves with zero CPU fallback, and an
explicit missing-worker case that generates and imports on CPU with a visible
fallback warning. Six panel tests, native desktop/CLI builds, host and root
all-target Clippy with warnings denied, wasm engine/UI checks, formatting, lists,
i18n, layers and UI-container checks pass. The package passes tampering, symlink
and no-clobber controls. Three-grid persistent CUDA regression and ten packaged
service generation/cancel/backend-identity/resume checks pass. The short service
fixture was lengthened to make cancellation during optimization observable in a
release build; all final checks use `packaged-service-qualified.json`.

Patch/overlay/receipt were regenerated together against the same verified archive;
the host/archive pins and lockfile bytes did not change. The new patch has SHA-256
`0a0c7d39c5f9ad55a9dc16c8c34fc500086f04525896e1c99b172ecbde74cc83`,
with 76 effective files. A fresh archive install passes no-clobber and corruption
controls; all 19,358 compared source entries match the validated checkout. It is
installed at `.work/solidcraft`; the old source is retained at
`.work/solidcraft-before-cuda-20261129`, and the old binary at
`.work/cuda-desktop-20261129/solidcraft-before`.

The successful pre-install refresh at `2026-11-30T04:32:32Z` found upstream
`d2e5c6a95b61e98821bf759427dfb154db0f9753`, **277 commits beyond** the installed
base, and fork `f35909ecb` **11,976 behind** upstream with no fork-only commits.
Those upstream changes remain pending a separate reconciliation. The second pin
remains `506f79c0`, qualified only for `solidcraft/42`; current native geometry
qualification is unchanged. Retained scientific captures and revision chains were
not rewritten. The unchanged two app-geometry guard sites remain outstanding;
full upstream CI and new physical/performance qualification are not claimed.

Evidence: [CUDA desktop build summary](../outputs/topopt-cuda/20261129-desktop/summary.json),
[GPU UI](../outputs/topopt-cuda/20261129-desktop/gpu-ui-complete/result.json),
[CPU fallback UI](../outputs/topopt-cuda/20261129-desktop/fallback-ui/result.json),
[packaged service](../outputs/topopt-cuda/20261129-desktop/packaged-service-qualified.json),
and [fresh install](../outputs/topopt-cuda/20261129-desktop/fresh-install-controls.json).


## 2026-11-29 — Fork publication and standalone project source

Reconciled the integrated host in an isolated Git worktree with upstream
`6e3ea97fc74c3caf3219e1b2b412b94b98b40363` (SolidCraft **0.53.0**),
327 commits beyond the previously installed base. The kernel re-export conflict
retains both upstream additions and the integration's `ResearchLineEdge`.
`HOST_COMMIT`, both archive pins, the patch, lockfile and receipt move together.
The lockfile retains upstream's resolved packages apart from its permitted UUID
upgrade: the existing contracts require `^1.28`, and the host retains its
integration's `1.29.3` resolution, compatible with upstream's `^1.27`.

At the owner's request, the fork includes this project under **`gendesign/`**,
as an independent Cargo workspace excluded from the host workspace. Local path
dependencies resolve within the checkout. Build caches, runtime state, outputs
and downloaded measurement archives are excluded. The checked-in host tree is
authoritative; its reproducible patch and receipt are included without a second
Rust overlay tree. Both published workspaces resolve offline with their lockfiles;
all 72 local host packages and seven project packages stay inside the fresh
installed checkout. The fork's README links the project and its build guide.

The upstream package-boundary check required moving the shared Unix service
client to `solidcraft-gendesign-client` at layer five. Its four transport examples
move with it, avoiding an engine dev-dependency on a higher layer. The installer
embeds the project source and integration metadata, verifies source hashes, and
rejects modified source, a symlinked project directory, wrong archives and an
existing destination. Source export preserves unchanged files and gives changed
copies fresh timestamps so Cargo observes changes even when inputs are older.
Original generated calibration meshes have pending attribution entries.

The synthetic service fixture was actually reopened and captured by the new host
as **`solidcraft/77`**, preserving the study and material card. Its source SHA-256
is `5d412cb2bd904f8e8062943ea43826452971c65ac9369c27e61339e91c617334`.
The native codec pin stays at **`506f79c0`**, qualified only for `solidcraft/42`.
The codec guard explicitly rejects `/77`; current native preparation remains
unqualified. Retained scientific captures and revision chains were not rewritten.
The live catalog has no jobs, research jobs, generation jobs or analysis requests.
Old source, archives and the previous CUDA runtime remain available for old pins.

The standalone Rust suite passes 379 tests plus the 24 tests deferred until the
new fixture was available; five tests remain ignored. The fixture-specific run
also repeats three related passing analysis tests. Native desktop/CLI/workflow
builds and real headless service/export/reconnect checks pass. The rebuilt local
CUDA service passes all ten generation/cancel/checkpoint/backend-identity/resume
checks. Desktop selection, undo/redo, save/reopen, small-window controls, generation
and outcome import pass on 0.53.0: 41 GPU solves without CPU fallback, and 41 CPU
solves with the explicit missing-worker fallback warning. The first fallback
attempt lost its Xvfb server during the startup probe; the harness now uses
`-noreset`, and its rerun passes. These are synthetic numerical checks, not new
material, strength or physical-print qualification.

`cargo xtask ci --base origin/main` was run. It passes formatting, assets,
licences, lists, skills, package boundaries, dependency layers, extraction and
tests of all 22 shared crates, UI containers and mesh-decision checks. It then
fails the two existing integration geometry sites in
`crates/io/src/gendesign_capture.rs`: `tagged_surface` and `face_selector`.
The guard and its ledger were not weakened. Full upstream CI is **not green**;
later CI stages are checked separately where recorded, not implied by this run.

Local evidence is under `outputs/upstream-sync/reconcile-20261129/`, including
`fixture-recapture.json`, the two Rust-test partitions, `headless.log`,
`service-cuda.json`, desktop `gpu-ui` and `fallback-ui-stable` receipts,
`install-controls.json`, `lockfile-audit.json` and `full-ci-reconciled.log`.

Selected host all-target Clippy (desktop, CLI, engine, IO, UI and service-client
crates) and project all-target Clippy pass with warnings denied. Project and host
format checks, the wasm engine/UI compile check, and locale/command-label checks
pass. The wasm build retains upstream unused/dead-code warnings, and partial
locale catalogs remain incomplete; these checks do not claim a warning-free wasm
build or complete translations.

The successful pre-publication comparison at **2026-11-30T05:58:25.357799+00:00** finds
upstream `a6c5fdd259c099f1fc5dc471fbbfe1d8e34119c8`, **32 commits newer** than the
validated host. Fork main is still `f35909ecbffee698f6bcdd697cbf756ced701854` before this
push. The newer upstream commits remain a separate reconciliation; the host pin
records the validated snapshot rather than claiming the moving main is frozen.


## 2026-11-30 — Upstream reconciliation after fork publication

Merged upstream `7591b9ff4822093d2040529072602266506ccfd0` (SolidCraft
**0.53.0**), 789 commits after the previous validated base `6e3ea97f`, into
fork main `c5cd9b0` in the isolated checkout. The one conflict in the engine's
module declarations retains both our `analysis_study` and upstream
`batch_failing`, in sorted order. Upstream code and the complete `gendesign/`
workspace are retained. The archive SHA-256 is
`071dddd5f91184cc21bf1b2f4f84f9e6a12592e31774a3ad806ae1e8006c7011`.
The archive pins, host pin, patch, host lockfile and receipt are updated together.
The merged lockfile retains upstream package resolutions except the integration's
already-required UUID resolution; the existing five host package differences are
integration dependencies, not a replacement of upstream's lockfile.

Both old and new hosts write **`solidcraft/77`**, but the migrations differ.
Disabled placements and sketch-line symmetry are folded; Voronoi grid and
extend-to-face picks are new pending changes. The previous `/77` fixture was
actually reopened and recaptured by the new compiled host, preserving its study
and material card. Its new source SHA-256 is
`a2c4390a2d6add5af20c249fa8d9e5075d81149f7317784896d456534ed438c8`.
The fixture README now describes this capture, replacing its stale `/76` account.
The old capture is preserved at `.work/reconcile-20261130/analysis-capture-before.json`.
No retained scientific capture or revision chain was retagged.

`SUPPORTED_HOST_COMMIT` stays at **`506f79c0`**, qualified only for
`solidcraft/42`. The existing guard rejects `/77` even with rebound provenance.
Current native preparation remains unqualified. A separate read-only audit found
no unfinished retained dependency: the live catalog has zero jobs, research jobs,
generation jobs, analysis requests and queued analysis; retained level-five work
is completed/exported or terminal with resource-limit refusals. Previous source,
archives, runtimes and historical evidence remain available locally.

The native desktop, CLI and workflow builds pass. The existing capture example
now additionally proves that binary plugin data is refused without submitting a
request or losing its bytes; tolerance refusal and capture provenance checks also
pass. Headless capture, mock solve, exact export, save/reopen, import undo/redo and
reconnection pass against the freshly built packaged service. `test-host.py` now
accepts `--service` so the replay uses that exact executable without relying on an
older debug build.

The project suite passes 379 tests plus all 24 tests deferred until recapture;
five tests are ignored. The fixture run also repeats three related passing tests.
Project all-target Clippy passes with warnings denied. The rebuilt local CUDA
runtime passes all ten service generation/cancellation/checkpoint/identity/resume
checks. Both native desktop flows pass: 41 GPU solves with no CPU fallback, and
41 CPU solves with the missing-worker fallback warning. Selection, undo/redo,
save/reopen, small-window controls and outcome import pass. Screenshots were
reviewed. These are synthetic numerical and integration checks, not new material,
strength, physical-print or native-codec qualification.

Evidence is under `outputs/upstream-sync/reconcile-20261130/`, including
`initial-upstream.json`, `lockfile-audit.json`, `fixture-recapture.json`,
`capture-guards.json`, `headless/`, both project-test logs, `service-cuda.json`,
and desktop `gpu-ui/` and `fallback-ui/` receipts.

Selected host all-target Clippy (desktop, CLI, engine, IO, UI and service-client
crates) passes with warnings denied. The wasm engine/UI compile check passes
with existing unused/dead-code warnings. Locale and command-label checks pass;
partial catalogs remain incomplete. No warning-free wasm build or translation
completion is claimed.

The required `cargo xtask ci --base origin/main` run passes formatting, assets,
licences, lists, skills, dependency layers, package boundaries and independent
build/tests of all 22 shared crates. UI containers and mesh-decision checks pass.
It then fails at the same two integration geometry sites in
`crates/io/src/gendesign_capture.rs`: `face_selector` and `tagged_surface`.
The guard and ledger are unchanged. Full upstream CI is **not green**, and later
CI stages are not implied by this run. Selected native Clippy and wasm checks
were completed separately as recorded above. Both workspaces resolve offline;
all 72 local host packages and seven project packages stay inside the fresh
checkout. Fresh-install tamper, symlink and no-clobber checks pass.


## 2026-11-30 — capture geometry boundary and custom material editor

Continued from fork main `3d706bceb21ca1e69fa986cd04e00b883e908bf4` on the
isolated `gendesign-capture-kernel-20261130` branch. A successful live check at
22:04 UTC still found upstream and the installed base at `7591b9ff4822093d2040529072602266506ccfd0`,
with no missing upstream commits. Neither host pin moved. The separately qualified
native codec remains at `506f79c0922c1c25d0b3159f2b42485a1f2bccdb` and `/42`;
current `/77` native preparation is not qualified.

The capture's tagged-surface weld and face-region recognition now run in
`solidcore` through thin ops and host-kernel adapters. IO retains encoding,
artifact limits, selector JSON and descriptions. Welding keeps first-match vertex
choice, fold cancellation, T-junction splits and source tags. Region recognition
uses the existing matrix solvers with uniform conditioning, rather than keeping
another eigensolver and elimination routine. Closed-form cases cover planes,
cylinders, holes and tilted cylinders at different scales. A genuine recapture of
the synthetic retained fixture preserves source, surface, face map and geometry
fingerprint exactly; retained evidence was not rewritten. The obsolete weld
ledger entry is removed. The app-geometry check passes without new exemptions.

**Make a part → Print and strength → Material → Custom** accepts a label,
XY/Z Young's modulus and tensile strength in MPa, Poisson ratio, and density in
kg/m³. Apply validates the same material model used by generation before mutating
the study. Pending edits block Generate. The solver's existing shear derivation
and half-XY cap on Z strengths remain visible in the editor. The shared model now
lives in `gendesign-analysis::generation_material`, with the existing topopt API
reexported; the host does not need the optimizer or mesh boolean implementation
just to validate an entered material. Recipes and summary text name the selected
material rather than labelling every result PLA.

Current upstream UI checks also require compile-checked message IDs. The older
integration's literal reads are migrated, and the new material labels carry all
required translations. The fresh, history-free installer exposed one existing UI
reference above its coupling baseline: Move preview now gets its vector data type
through the public kernel interface. The coupling allowance was not raised.
The patch generator retains receipt-listed changes to existing non-Rust files,
including the shrinking geometry ledger.

Validation and remaining checks are recorded in
[capture/material evidence](evidence/capture-material-20261130.json). This is local
build work; it has not been committed or pushed. Focused checks are reported
separately from the full upstream CI gate.


The final live check at 23:03 UTC found that upstream had advanced to
`65234679510808016cf6caf62474b50ecd1e0657`: 113 commits beyond both the validated
`7591b9ff` pin and fork main, with two fork-only commits. This local increment
keeps its tested base. Reconcile that new drift in isolation before the next
publication, carrying these capture/material changes and the paired host/archive
pins, patch, receipt, host and service together. The native codec pin remains a
separate qualification decision.

Completed checks: 403 project tests (5 existing ignores), the new custom-material
generation regression, 11 Core geometry tests, 32 IO capture/3MF tests, five study
setup tests and the UI unit-conversion test. Strict project and selected host
all-target Clippy, formatting, app-geometry, layering, message-ID and translation
checks pass. The browser build passes with the existing 26 UI warnings. The actual
desktop edit/refusal/save/reopen checks pass on the final executable, and the
custom CUDA exercise records 41 GPU solves with no CPU fallback. The headless
capture/export/save/reconnect lifecycle passes. A fresh pinned install and source
comparison cover 20,557 entries. The local daemon was updated after checking its
idle catalog and backing up the database; state counts remain unchanged. The full
upstream CI suite was not rerun, and these changes have not been committed or
pushed.


## 2026-12-09 — Upstream 0.59.0 reconciliation (14,246 commits)

Merged upstream `8f18802984636b8e91717bbe6b7b601b969e6326` (SolidCraft **0.59.0**)
into the isolated `gendesign-reconcile-20261209` branch. This is 14,246 commits
(2,803 first-parent merges) after the previous pin `7591b9ff`, and the branch
carries the 2026-11-30 capture/material increment, which was committed first as
`2a8d293d`. The archive SHA-256 is
`2ff6defd2ce5ff5da3f3e95d3efe6c3cef225edd047243e9ff220479bedb0a17`. The host pin,
both archive pins, patch, host lockfile and receipt moved together. The merged
lockfile is upstream's, plus only the integration's packages and its UUID
resolution.

Upstream restructured several areas the integration touches:

- `solidcore` was split into sub-crates. Our `mesh_region` and `mesh_weld`
  modules moved into `solidcore-kernel`, and the ops facade still re-exports them.
- `crates/kernel` is now a router over `crates/kernel-solidcore`. The study
  capture moved to `kernel-solidcore/src/study_capture.rs`. Its mesh-decision
  exemption now names that path, described as the explicit-chord analysis export.
  The ledger was not enlarged.
- Command families are now installed by `solidcraft_engine_app::install()`, and
  solidcore is behind a feature. Engine and `gendesign-client` examples now call
  `install()`, and the client's examples turn solidcore on.
- `ui-egui` builds one integration-test binary. `generative_boundary.rs` is wired
  into it; before that it was silently not compiled.
- The window runner's logic pass no longer calls the input hook, so our earlier
  input workaround was dropped in favour of upstream's file.

Three smaller fixes followed. The unused doc→display-units dependency was
removed, because it changed the model-cache key coverage. Two English messages
now use US spelling (Canceled, millimeters), as upstream's i18n check requires.
The 55 `study.*` commands are now listed in `tests/kernel-cases/EXEMPT`, with
where they are tested, as upstream's kernel-case coverage gate requires. They
make no kernel geometry.

The design format moved from `solidcraft/77` to **`solidcraft/85`**. The
synthetic service fixture was reopened and recaptured by the new compiled host.
Its source SHA-256 is now
`abe223804a07f3da81edf5d77d66369e1a31b01f287888aa9548a988be0f5356`. The README
describes this capture, and the old input is kept at
`.work/reconcile-20261209/analysis-capture-before.json`.
`SUPPORTED_HOST_COMMIT` stays at **`506f79c0`** (`/42` only), so current
native preparation is unqualified. No retained capture or revision chain was
retagged.

**Validation** (evidence in `outputs/upstream-sync/reconcile-20261209/`; summary in [reconcile evidence](evidence/reconcile-20261209.json)):

| Check | Result |
|---|---|
| Workspace and project checks | pass |
| Structural `xtask` checks (lists, layers, app-geometry, mesh-decisions, ui-containers, skills) | pass; app-geometry has one upstream STALE note |
| Formatting | pass |
| Selected host Clippy and project Clippy, `-D warnings` | pass |
| Host crate tests (doc, io, kernel-solidcore, kernel, window-gpu, gendesign-client) | pass, except 5 `kernel-solidcore` blend/corner-G2 failures that also fail on pristine upstream and are on its known-failing list |
| Project suite, `--all-features --all-targets` | 406 passed, 0 failed, 65 ignored (11-30: 403 passed, same 65 ignored) |
| Headless capture, solve, export and reconnect | pass |
| CUDA service checks | all 10 pass |
| Desktop GPU flow | all 7 checks pass; 90 GPU solves, 0 CPU |
| Desktop missing-worker fallback | all 7 checks pass; 90 CPU solves |
| Fresh archive and patch install | identical to the branch tree |

Solve counts differ from 11-30 because the fixture's source spec differs.

**Environment.** Running `cargo xtask ci` here needs `PYTHONNOUSERSITE=1`,
because a stray user-site `tests` package shadows the repo's. It also needs a
`TMPDIR` without dot-components, because the plugin sandbox refuses hidden
paths. One CLI profile test,
`run_results::a_profile_names_the_feature_and_step_part_of_each_span`, failed
once under full CI. It hit a stored STEP import in the per-user import cache
(`~/.local/share/solidcraft/imports`), which upstream tests share with the
user's data. It passed twice in isolation, with a fresh cache and with the
shared one. The integration does not touch STEP import.

**Full upstream CI (`cargo xtask ci --base origin/main`) has not passed in one
uninterrupted run on this machine.**

- **Runs 1–2:** stopped by the environment problems above.
- **Runs 3 and 5:** stopped by Claude Code under memory pressure, in the test step.
  Run 5 had no failures up to that point.
- **Runs 4 and 6:** passed steps 1–17 and ran all 117 test binaries. Every
  failure outside upstream's known-failing list falls into one of two groups:
  - Fixed: the two British spellings, which come from the integration.
  - Load-sensitive upstream tests in files the integration does not change:
    - the CLI profile span test (run 4);
    - `sketch` `many_line_symmetries_solve_in_linear_time` (a wall-clock ratio);
    - `ui-egui` `a_working_agent_shows_how_long_it_has_been_thinking`;
    - `plugin_dialog_reopen_remembers_dragged_window_position`.

  Each of these passed on its own on every rerun: the CLI test twice, the other
  three three times each. Only one of the two runs failed each test.
- **Inside the test step:** the wasm check (60 crates) and doc tests passed.
- **Steps 19–21, run directly:** `i18n --check`, `plugin-examples` and
  `web-offline-test` pass. `kernel-cases --coverage` failed until the exemption
  above, and now passes.

Without `cargo-nextest`, every test binary runs with libtest, with up to 119
concurrent commands, which explains the load-sensitivity. Logs:
`ci-run4.log`, `ci-run6.log`, `ci-tail-steps.log`.

A successful live check at 2026-12-10 05:06 UTC found upstream at
`32188e23bd4153bc71d87da4bc659789c68a4ff6`, 552 commits past the validated
`8f188029` pin. Fork main was still `3d706bce`, an ancestor of this branch, so
publishing is a fast-forward. This publication keeps its validated pin. Reconcile
the new drift in a later isolated pass.
