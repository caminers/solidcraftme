#!/usr/bin/env python3
"""Compare two clean offline release builds on this host, not an independent supply-chain audit."""
import argparse,hashlib,json,os,platform,subprocess,tempfile,time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--work-dir',type=Path,default=ROOT/'.work');args=p.parse_args();OUT=args.output
if OUT.exists():raise ValueError('output already exists')
paths=[ROOT/'Cargo.lock',ROOT/'Cargo.toml']+sorted(p for top in ['crates','apps'] for p in (ROOT/top).rglob('*') if p.is_file() and (p.name in ('Cargo.toml','build.rs') or p.suffix=='.rs'))
def sources():return {str(p.relative_to(ROOT)):sha(p) for p in paths}
initial=sources();record={'target':'x86_64-unknown-linux-gnu','scope':'two separate clean target directories on same machine and toolchain','command':'cargo build --locked --offline --release -p gendesign-cli -p gendesign-analysis --bins','source_sha256':initial,'cargo_version':subprocess.run(['cargo','--version'],check=True,capture_output=True,text=True).stdout.strip(),'rustc_version':subprocess.run(['rustc','--version'],check=True,capture_output=True,text=True).stdout.strip(),'platform':platform.platform(),'script_sha256':sha(Path(__file__)),'builds':[],'passed':False,'limitations':['same host, source checkout, toolchain and Cargo cache','does not cover host desktop, independent environments, dependency audit, service restart or physical qualification','research worker remains unqualified']}
def save():OUT.write_text(json.dumps(record,indent=2)+'\n')
with OUT.open('x') as f:json.dump(record,f,indent=2);f.write('\n')
with tempfile.TemporaryDirectory(prefix='gendesign-repro-',dir=args.work_dir) as d:
 for label in ('a','b'):
  target=Path(d)/label;env=os.environ.copy();env['CARGO_HOME']='/tmp/gendesign-cargo';env['CARGO_TARGET_DIR']=str(target)
  start=time.monotonic();p=subprocess.run(['cargo','build','--locked','--offline','--release','-p','gendesign-cli','-p','gendesign-analysis','--bins'],cwd=ROOT,env=env,capture_output=True,text=True,timeout=600)
  result={'label':label,'exit_code':p.returncode,'elapsed_seconds':time.monotonic()-start}
  if p.returncode:result['stderr_tail']=p.stderr[-4000:]
  else:result['artifacts']={name:{'sha256':sha(target/'release'/name),'bytes':(target/'release'/name).stat().st_size} for name in ('gendesign','gendesign-research-worker','gendesign-research-launcher')}
  record['builds'].append(result);save();print(json.dumps(result),flush=True)
  if p.returncode:break
 record['source_unchanged']=sources()==initial
 record['passed']=len(record['builds'])==2 and all(x['exit_code']==0 for x in record['builds']) and record['source_unchanged'] and record['builds'][0]['artifacts']==record['builds'][1]['artifacts']
 save()
if not record['passed']:raise SystemExit('reproducibility check did not pass')
