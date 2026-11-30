#!/usr/bin/env python3
"""Exercise cooperative Linux worker address-space cap and inherited limits."""
import argparse,hashlib,json,os,resource,subprocess
from pathlib import Path
root=Path(__file__).resolve().parents[1];p=argparse.ArgumentParser();p.add_argument('--worker',type=Path,required=True);p.add_argument('--probe',type=Path,required=True);a=p.parse_args()
key='GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES';env=os.environ.copy();env[key]=str(128*1024*1024)
r=subprocess.run([a.probe],env=env,check=True,capture_output=True,text=True);normal=json.loads(r.stdout);assert normal['applied_bytes']==128*1024*1024 and normal['allocation_refused']
def inherited():resource.setrlimit(resource.RLIMIT_AS,(96*1024*1024,96*1024*1024))
r=subprocess.run([a.probe],env=env,preexec_fn=inherited,check=True,capture_output=True,text=True);lower=json.loads(r.stdout);assert lower['applied_bytes']==96*1024*1024 and lower['allocation_refused']
for value in ('invalid','0',str(65*1024**3)):
 bad=dict(env);bad[key]=value
 for program in (a.probe,a.worker):
  r=subprocess.run([program],env=bad,capture_output=True,text=True);assert r.returncode!=0 and 'RESEARCH_MEMORY_LIMIT_INVALID' in r.stderr
report={'requested_bytes':128*1024*1024,'inherited_bytes':96*1024*1024,'allocation_256mib_refused':True,'stricter_inherited_limit_preserved':True,'invalid_limits_refused_by_named_worker':True,'worker_sha256':hashlib.sha256(a.worker.read_bytes()).hexdigest(),'probe_sha256':hashlib.sha256(a.probe.read_bytes()).hexdigest(),'script_sha256':hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),'qualification':'research_only_unqualified','limitations':['cooperative named worker; another executable may ignore the variable','RLIMIT_AS is virtual address space, not a resident-memory or aggregate process limit','does not constrain supervisor, descendants, CPU or disk','no production qualification']}
(root/'outputs/stage2-benchmarks/research-memory-limit-20261026.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
