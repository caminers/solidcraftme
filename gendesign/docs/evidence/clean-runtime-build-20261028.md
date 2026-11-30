# Clean-userland runtime build and reproduction

Recorded 2026-10-28. **Two fresh builds of the retained CLI/worker/launcher source
produce byte-identical binaries in the declared Ubuntu 24.04 environment.** The
fresh worker passes the full constitutive sweep and exactly reproduces the retained
scientific results. All 166 runtime library tests pass in the associated test
image. This verifies the runtime portion of S2-11's fresh-build/test requirements;
**the complete S2-11 gate and Stage 2 remain open**, including the integrated
SolidCraft host, security/distribution and remaining qualification work.

The [combined audit](../../outputs/stage2-clean-build-20261028/audit/summary.json)
rechecks sources, toolchain bytes, compiler events, binaries, packaging, runtime
and mathematical receipts. No existing qualification binary was overwritten.

## Declared environment and inputs

| Item | Recorded identity or scope |
|---|---|
| Build userland | Ubuntu 24.04 base, immutable published image digest retained in the Dockerfile |
| Builder image | `sha256:6a4f8640153c193f2b0e4475a83355e02b5d346ee6db65c8d6165362aa55d432` |
| Rust compiler | Existing read-only Rust 1.99.0 / LLVM 23.1.1 toolchain; all toolchain file hashes retained |
| C compiler/linker | GCC 13.3.0 and GNU binutils 2.42 from the builder image |
| Kernel/architecture | Shared host Linux 6.14, x86_64; this is a separate userland, not a second machine |
| Project input | Exact Rust/Cargo files retained by the sealed2 source build; hashes match current workspace sources |
| Cargo inputs | Locked, offline vendored source; no host Cargo cache, home, credentials or target cache is mounted |
| Per-build isolation | Non-root UID, network disabled, read-only root/source/vendor/toolchain, distinct empty target and Cargo-home directories, two CPUs and 8 GiB memory limit |

The [builder Dockerfile](../../outputs/stage2-clean-build-20261028/Dockerfile),
[installed package versions](../../outputs/stage2-clean-build-20261028/installed-packages.tsv),
compiler/linker versions, image inspection and complete run commands are retained.
APT network access occurred only during image preparation. The two build containers
used the pinned resulting image without network access. Recreating the Dockerfile
against future APT repositories does not promise the same image; the recorded
image and Rust toolchain are prerequisites for byte reproduction. Neither compiler
origin nor an independently owned build machine is authenticated by these records.

The [vendor receipt](../../outputs/stage2-clean-build-20261028/vendor-receipt.json)
checks all 82 registry packages required for all-platform lock resolution against
the locked archive hashes and complete source contents. Cargo vendor omitted Git
metadata files; only those original `.gitignore`/`.gitattributes` bytes were restored
from verified archives and included in Cargo's file-checksum maps. No program or
license source was changed. The optional `r-efi 6.0.0` package offers MIT, Apache
and LGPL alternatives. Its explicit MIT grant in `AUTHORS` is the selected branch;
this is not adoption under LGPL. The initial declaration screen flagged that
expression, and no build was accepted before the alternative and vendor contents
were reviewed. The [compiled-graph check](../../outputs/stage2-clean-build-20261028/compiled-graph-check.json)
proves that only the expected 65 third-party packages and five workspace packages
were compiled for Linux; `r-efi` was not compiled. Source integrity and a license
alternative do not complete the inline/native/toolchain/system distribution audit.

## Builds and scientific continuity

[Both build runs](../../outputs/stage2-clean-build-20261028/builds-fixed/receipt.json)
use `/source` and `/target` inside their containers, with distinct host target
directories and fresh temporary Cargo homes. They retain compiler-artifact JSON,
logs, executed commands and container inspection. All three binaries match between
the two runs:

