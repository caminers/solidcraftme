#!/usr/bin/env python3
"""Crash a controlled service process, reopen its DB, and clean its worker by pidfd."""
import argparse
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
parser=argparse.ArgumentParser();parser.add_argument('--output',type=Path,required=True);output=parser.parse_args().output
if output.exists():raise ValueError('DESTINATION_EXISTS')
with tempfile.TemporaryDirectory(prefix='gendesign-crash-recovery-') as td:
    root=Path(td); service=root/'service'; slow=ROOT/'target/debug/examples/guarded_sleep_worker'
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
                if not (pidpath.parent/'guard-ready').exists():raise ValueError('guard not ready')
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
        exited_after_crash=bool(poller.poll(10000))
        if not exited_after_crash:raise RuntimeError('guarded worker survived supervisor crash')
        recovered=subprocess.run([str(helper),'recover',str(service),str(direct)],capture_output=True,text=True,timeout=30)
        if recovered.returncode:raise RuntimeError(recovered.stderr)
        result=json.loads(recovered.stdout)
        if not poller.poll(0):raise RuntimeError('guarded worker unexpectedly alive after recovery')
        receipt={'actual_service_process_killed':True,'guarded_worker_exited_after_service_crash':exited_after_crash,'no_test_cleanup_needed':True,'recovered':result,'guarded_worker_sha256':sha(slow),'helper_sha256':sha(helper),'direct_worker_sha256':sha(direct),'service_source_sha256':sha(ROOT/'crates/service/src/lib.rs'),'helper_source_sha256':sha(ROOT/'crates/service/examples/research_crash_helper.rs'),'script_sha256':sha(Path(__file__)),'qualification':'research_only_unqualified','limitations':['controlled sleep worker, not live solver or crash during import','recovery explicitly invoked after opening; not automatic startup recovery','trusted guard-enabled direct worker only; descendants and privilege transitions not covered','Linux pidfd test; no other platforms validated']}
        with output.open('x') as f:f.write(json.dumps(receipt,indent=2)+'\n')
        print(json.dumps(receipt,indent=2))
    finally:
        if p.poll() is None:p.kill();p.wait(timeout=10)
        if pidfd is not None:
            try:signal.pidfd_send_signal(pidfd,signal.SIGKILL)
            except ProcessLookupError:pass
            os.close(pidfd)
