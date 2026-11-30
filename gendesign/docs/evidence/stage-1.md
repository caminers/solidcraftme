# Stage 1 completion evidence

Date: 2026-10-25. Result: **all twelve Stage 1 integration gates passed on Linux**. This completes the [Stage 1 plan](../stage-1-plan.md), using the selected SolidCraft fork at `28689e784ea69dc137a3d750f07d24c28c826eb9`.

The product target remains Fusion-style generative design for configurable FDM printers, plastics, slicers, and 3D part families. This stage implements its durable integration foundation. The worker copies captured geometry and reports `generation_available: false`, with numerical, manufacturing, and physical evidence all `not_run`. No generated alternatives or structural performance are claimed.

## Delivered behavior

The Rust workspace supplies strict versioned contracts and JSON schemas, immutable SHA-256 artifacts, a private Unix-socket service, SQLite-backed revisions/jobs/events, a separate mock-worker process, cancellation, fenced retries, and exact candidate exports. A native SolidCraft panel and command family author study data, bind selected faces, capture native and tagged 3MF geometry asynchronously, reconnect to jobs, import an undoable candidate, and export its recorded snapshot after subsequent edits.

Study inputs are profile data rather than printer/filament constants. The bracket used below is a test fixture. General topology generation, analysis, slicer evaluation, calibrated properties, and physical qualification remain later stages in the [architecture](../architecture.md).

## Acceptance audit

The [machine receipt](stage1-results.json) preserves the check results, measurements, and hashes. Detailed local runtime artifacts are under `outputs/` and are excluded from source control; the receipt is retained with the documentation.

| Gate | Observed evidence |
|---|---|
| S1-01 | Six generated versioned schemas; strict contract/input checks and canonical numeric round-trip tests. Eight workspace unit tests passed. Capture records include units, scale, source identities, loads, regions, orientation, and process profile. |
| S1-02 | Real native capture produced a 7,017-byte `.solidcraft` design and 17,703-byte tagged 3MF, plus face bindings and hashes. Editing the draft and capturing a newer revision preserved the earlier candidate's originating revision. |
| S1-03 | Real daemon restart interrupted an active attempt; retry used generation 3 and completed from immutable inputs. SQLite 3.53.2 and durable-job capabilities were read from the running service. |
| S1-04 | Process test observed an independent worker PID. Its candidate referenced the captured surface and explicitly declared every engineering evidence category unrun. |
| S1-05 | Scoped duplicate submission returned the same job; conflicting reuse and cross-project access were rejected. |
| S1-06 | Running cancellation produced no candidate; expired generations could not publish. A native-engine regression test rejected a late submission reply after newer user intent. Desktop cancellation also passed. |
| S1-07 | Actual desktop stayed responsive during a 20-second job: 12 samples, median 24.9 ms, p95 33.3 ms against the 250 ms test threshold. Native cancellation acknowledged in 18.2 ms. These are local control-channel observations, not broad hardware benchmarks. |
| S1-08 | The actual host window closed while the worker remained running. Reopening the saved design recovered the same study, revision, job, and candidate. |
| S1-09 | Candidate import increased body count from 1 to 2; native undo restored 1 and redo restored 2. Geometry edits marked the result historical. Definition persistence/undo and malformed reopen validation passed targeted engine tests. |
| S1-10 | Headless and desktop export selected the earlier candidate after later edits. Manifest, original source, tagged surface, face map, and candidate hashes verified. Ordinary filenames accompany content-addressed blobs. Existing export destinations were refused. |
| S1-11 | Actual SIGKILL during worker execution and immediately after candidate insertion before transaction commit recovered correctly. The uncommitted candidate remained invisible, restart rolled it back, and retry completed at generation 3. Corruption, exclusive daemon ownership, immutable revision rows, and resumable event cursors passed. |
| S1-12 | Native desktop/CLI/example builds, portable engine/UI WebAssembly compilation, both formatter checks, workspace/native-host Clippy, two targeted engine tests, and 22 icon rendering tests passed. Host asset, icon, layer, list, and UI-container guards passed. All 23 effective host files matched both the installed tree and a fresh bootstrap tree. |

