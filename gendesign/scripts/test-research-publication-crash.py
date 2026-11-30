#!/usr/bin/env python3
"""Crash an in-process research service at its uncommitted publication boundary."""
import hashlib
import json
import os
import sqlite3
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
HELPER = ROOT / 'target/debug/examples/research_crash_helper'
WORKER = ROOT / 'target/debug/examples/experimental_multicase_direct'
EXPORT = ROOT / 'outputs/stage1-acceptance-host/exact-export'
OUTPUT = ROOT / 'outputs/stage2-benchmarks/research-publication-crash.json'


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    with tempfile.TemporaryDirectory(prefix='gendesign-publication-crash-') as temp:
        root = Path(temp) / 'service'
        marker = Path(temp) / 'publication.json'
        env = dict(os.environ, GENDESIGN_TEST_RESEARCH_PUBLICATION_READY=str(marker))
        process = subprocess.Popen([str(HELPER), 'start', str(root), str(EXPORT), str(WORKER)], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        try:
            deadline = time.monotonic() + 20
            while True:
                if process.poll() is not None:
                    raise RuntimeError('service exited before checkpoint: ' + process.stderr.read())
                try:
                    checkpoint = json.loads(marker.read_text())
                    break
                except (OSError, ValueError):
                    if time.monotonic() >= deadline:
                        raise TimeoutError('publication checkpoint not reached; build helper with test-hooks')
                    time.sleep(.01)
            db = root / 'catalog.sqlite'
            def snapshot():
                with sqlite3.connect(f'file:{db}?mode=ro', uri=True, timeout=3) as connection:
                    job = connection.execute('SELECT state, generation, result FROM research_jobs WHERE project=? AND id=?', (checkpoint['project'], checkpoint['job_id'])).fetchone()
                    refs = {row[0] for row in connection.execute('SELECT digest FROM refs WHERE project=?', (checkpoint['project'],))}
                return job, refs
            before, old_refs = snapshot()
            if before != ('running', checkpoint['generation'], None):
                raise RuntimeError(f'uncommitted result visible: {before}')
            new_digests = set(checkpoint['digests']) - old_refs
            if not new_digests or not all((root / 'blobs' / digest).is_file() for digest in new_digests):
                raise RuntimeError('expected staged unreferenced blobs')
            process.kill()
            process.wait(timeout=10)
            after, after_refs = snapshot()
            if after != before or after_refs != old_refs:
                raise RuntimeError('publication did not roll back')
            recovery_env = dict(os.environ)
            recovery_env.pop('GENDESIGN_TEST_RESEARCH_PUBLICATION_READY', None)
            recovered = subprocess.run([str(HELPER), 'recover', str(root), str(WORKER)], env=recovery_env, capture_output=True, text=True, timeout=40, check=True)
            recovery = json.loads(recovered.stdout)
            final, final_refs = snapshot()
            if final[0] != 'completed' or final[1] <= checkpoint['generation'] or final[2] is None or not (final_refs - old_refs):
                raise RuntimeError('retry did not atomically publish a later generation')
            receipt = {'qualification': 'research_only_unqualified', 'boundary': checkpoint['boundary'], 'old_generation': checkpoint['generation'], 'retry_generation': final[1], 'uncommitted_result_invisible': True, 'new_staged_blobs_unreferenced_before_crash': len(new_digests), 'transaction_rolled_back_after_process_kill': True, 'explicit_recovery_and_retry': recovery, 'retry_published': True, 'source_sha256': {str(p.relative_to(ROOT)): sha(p) for p in [Path(__file__).resolve(), ROOT/'crates/service/src/research_jobs.rs', ROOT/'crates/service/examples/research_crash_helper.rs', HELPER, WORKER]}, 'limitations': ['test-hooks build and controlled in-process service helper; no socket server or automatic startup recovery', 'synthetic unqualified mesh and material', 'crash after import and reference insertion, not during individual blob writes', 'staged unreferenced blobs remain; no reclamation demonstrated']}
            OUTPUT.write_text(json.dumps(receipt, indent=2) + '\n')
            print(json.dumps(receipt, indent=2))
        finally:
            if process.poll() is None:
                process.kill()
                process.wait(timeout=10)


if __name__ == '__main__':
    main()
