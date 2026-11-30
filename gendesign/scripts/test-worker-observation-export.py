#!/usr/bin/env python3
"""Verify an exported worker path observation and refusal of malformed claims."""
import argparse
import hashlib
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
def sha(path): return hashlib.sha256(path.read_bytes()).hexdigest()
def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('bundle','worker','cli','output'): p.add_argument('--'+name,type=Path,required=True)
    p.add_argument('--case',default='service')
    a=p.parse_args()
    if a.output.exists() or a.output.is_symlink(): raise ValueError('OUTPUT_EXISTS')
    manifest=json.loads((a.bundle/'manifest.json').read_bytes()); obs=manifest['result']['worker_path_observation']
    if obs != {'status':'observed_prelaunch_path','sha256':sha(a.worker),'bytes':a.worker.stat().st_size,'authenticated':False}: raise ValueError('OBSERVATION_MISMATCH')
    results=[]
    with tempfile.TemporaryDirectory(prefix='worker-observation-export-',dir=ROOT/'.work') as tmp:
        bundle=Path(tmp)/'bundle';shutil.copytree(a.bundle,bundle)
        def check(label,observation,accept):
            candidate=json.loads(json.dumps(manifest))
            if observation == 'missing': candidate['result'].pop('worker_path_observation')
            else: candidate['result']['worker_path_observation']=observation
            (bundle/'manifest.json').write_text(json.dumps(candidate,separators=(',',':')))
            run=subprocess.run([str(a.cli.resolve()),'inspect-research-summary',str(bundle),a.case],capture_output=True,text=True,timeout=120)
            if (run.returncode==0)!=accept or (not accept and 'WORKER_OBSERVATION_INVALID' not in run.stderr): raise ValueError(label+': '+run.stderr)
            if accept:
                summary=json.loads(run.stdout)
                expected='not_recorded' if observation == 'missing' else observation['status']
                if summary.get('worker_observation_status') != expected or summary.get('worker_path_observation') != (None if observation == 'missing' else observation): raise ValueError(label+': SUMMARY_OBSERVATION_MISMATCH')
            results.append({'case':label,'accepted':accept,'exit_code':run.returncode,'stderr':run.stderr.strip()})
        check('observed',obs,True)
        check('legacy_missing','missing',True)
        check('unavailable',{'status':'unavailable','authenticated':False},True)
        check('forged_authenticated',dict(obs,authenticated=True),False)
        check('malformed_digest',dict(obs,sha256='g'*64),False)
        check('unknown_field',dict(obs,executable_verified=True),False)
        check('explicit_null',None,False)
        check('empty_object',{},False)
    receipt={'status':'passed','qualification':'research_only_unqualified','observation':obs,'manifest_sha256':sha(a.bundle/'manifest.json'),'cli_sha256':sha(a.cli),'script_sha256':sha(Path(__file__)),'cases':results,'limitations':['untrusted prelaunch observation, not proof of executed code','valid-looking observation can be modified in an unauthenticated bundle','launcher and dynamic dependencies not identified','synthetic in-process lifecycle']}
    a.output.write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
if __name__=='__main__':main()