## Source and reproduction

The [integration receipt](../../integrations/solidcraft/receipt.json) records the pinned archive SHA-256, patch digest, and 23 effective host file hashes. The [review patch](../../integrations/solidcraft/stage-1.patch), overlay, installer, and host lockfile are the source deliverables; `.work/solidcraft` is the build tree. The archive checksum is `1810c983fa9f48e3fefb1977c62e3d906f618c72d172d6367a8b0e05a7153b33`.

Use the [build and usage instructions](../stage-1-usage.md). Acceptance runs used:

```sh
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
cargo fmt --manifest-path .work/solidcraft/Cargo.toml --all -- --check
python3 scripts/test-service.py --output outputs/stage1-acceptance-service
python3 scripts/test-host.py --output outputs/stage1-acceptance-host
python3 scripts/test-desktop.py --output outputs/stage1-acceptance-desktop
python3 scripts/test-publication-crash.py --binary .work/fault-target/debug/gendesign --output outputs/stage1-acceptance-publication
```

The desktop script also requires the fixture from the initial default `scripts/test-host.py` run. The publication script requires the separate `test-hooks` build documented in usage. Default shipping features do not include the publication pause.

Additional host checks, with `CARGO_TARGET_DIR="$PWD/.work/solidcraft/target"`:

```sh
cargo clippy --manifest-path .work/solidcraft/Cargo.toml --locked -p solidcraft-engine -p solidcraft-ui-egui -p solidcraft -p solidcraft-cli -- -D warnings
cargo test --manifest-path .work/solidcraft/Cargo.toml --locked --profile ci -p solidcraft-engine --lib cmd::study::tests
cargo test --manifest-path .work/solidcraft/Cargo.toml --locked --profile ci -p solidcraft-ui-egui --lib icon_svg::tests
cargo check --manifest-path .work/solidcraft/Cargo.toml --locked --target wasm32-unknown-unknown -p solidcraft-engine -p solidcraft-ui-egui --lib
.work/solidcraft/target/ci/xtask layers
.work/solidcraft/target/ci/xtask ui-containers
.work/solidcraft/target/ci/xtask assets
.work/solidcraft/target/ci/xtask lists
.work/solidcraft/target/ci/xtask icons
```

In this restricted environment, dependency archives were checksum-verified and supplied through a temporary Cargo vendor directory; commands used `CARGO_HOME=/tmp/gendesign-cargo` and `--offline`. The missing WASM standard library was supplied through an isolated temporary sysroot. Socket/desktop scripts ran through the available `uv run python` runner. These environment accommodations do not modify the checked-in sources or lockfiles.

## Visual evidence and limits

The final actual desktop screenshots are [running](../../outputs/stage1-acceptance-desktop/running.png), [imported historical outcome](../../outputs/stage1-acceptance-desktop/outcome.png), [dark command palette](../../outputs/stage1-acceptance-desktop/palette-dark.png), and [light command palette](../../outputs/stage1-acceptance-desktop/palette-light.png). The outcome visibly identifies a mock copy, missing performance prediction, and historical inputs. Existing SolidCraft icons are reused; no commercial artwork is included.

Runtime acceptance covers Linux/Xvfb only. WebAssembly compilation establishes portability of the engine/UI dependencies, not a working browser service adapter. Windows/macOS runtime packaging, full upstream regression/CI, accessibility/usability studies, solver benchmarks, slicing, and physical tests were not run. Four existing portable-host compiler warnings remain.

An additional localization diagnostic does **not** pass: new strings lack 52 entries across the complete Japanese/Chinese catalogs, and 14 new command labels need English catalog entries. The current interface uses English fallback. The localization pending-file mechanism is valid and the list guard passes; translation completion is outstanding and no full localization or full upstream CI pass is claimed.

There is no usable Git repository metadata in this workspace, so no commit, push, or upstream merge is claimed. The pinned overlay and file receipts are available for review and application to the fork.