| Program | SHA-256 |
|---|---|
| CLI | `f0ef586efd95414a920fe19e90ae60deca169e73167319f35fbbd0d8364f7771` |
| Worker | `843d2d9b497d22393db9c401f5a8021d36339f11d2cb62c802494545c82ac443` |
| Launcher | `f07a3f991e45f23ab88c19528f0bca020e3a14f96f22b25895401f48015190fa` |

These differ from the prior Ubuntu 25.04 host-built binaries. Source paths, C
compiler, linker and userland differ, so cross-environment bit identity was not
assumed or claimed. The fresh worker is separately covered by the complete
[1,734-case constitutive sweep](../../outputs/stage2-benchmarks/clean-build-constitutive-20261028/receipt.json).
Its [16-study replay](../../outputs/stage2-benchmarks/clean-build-replay-20261028/receipt.json)
produces all 412 scientific files byte-identically to the accepted retained results,
with the frozen verifier checking every study. Those studies include the twelve
MFEM frame/load cases, six native unit studies and four fine-prism levels. This
preserves the corresponding numerical evidence for the identical inputs and fields;
it is not a new independent MFEM calculation, native capture or physical test.

## Packaging, runtime and library tests

The [container build record](../../outputs/stage2-clean-build-20261028/package-build-record/receipt.json)
preserves actual `/target/release/...` compiler paths and an explicit host target
mapping. Packaging now supports this record type without rewriting compiler events
as host events. Creation checks the pinned image ID, target mapping, actual binary
hashes, source snapshot, features, lock and source review. Portable verification
checks the internal relationships, not authenticity.

The [fresh package](../../outputs/stage2-research-runtime-clean-20261028/README.md)
and [smoke/refusal controls](../../outputs/stage2-benchmarks/clean-package-smoke-final-20261028.json)
pass. Added controls refuse a mutable image tag, wrong host target directory and
compiler events relabeled with host paths. Existing host-build packages remain
verifiable. The [clean runtime receipt](../../outputs/stage2-benchmarks/clean-run-20261028/receipt.json)
passes actual packaged CLI preparation/submission, a sealed worker-and-launcher
chain, all three field inspections, idempotency, source-study mismatch refusal,
service restart and byte-identical historical export in the pinned Ubuntu 24.04
runtime image. It remains synthetic, non-admitting, and shares the host kernel.

All **82 analysis, 34 artifact, 9 contract and 41 service** library tests pass in the
[final clean test run](../../outputs/stage2-clean-build-20261028/library-tests-final-result.json).
The associated test image is
`sha256:914e40acbabf4f193c803732a41dc1581f057bcd711438cc846fc5fa8af2e177`.
Its layers extend the exact builder image and its
[package comparison](../../outputs/stage2-clean-build-20261028/test-image-check.json)
proves every base package version is unchanged; it adds Python for the existing
process-control test. Temporary storage is explicitly executable for the original
Rust fixture programs. Production source execute-permission and no-exec checks
remain enforced. Production binary hashes are rechecked after the test build.

## Retained failures and limits

The initial [build attempt](../../outputs/stage2-clean-build-20261028/builds/receipt.json)
failed before compilation: this Cargo build panicked when its config was mounted
at the filesystem root. A root-level metadata probe reproduced it; the same config
under `/config` succeeded. Only that mount location changed for accepted builds.
The execution-time runner is retained separately from the later helper maintenance.

The first [library test attempt](../../outputs/stage2-clean-build-20261028/library-tests-result.json)
had three service failures: Python was absent, and two Rust fixture launches were
correctly refused on a non-executable temporary mount. The final test-tool layer
and explicit executable test storage fix the environment; no application check was
relaxed and no result was relabeled as passed.

This work does not include a clean integrated SolidCraft build, full upstream host
CI, an authenticated Rust/toolchain supply chain, complete dependency/security or
distribution approval, qualified native CAD/face transfer or physical calibration.
The runtime build/test subrequirements now have direct evidence; the original full
Stage 2 scope remains unchanged.
