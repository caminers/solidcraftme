#!/usr/bin/env python3
"""Kill a test supervisor while the actual guarded Tet4 worker is running."""
import hashlib
import json
import os
import select
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path
root=Path(__file__).resolve().parents[1]
worker=root/'target/debug/examples/experimental_worker'
fixture=root/'outputs/stage2-benchmarks/tetra-0.0005-result.json'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
case=json.loads(fixture.read_bytes())['case']
request={'schema_version':1,'revision_id':'test-revision','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'case':case}
program='''import os,subprocess,sys,time\nenv=os.environ.copy();env["GENDESIGN_SUPERVISOR_PID"]=str(os.getpid())\np=subprocess.Popen([sys.argv[1],sys.argv[2],sys.argv[3]],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)\nprint(p.pid,flush=True)\ntime.sleep(60)\n'''
with tempfile.TemporaryDirectory(prefix='gendesign-tetra-crash-') as td:
    d=Path(td);inp=d/'input.json';inp.write_text(json.dumps(request,separators=(',',':')));out=d/'output'
    parent=subprocess.Popen([sys.executable,'-c',program,str(worker),str(inp),str(out)],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
    fd=None
    try:
        pid=int(parent.stdout.readline().strip());fd=os.pidfd_open(pid)
        ppid=next(line for line in Path(f'/proc/{pid}/status').read_text().splitlines() if line.startswith('PPid:')).split()[1]
        if int(ppid)!=parent.pid:raise RuntimeError('unexpected worker parent')
        poller=select.poll();poller.register(fd,select.POLLIN);deadline=time.monotonic()+30
        while not out.exists():
            if poller.poll(0):raise RuntimeError('worker exited before solving')
            if time.monotonic()>deadline:raise RuntimeError('worker did not begin')
            time.sleep(.02)
        if poller.poll(0):raise RuntimeError('worker finished before crash')
        parent.kill();parent.wait(timeout=10)
        if not poller.poll(10000):raise RuntimeError('worker survived parent crash')
        if (out/'manifest.json').exists():raise RuntimeError('unexpected completed manifest')
        receipt={'live_tetra_worker_exited_after_parent_crash':True,'no_completed_manifest':True,'worker_sha256':sha(worker),'source_fixture_sha256':sha(fixture),'qualification':'research_only_unqualified','limitations':['one Linux test case, guard-enabled direct worker only','does not cover crash during result import, descendants or PID namespace edge cases']}
        (root/'outputs/stage2-benchmarks/tetra-parent-crash.json').write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
    finally:
        if parent.poll() is None:parent.kill();parent.wait(timeout=10)
        if fd is not None:
            try:signal.pidfd_send_signal(fd,signal.SIGKILL)
            except ProcessLookupError:pass
            os.close(fd)
