#!/usr/bin/env python3
"""Read public GitHub refs and report fork/pinned-host drift; never merge or push."""
import argparse
import datetime
import json
from pathlib import Path
import urllib.request

ROOT = Path(__file__).resolve().parents[1]


def get(path):
    request = urllib.request.Request(
        "https://api.github.com/repos/" + path,
        headers={"User-Agent": "gendesign-upstream-check", "Accept": "application/vnd.github+json"},
    )
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    receipt = json.loads((ROOT / "integrations/solidcraft/receipt.json").read_text())
    upstream = get("tangency-labs/solidcraft/branches/main")["commit"]["sha"]
    fork = get("caminers/solidcraftme/branches/main")["commit"]["sha"]
    comparisons = {}
    for label, revision in (("fork_to_upstream", fork), ("pinned_to_upstream", receipt["host_commit"])):
        data = get(f"tangency-labs/solidcraft/compare/{revision}...{upstream}")
        comparisons[label] = {key: data[key] for key in ("status", "ahead_by", "behind_by", "html_url")}
    report = {
        "checked_at_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "fork_main": fork,
        "upstream_main": upstream,
        "pinned_host": receipt["host_commit"],
        "fork_sync_needed": comparisons["fork_to_upstream"]["ahead_by"] > 0,
        "fork_only_commits": comparisons["fork_to_upstream"]["behind_by"],
        "pinned_host_update_needed": receipt["host_commit"] != upstream,
        "comparisons": comparisons,
        "policy": "Inspect drift daily; reconcile and validate integration before changing pins. No automatic merges.",
    }
    rendered = json.dumps(report, indent=2) + "\n"
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(rendered)
    print(rendered, end="")


if __name__ == "__main__":
    main()
