#!/usr/bin/env python3
"""Crash a controlled service process, reopen its DB, and clean its worker by pidfd."""
import hashlib
import json
import os
import select
import signal
import subprocess
import tempfile
import time
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
helper=ROOT/'target/debug/examples/research_crash_helper'
direct=ROOT/'target/debug/examples/experimental_multicase_direct'
export=ROOT/'outputs/stage1-acceptance-host/exact-export'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
with tempfile.TemporaryDirectory(prefix='gendesign-crash-recovery-') as td:
    root=Path(td); service=root/'service'; slow=root/'controlled-worker'
    slow.write_text('#!/bin/sh\nexec sleep 30\n');slow.chmod(0o700)
    p=subprocess.Popen([str(helper),'start',str(service),str(export),str(slow)],stdout=subprocess.DEVNULL,stderr=subprocess.PIPE,text=True)
    pidfd=None
    try:
        deadline=time.monotonic()+10
        while True:
            if p.poll() is not None:raise RuntimeError('service exited early: '+p.stderr.read())
            try:
                meta=json.loads((service/'crash-test-meta.json').read_text())
                pidpath=service/'research-attempts'/meta['job']/'1/worker.pid'
                pid=int(pidpath.read_text())
                break
            except (OSError,ValueError,KeyError):
                if time.monotonic()>deadline:raise RuntimeError('controlled child not started')
                time.sleep(0.01)
        pidfd=os.pidfd_open(pid)
        parent=next(line for line in Path(f'/proc/{pid}/status').read_text().splitlines() if line.startswith('PPid:')).split()[1]
        if int(parent)!=p.pid:raise RuntimeError('pid does not belong to test service')
        poller=select.poll();poller.register(pidfd,select.POLLIN)
        if poller.poll(0):raise RuntimeError('controlled worker already exited')
        p.kill();p.wait(timeout=10)
        worker_survived_crash=not bool(poller.poll(0))
        if not worker_survived_crash:raise RuntimeError('controlled worker did not survive crash; test cannot show orphan handling')
        recovered=subprocess.run([str(helper),'recover',str(service),str(direct)],capture_output=True,text=True,timeout=30)
        if recovered.returncode:raise RuntimeError(recovered.stderr)
        result=json.loads(recovered.stdout)
        still_alive_after_recovery=not bool(poller.poll(0))
        if not still_alive_after_recovery:raise RuntimeError('worker exited before orphan observation')
        signal.pidfd_send_signal(pidfd,signal.SIGKILL)
        if not poller.poll(10000):raise RuntimeError('controlled worker did not exit after cleanup')
        receipt={'actual_service_process_killed':True,'old_worker_survived_service_crash':worker_survived_crash,'old_worker_still_alive_after_recovery':still_alive_after_recovery,'old_worker_terminated_by_test_pidfd':True,'recovered':result,'helper_sha256':sha(helper),'direct_worker_sha256':sha(direct),'qualification':'research_only_unqualified','limitations':['controlled sleep worker, not live solver or crash during import','recovery explicitly invoked after opening; not automatic startup recovery','orphan worker requires test cleanup; application does not reclaim it','Linux pidfd test; no other platforms validated']}
        (ROOT/'outputs/stage2-benchmarks/research-real-crash-recovery.json').write_text(json.dumps(receipt,indent=2)+'\n')
        print(json.dumps(receipt,indent=2))
    finally:
        if p.poll() is None:p.kill();p.wait(timeout=10)
        if pidfd is not None:
            try:signal.pidfd_send_signal(pidfd,signal.SIGKILL)
            except ProcessLookupError:pass
            os.close(pidfd)
