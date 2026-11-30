# Current native host and versioned runtime: clean reproducible builds

Source checkpoint: these sealed builds predate the [median-Hex research component](native-median-hex-20261029.md). Their results remain valid for the retained source/binaries; they do not qualify or contain that later code.

The current native/versioned source passes two fresh offline build iterations.
All six binaries are byte-identical between iterations, and the clean-built
native application/runtime passes the complete recorded numerical lifecycle.
This completes the current-source reproducible-build subrequirement; Stage 2,
engineering admission and the full dependency/distribution review remain open.

## Exact build scope

[The build receipt](../../outputs/stage2-clean-versioned-build-20261029/builds/receipt.json)
records the actual commands, compiler artifacts, binary identities, source and
toolchain hashes. Each iteration has separate empty targets and containers for
the host and runtime. Containers are offline, read-only except fresh targets and
scratch mounts, capped at two CPUs/12 GiB and use an immutable builder image:
`sha256:1bec01fd037eaffaabaf67436f91ce30a586a75cc53b8fd75a57decfebab329a`.

The source snapshot preserves 3,578 files: all 3,403 current host files, 173 root
build-source/manifest files and both root licenses. Live source and retained
snapshot hashes match before/after; installed toolchain hashes also match.
The compiler userlands/targets are fresh, while kernel, architecture and the
read-only installed Rust toolchain are shared. This does not authenticate that
toolchain or prove cross-platform reproducibility.

| Binary | Matching SHA-256 prefix |
|---|---|
| `solidcraft` | `ebf5d252bd9c` |
| `solidcraft-cli` | `49522e8e344d` |
| `gendesign` | `e4959c0ddad9` |
| `gendesign-analysis-worker` | `9867d9a6be2e` |
| `gendesign-research-worker` | `bf59c2516d87` |
| `gendesign-research-launcher` | `2733ad33a788` |

Full hashes and byte lengths are in the receipt. Host binaries use profile `ci`;
runtime binaries use `release` with `exact-jacobian`. The versioned analysis
worker is explicitly included. Frozen historical workers/importers and prior
native-tested binaries were not rebuilt over.

## Actual dependencies and source integrity

[Vendor reverification](../../outputs/stage2-clean-versioned-build-20261029/vendor-receipt.json)
checks all 584 host and 82 runtime locked registry packages against their exact
archives and retained license selections, including complete archive file sets.
The [post-build check](../../outputs/stage2-clean-versioned-build-20261029/vendor-stability.json)
has the same receipt hash as before the builds. No vendor source/checksum file was
changed by verification.

[Actual compiler graphs](../../outputs/stage2-clean-versioned-build-20261029/compiled-graphs-receipt.json)
match targets, enabled features and profiles across iterations. Every recorded
artifact compiled fresh. The host compiled 413 registry and 24 local packages;
the runtime compiled 65 registry and five local packages. Every compiled registry
identity is in the exact reviewed vendor inputs. This establishes source/graph
identity, not a completed inline/native/system/toolchain or distribution audit.

## Clean-built native execution

[The actual native receipt](../../outputs/stage2-clean-native-20261029/desktop/receipt.json)
uses the matching clean-built app, CLI, versioned worker and launcher. It exercises
the 110,592-cell numerical fixture: actual worker image observation, 12 active-run
UI samples, generation-1 cancellation, explicit generation-2 retry, save/reopen
without manually entering the selected run ID, completion, export and all four
field quantities. A later capture retains byte-identical historical export;
service-stopped stress inspection returns the same sample.

The [offline replay](../../outputs/stage2-clean-native-20261029/native-replay.json)
checks the retained bytes and recomputes the bundle/field results. Final native
screenshots were inspected. Recorded UI p95 is 2.944 ms against the predeclared
250 ms limit. It is one responsiveness observation, not a speed ranking. The
solve-entry marker is not evidence of iterative-solver progress.

The [current-source CI evidence](versioned-native-analysis-20261029.md) remains
unchanged: all 9,533 tests pass, with 69 existing skips, and the failed browser
startup gate passes separately using a shorter scratch path. The original full
command's nonzero receipt remains intact; no single uninterrupted full-CI pass
is claimed.

This workflow remains synthetic/numerical, Linux/Xvfb and command-driven.
`analysis_admitted` remains false. The previous S2-03/S2-07/S2-08 numerical
qualification identities are not silently replaced by these new worker hashes.
Geometry/meshing, boundary transfer, material/process applicability, remaining
runtime/distribution review and the complete original Stage 2 outcome remain open.
