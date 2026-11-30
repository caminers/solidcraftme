#!/usr/bin/env python3
"""Lay out a scratch checkout that rebuilds the SolidCraft host at an old pin.

Why this exists: the host tree has no pin of its own. It depends on
`../../crates/contracts` (and artifacts, service) by path, and stamps every
capture with `gendesign_contracts::HOST_COMMIT`. A host tree rebuilt next to
the current workspace therefore claims the *current* pin whatever geometry
kernel it contains, and the service accepts it. A host tree's claimed pin is
only as good as the contracts crate it was built against.

The saved pre-reconcile `crates/contracts/src/lib.rs` alone does not build with
today's service (it lacks the generation contracts added since). This script
uses the minimal recipe instead: a copy of the *current* gendesign workspace
with only the `HOST_COMMIT` constant set to the old pin, plus a copy of the old
host tree placed so its `../../crates` paths resolve to that copy:

    DEST/Cargo.toml, Cargo.lock, crates/, apps/     current workspace, old HOST_COMMIT
    DEST/crates/service/testdata/analysis-capture.json   old fixture (old host_commit)
    DEST/.work/solidcraft-<short>/                   old host tree (copy)

Two edits to the old host tree, both forced by additions to the gendesign
side since the pin and neither touching geometry or capture: examples and
tests that build a `Study` literal get `generation: None` (optional, not
serialized when None), and `apps/study_client.rs` accepts the service's
`generation_available: true` (the same change the M4 integration made).

Usage:
    python3 scripts/prepare-old-pin-workspace.py --dest DIR \
        [--host .work/solidcraft-before-reconcile-20261104] \
        [--commit 506f79c0922c1c25d0b3159f2b42485a1f2bccdb]

DEST must not exist. Nothing outside DEST is changed. Then build there:

    cd DEST && cargo build -p gendesign-cli                     # service at the old pin
    cd DEST/.work/solidcraft-<short> && cargo build --profile ci -p solidcraft-engine \
        --example study_workflow                                 # host at the old pin
    python3 DEST/scripts/test-host.py \
        --example DEST/.work/solidcraft-<short>/target/ci/examples/study_workflow --output OUT

The host build is large (tens of GB of target/). Evidence that also depends on
gendesign algorithm changes made after the pin (not just the stamp) may still
differ; this recipe restores the pin, not every line of old gendesign code.
"""
import argparse
import re
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OLD_COMMIT = "506f79c0922c1c25d0b3159f2b42485a1f2bccdb"
OLD_HOST = ROOT / ".work/solidcraft-before-reconcile-20261104"
OLD_FIXTURE = ROOT / ".work/reconcile-20261104/previous-integration/service-testdata/analysis-capture.json"
IGNORE = shutil.ignore_patterns("target", ".git", "__pycache__")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--dest", required=True, type=Path)
    ap.add_argument("--host", type=Path, default=OLD_HOST)
    ap.add_argument("--commit", default=OLD_COMMIT)
    a = ap.parse_args()
    dest = a.dest.resolve()
    if dest.exists():
        print(f"refusing: {dest} exists", file=sys.stderr)
        return 2
    if not re.fullmatch(r"[0-9a-f]{40}", a.commit):
        print("refusing: --commit must be a full 40-hex commit", file=sys.stderr)
        return 2
    host = a.host.resolve()
    if not (host / "Cargo.toml").is_file():
        print(f"refusing: {host} is not a host tree", file=sys.stderr)
        return 2
    if "../../crates/contracts" not in (host / "Cargo.toml").read_text():
        print("refusing: host tree does not depend on ../../crates/contracts", file=sys.stderr)
        return 2

    dest.mkdir(parents=True)
    for f in ["Cargo.toml", "Cargo.lock"]:
        shutil.copy2(ROOT / f, dest / f)
    for d in ["crates", "apps"]:
        shutil.copytree(ROOT / d, dest / d, ignore=IGNORE)
    # The headless host lifecycle check resolves its service binary from its
    # own location, so a copy here drives the old-pin service.
    (dest / "scripts").mkdir()
    shutil.copy2(ROOT / "scripts/test-host.py", dest / "scripts/test-host.py")

    lib = dest / "crates/contracts/src/lib.rs"
    text = lib.read_text()
    new, n = re.subn(
        r'pub const HOST_COMMIT: &str = "[0-9a-f]{40}";',
        f'pub const HOST_COMMIT: &str = "{a.commit}";',
        text,
    )
    if n != 1:
        print("refusing: HOST_COMMIT constant not found exactly once", file=sys.stderr)
        return 1
    lib.write_text(new)

    fixture = dest / "crates/service/testdata/analysis-capture.json"
    if a.commit == OLD_COMMIT and OLD_FIXTURE.is_file():
        shutil.copy2(OLD_FIXTURE, fixture)
    else:
        t = fixture.read_text()
        fixture.write_text(re.sub(r'"host_commit":"[0-9a-f]{40}"', f'"host_commit":"{a.commit}"', t))

    tree = dest / ".work" / f"solidcraft-{a.commit[:8]}"
    shutil.copytree(host, tree, symlinks=True, ignore=IGNORE)

    # Study gained an optional `generation` field (M4, serde default and skipped
    # when None, so captures serialize as before). Old host examples build a
    # Study literal without it; add `generation: None` there, nothing else.
    patched = []
    for f in sorted(tree.glob("crates/*/examples/*.rs")) + sorted(tree.glob("crates/*/tests/*.rs")):
        text = f.read_text()
        if "generation:" in text:
            continue
        new_text, n = re.subn(
            r"^(\s*)let study = Study \{\n",
            lambda m: f"{m.group(0)}{m.group(1)}    generation: None,\n",
            text,
            flags=re.M,
        )
        if n:
            f.write_text(new_text)
            patched.append(str(f.relative_to(tree)))
    print(f"added `generation: None` to the Study literal in {len(patched)} files:")
    for f in patched:
        print(f"  {f}")
    # Today's service reports generation_available: true (M4); the old client
    # insisted on false. Accept any boolean, as the M4 integration does.
    client = tree / "apps/study_client.rs"
    if client.is_file():
        text = client.read_text()
        old = 'capabilities["generation_available"] != false'
        n = text.count(old)
        client.write_text(text.replace(old, '!capabilities["generation_available"].is_boolean()'))
        print(f"apps/study_client.rs: accepted generation_available true ({n} checks)")

    print(f"workspace: {dest} (HOST_COMMIT = {a.commit})")
    print(f"host tree: {tree}")
    print(f"  cd {dest} && cargo build -p gendesign-cli")
    print(f"  cd {tree} && cargo build --profile ci -p solidcraft-gendesign-client --example study_workflow")
    print(f"  python3 {dest}/scripts/test-host.py --example {tree}/target/ci/examples/study_workflow --output OUT")
    return 0


if __name__ == "__main__":
    sys.exit(main())
