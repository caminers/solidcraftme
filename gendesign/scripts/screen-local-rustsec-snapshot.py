#!/usr/bin/env python3
"""Conservative minimum-patched-version screen, not a RustSec audit."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]
VERSION = re.compile(r"^(\d+)\.(\d+)\.(\d+)$")
MINIMUM = re.compile(r"^>=\s*(\d+)\.(\d+)\.(\d+)$")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def git(db, *args):
    return subprocess.run(["git", "-C", str(db), *args], check=True,
                          capture_output=True, text=True).stdout.strip()


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--database", type=Path, required=True)
    p.add_argument("--inventory", type=Path, required=True)
    p.add_argument("--output", type=Path, required=True)
    p.add_argument("--upstream-head", type=Path,
                   help="preserved GitHub commit API response for an imported archive")
    args = p.parse_args()
    if args.output.exists():
        raise ValueError("output already exists")
    db = args.database.resolve()
    if git(db, "status", "--porcelain", "--untracked-files=all"):
        raise ValueError("advisory snapshot is modified")
    commit = git(db, "rev-parse", "HEAD")
    date = git(db, "show", "-s", "--format=%cI", commit)
    tree = git(db, "rev-parse", "HEAD^{tree}")
    upstream = None
    if args.upstream_head:
        head_raw = args.upstream_head.read_bytes()
        head = json.loads(head_raw)
        if head["commit"]["tree"]["sha"] != tree:
            raise ValueError("imported tree does not match upstream response")
        upstream = {"commit": head["sha"], "tree": tree,
                    "commit_date": head["commit"]["committer"]["date"],
                    "api_response_sha256": sha(head_raw),
                    "note": "local commit is a synthetic archive import; upstream tree was compared"}
    raw = args.inventory.read_bytes()
    inv = json.loads(raw)
    if inv["cargo_lock_sha256"] != sha((ROOT / "Cargo.lock").read_bytes()):
        raise ValueError("inventory does not match current lockfile")
    results = []
    packages = [p for p in inv["packages"] if p["source"]]
    for package in packages:
        match = VERSION.fullmatch(package["version"])
        version = tuple(map(int, match.groups())) if match else None
        directory = db / "crates" / package["name"]
        for path in sorted(directory.glob("*.md")):
            data = path.read_bytes()
            parts = data.decode("utf-8").split("```toml", 1)
            if len(parts) != 2 or "```" not in parts[1]:
                raise ValueError(f"unparseable advisory: {path}")
            advisory = tomllib.loads(parts[1].split("```", 1)[0])
            if advisory["advisory"]["package"] != package["name"]:
                raise ValueError(f"package mismatch: {path}")
            patched = advisory.get("versions", {}).get("patched", [])
            witnesses = []
            for requirement in patched:
                minimum = MINIMUM.fullmatch(requirement)
                if version is not None and minimum and version >= tuple(map(int, minimum.groups())):
                    witnesses.append(requirement)
            results.append({"package": package["name"], "version": package["version"],
                            "advisory": advisory["advisory"]["id"],
                            "advisory_sha256": sha(data), "patched_requirements": patched,
                            "screen": "minimum_patched_witness" if witnesses else "unresolved",
                            "witnesses": witnesses})
    if git(db, "rev-parse", "HEAD") != commit or git(db, "status", "--porcelain", "--untracked-files=all"):
        raise ValueError("advisory snapshot changed during screen")
    report = {"status": "partial_snapshot_screen_not_audit", "database_commit": commit,
              "database_commit_date": date, "database_tree": tree,
              "upstream": upstream, "inventory_sha256": sha(raw),
              "cargo_lock_sha256": inv["cargo_lock_sha256"],
              "script_sha256": sha(Path(__file__).read_bytes()),
              "target": inv["target"], "third_party_packages": len(packages),
              "advisory_records": results,
              "unresolved_count": sum(r["screen"] == "unresolved" for r in results),
              "limitations": ["snapshot is point-in-time; later advisories are not covered",
                  "only simple >= patched requirements are evaluated; all other cases remain unresolved",
                  "not cargo-audit; no reachability, withdrawn-record, or package-source assessment",
                  "inventory is a package-level normal/build graph, not a binary link inventory",
                  "excludes host, external solver, bundled C, operating system and non-Rust advisories"]}
    with args.output.open("x") as out:
        json.dump(report, out, indent=2)
        out.write("\n")
    print(json.dumps({"packages": len(packages), "records": len(results),
                      "unresolved": report["unresolved_count"], "commit": commit}))


if __name__ == "__main__":
    main()
