# Current dependency advisory and registry review

Recorded 2026-10-28, Los Angeles working day. The current runtime and integrated
host lockfiles have **zero known RustSec vulnerabilities** in the refreshed
snapshot. All **589 distinct locked registry versions**, covering **524 crate
names**, match live registry checksums and are not marked yanked. The host retains
eight unmaintained-package warnings and the vendored `cgmath` history below.
**This is a bounded dependency review; S2-01, S2-11 and Stage 2 remain open.**

The [replay audit](../../outputs/stage2-security-current-20261028/summary.json)
checks the [source receipt](../../outputs/stage2-security-current-20261028/receipt.json),
complete original reports, retained index responses, package reachability trees,
advisory files, lock identities, tests and remediation source hashes.

## Advisory snapshot and actual scope

A new shallow clone of the official [RustSec database](https://github.com/RustSec/advisory-db)
records commit `40f5be6fb12ed93fc591bf4ab23b7d793b3f2239`, tree
`f386d4d51155f1940648d7172a9c71ec0a098fe2`, and commit time
2026-10-28 09:50:03 +01:00. Its archive and complete Git tree listing are retained.
The already retained `cargo-audit 0.22.2` executable matches its previous SHA-256
`473b9a71e5cb5bde22f69c32f749c9b83931287d92dc36b91cb04f6705640ef2`.
Both reports inspect all locked registry dependencies, including optional platform
and development dependencies, with no advisory ignores. The database has 1,381
advisories. The tool's JSON omits its database commit; the external Git identity is
therefore recorded explicitly rather than inferred from null JSON fields.

The runtime report has no informational warnings. The host report has eight
unmaintained package/version entries across five advisories. These are maintenance
findings, not newly reported exploitable vulnerabilities, and they remain visible.
No frozen source or dependency version was changed during this review.

## Maintenance findings and disposition

The retained Cargo reverse trees use the native Linux target and **normal/build**
edges for the actual desktop and native CLI. Every warning is reachable there;
none is dismissed as an unused lockfile entry.

| Finding | Actual reachability and assessment | Required follow-through |
|---|---|---|
| `proc-macro-error 1.0.4`, RUSTSEC-2024-0370 | Build-time procedural macro dependency through `truck-derivers` and the geometry stack. Builds consume source and macros; build-time scope is not a blanket security exemption. | Track a maintained derivation dependency with the upstream geometry stack; retain the warning while this pinned source is validated. |
| `ttf-parser 0.25.1`, RUSTSEC-2026-0192 | Used by sketch text and UI fonts, including system/user-selected files. The sketch reader has size/search/cache bounds, but these are not proof that every font read or parser execution is contained. This is an input-processing maintenance risk. | Qualify a maintained font parser migration and test real glyph/layout behavior before release. The advisory suggests `skrifa`; no replacement is claimed implemented. |
| `zbus_names 3.0.0`, `zvariant 4.2.0`, `zvariant_derive 4.2.0` | Reachable through `keyring`/`secret-service` and `zbus 4.4.0`; the derive package is build-time, the name/wire-format libraries are also runtime dependencies. | Migrate the credential-store dependency chain together; a direct package-version substitution does not establish compatibility. |
| `zbus_names 4.3.4`, `zvariant 5.15.0`, `zvariant_derive 5.15.0` | Reachable through the desktop accessibility/portal stack and `zbus 5.19.0`, including generated D-Bus interfaces. These paths cannot be dismissed as unrelated to the desktop. | Migrate the relevant parent packages and verify accessibility, portals and file dialogs. |

The official advisories explain that the standalone name, wire-format and derive
packages moved into `zbus 6`: [names](https://rustsec.org/advisories/RUSTSEC-2026-0371.html),
[wire format](https://rustsec.org/advisories/RUSTSEC-2026-0370.html), and
[derives](https://rustsec.org/advisories/RUSTSEC-2026-0372.html).
This explains the maintenance warnings; it does not make an untested major-version
migration safe. No new ignores or security exceptions were added.

The local path dependency `cgmath 0.18.0` is outside cargo-audit's registry
coverage. Its upstream unmaintained status and RUSTSEC-2026-0197 aliasing issue are
tracked manually. Both modified files still match the exact previously reviewed
[copy-based swap remediation](../../outputs/stage2-benchmarks/cgmath-swap-remediation-20261027.json).
The advisory originals and current hashes are retained here. This preserves the
focused fix evidence; it does not establish a Miri run, a complete unsafe-code
audit or the absence of other defects.

## Registry status and refusal controls

The first attempt to enable cargo-audit's yank check used an empty isolated Cargo
home. The tool exited zero while stderr reported **82 runtime and 584 host missing
index errors**. That result is explicitly marked incomplete in the
[attempt receipt](../../outputs/stage2-security-current-20261028/yanked-check-receipt.json).
An exit code alone is not accepted as yank-status evidence.

The [registry checker](../../scripts/check-locked-registry-status.py) instead fetches
the official sparse index with four bounded workers and no retries. It retains
every full response, response headers, retrieval time and SHA-256. For every locked
version it requires a unique matching entry, the exact locked archive checksum and
a boolean yank flag. Missing versions, mismatches, duplicate JSON keys, ambiguous
versions or incomplete downloads prevent a complete result. The format and field
semantics follow the [Cargo registry specification](https://doc.rust-lang.org/cargo/reference/registry-index.html).

Both locks remain unchanged. Their 82 runtime and 584 host registry entries combine
to 589 distinct versions of 524 names. Every one is checked and none is marked
yanked in these retained point-in-time responses. The
[15 passing dependency tests](../../outputs/stage2-security-current-20261028/tests.stdout)
include acceptance of a genuinely yanked control and refusal of unknown,
non-boolean, missing, duplicated and checksum-conflicting status. An additional
[actual CLI no-clobber control](../../outputs/stage2-security-current-20261028/existing-output-refusal.json)
refuses an existing evidence directory and leaves its receipt digest unchanged.

Reproduce the offline evidence check with:

```bash
python3 outputs/stage2-security-current-20261028/verify.py
```

Registry status can change and is not a statement that a package is secure or will
always remain downloadable. RustSec coverage is not a review of native C/C++, OS
libraries, toolchains, all local path dependencies, source attribution, distribution
obligations or exploitability. The complete final-source CI, fresh-build and native
workflow checks, dependency/source/distribution work and original geometry,
boundary and recorded physical-data requirements remain separate gates.
