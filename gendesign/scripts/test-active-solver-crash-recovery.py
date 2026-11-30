#!/usr/bin/env python3
"""Kill a service during an actual synthetic solve and explicitly recover it."""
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
HELPER=ROOT/'target/debug/examples/research_crash_helper'
WORKER=ROOT/'target/release/gendesign-research-worker'
CAPTURE=ROOT/'outputs/stage1-acceptance-host/exact-export'
CASE=ROOT/'outputs/stage2-benchmarks/native-six-relaxed-load-count-2x-case.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()

def main():
    parser=argparse.ArgumentParser();parser.add_argument('--output',type=Path,required=True);parser.add_argument('--bundle',type=Path,required=True);parser.add_argument('--require-cell-injectivity',action='store_true');parser.add_argument('--case',type=Path,default=CASE);a=parser.parse_args()
    if a.output.exists() or a.bundle.exists():raise ValueError('DESTINATION_EXISTS')
    with tempfile.TemporaryDirectory(prefix='active-crash-',dir=ROOT/'.work') as tmp:
        service=Path(tmp)/'service';env=os.environ.copy();env['GENDESIGN_TEST_CRASH_CASE']=str(a.case.resolve());env['TMPDIR']=str(ROOT/'.work')
        if a.require_cell_injectivity:env['GENDESIGN_TEST_REQUIRE_CELL_INJECTIVITY']='1'
        p=subprocess.Popen([str(HELPER),'start',str(service),str(CAPTURE),str(WORKER)],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE,text=True)
        pidfd=None
        try:
            deadline=time.monotonic()+240
            while True:
                if p.poll() is not None:raise ValueError('SERVICE_EXITED: '+p.stderr.read())
                try:
                    meta=json.loads((service/'crash-test-meta.json').read_text());attempt=service/'research-attempts'/meta['job']/'1';pid=int((attempt/'worker.pid').read_text())
                    if not (attempt/'output/case-000').is_dir() or (attempt/'output/case-000/manifest.json').exists():raise ValueError('NOT_IN_ACTIVE_CASE')
                    break
                except (OSError,ValueError,KeyError):
                    if time.monotonic()>deadline:raise TimeoutError('ACTIVE_SOLVE_NOT_REACHED')
                    time.sleep(.01)
            pidfd=os.pidfd_open(pid);poller=select.poll();poller.register(pidfd,select.POLLIN)
            parent=int(next(line for line in Path(f'/proc/{pid}/status').read_text().splitlines() if line.startswith('PPid:')).split()[1])
            if parent!=p.pid or poller.poll(0):raise ValueError('WORKER_IDENTITY_INVALID')
            p.kill();p.wait(timeout=10)
            if not poller.poll(10000):raise ValueError('WORKER_SURVIVED_CRASH')
            env['GENDESIGN_TEST_CRASH_RECOVERY_BUNDLE']=str(a.bundle.resolve())
            recovered=subprocess.run([str(HELPER),'recover',str(service),str(WORKER)],env=env,capture_output=True,text=True,timeout=600,check=True)
            result=json.loads(recovered.stdout)
            if not all(result[k] for k in ('running_before_explicit_recovery','recovery_interrupted_and_incremented_generation','old_publication_refused','restart_reason_retained_after_retry','new_attempt_completed','bundle_verified')):raise ValueError('RECOVERY_FAILED')
            if a.require_cell_injectivity:
                manifest=json.loads((a.bundle/'manifest.json').read_text())
                for key in ('base_input_sha256','attempt_input_sha256'):
                    blob=a.bundle/'blobs'/manifest[key]
                    if sha(blob)!=manifest[key] or json.loads(blob.read_text()).get('mesh_screen_policy',{}).get('require_cell_injectivity') is not True:
                        raise ValueError('FROZEN_CELL_POLICY_MISSING_OR_CORRUPT')
            receipt={'status':'passed','cell_injectivity_required':a.require_cell_injectivity,'actual_service_killed':True,'actual_guarded_worker_exited':True,'result':result,'case_sha256':sha(a.case),'worker_sha256':sha(WORKER),'helper_sha256':sha(HELPER),'helper_source_sha256':sha(ROOT/'crates/service/examples/research_crash_helper.rs'),'service_source_sha256':sha(ROOT/'crates/service/src/lib.rs'),'bundle_manifest_sha256':sha(a.bundle/'manifest.json'),'script_sha256':sha(Path(__file__)),'limitations':['controlled Linux process kill, not power-loss','explicit in-process recovery, not socket-server startup','case directory marks solve entry, not a specific iteration','guard covers trusted direct worker, not descendants','synthetic mesh and material are not qualified against captured geometry']}
            with a.output.open('x') as f:json.dump(receipt,f,indent=2,allow_nan=False);f.write('\n')
            print(json.dumps(receipt,indent=2))
        finally:
            if p.poll() is None:p.kill();p.wait(timeout=10)
            if pidfd is not None:
                try:signal.pidfd_send_signal(pidfd,signal.SIGKILL)
                except ProcessLookupError:pass
                os.close(pidfd)
if __name__=='__main__':main()
