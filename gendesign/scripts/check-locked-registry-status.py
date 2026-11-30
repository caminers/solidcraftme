#!/usr/bin/env python3
"""Retain live crates.io index evidence for every registry package in supplied locks."""
import argparse
import concurrent.futures
import datetime
import hashlib
import json
from pathlib import Path
import re
import tomllib
import urllib.request


def sha(data):
    return hashlib.sha256(data).hexdigest()


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate JSON key")
        result[key] = value
    return result


def selected_rows(data, name, wanted):
    rows = {}
    for line in data.splitlines():
        row = json.loads(line, object_pairs_hook=unique_object)
        if not isinstance(row, dict) or row.get("name", "").lower() != name:
            raise ValueError("index package name mismatch")
        version = row.get("vers")
        if version in wanted:
            if version in rows or type(row.get("yanked")) is not bool:
                raise ValueError("duplicate version or missing boolean yank status")
            if row.get("cksum") != wanted[version]:
                raise ValueError("locked checksum does not match live index")
            rows[version] = {"checksum": row["cksum"], "yanked": row["yanked"]}
    if set(rows) != set(wanted):
        raise ValueError("locked version missing from index")
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lock", type=Path, action="append", required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    output = args.output.resolve()
    locks, wanted = {}, {}
    for lock in args.lock:
        lock = lock.resolve()
        raw = lock.read_bytes()
        packages = []
        for package in tomllib.loads(raw.decode())["package"]:
            source = package.get("source")
            if source is None:
                continue
            if source != "registry+https://github.com/rust-lang/crates.io-index":
                raise ValueError("unsupported dependency source")
            name, version, checksum = (package[k] for k in ("name", "version", "checksum"))
            if not re.fullmatch(r"[a-z][a-z0-9_-]{0,63}", name) or not re.fullmatch(r"[0-9a-f]{64}", checksum):
                raise ValueError("invalid package name or checksum")
            previous = wanted.setdefault(name, {}).setdefault(version, checksum)
            if previous != checksum:
                raise ValueError("conflicting lock checksums")
            packages.append({"name": name, "version": version, "checksum": checksum})
        locks[str(lock)] = {"sha256": sha(raw), "registry_packages": packages}
    output.mkdir(parents=True, exist_ok=False)
    (output / "index").mkdir()
    report = {"status": "running", "started_at_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
              "script_sha256": sha(Path(__file__).read_bytes()), "locks": locks, "index": {}, "errors": {}}

    def fetch(name):
        prefix = "1" if len(name) == 1 else "2" if len(name) == 2 else "3/" + name[0] if len(name) == 3 else name[:2] + "/" + name[2:4]
        url = "https://index.crates.io/" + prefix + "/" + name
        request = urllib.request.Request(url, headers={"User-Agent": "gendesign-stage2-lock-review/1.0"})
        with urllib.request.urlopen(request, timeout=30) as response:
            if response.status != 200 or response.url != url:
                raise ValueError("unexpected HTTP response or redirect")
            data = response.read(32 * 1024 * 1024 + 1)
            if len(data) > 32 * 1024 * 1024:
                raise ValueError("index response exceeds limit")
            headers = dict(response.headers.items())
        (output / "index" / name).write_bytes(data)
        rows = selected_rows(data, name, wanted[name])
        return {"url": url, "response_headers": headers, "retrieved_at_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
                "sha256": sha(data), "bytes": len(data), "selected_versions": rows}

    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        jobs = {pool.submit(fetch, name): name for name in sorted(wanted)}
        for future in concurrent.futures.as_completed(jobs):
            name = jobs[future]
            try:
                report["index"][name] = future.result()
            except Exception as error:
                report["errors"][name] = str(error)
            (output / "receipt.json").write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
    unchanged = all(sha(Path(lock).read_bytes()) == record["sha256"] for lock, record in locks.items())
    report["locks_unchanged"] = unchanged
    report["status"] = "complete" if not report["errors"] and unchanged else "incomplete"
    report["yanked"] = [{"name": name, "version": version} for name, record in sorted(report["index"].items())
                         for version, row in record["selected_versions"].items() if row["yanked"]]
    report["finished_at_utc"] = datetime.datetime.now(datetime.timezone.utc).isoformat()
    report["scope"] = "Point-in-time published registry status and locked checksums; not security, licensing or package availability approval."
    (output / "receipt.json").write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
    print(json.dumps({"status": report["status"], "packages": len(report["index"]), "errors": report["errors"], "yanked": report["yanked"]}))
    return 0 if report["status"] == "complete" else 1


if __name__ == "__main__":
    raise SystemExit(main())
