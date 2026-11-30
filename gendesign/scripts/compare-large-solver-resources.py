#!/usr/bin/env python3
"""Repeated, unqualified Rust/MFEM comparison of one frozen research mesh."""
import hashlib,json,math,platform,resource,statistics,subprocess,tempfile,time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';CASE=OUT/'native-six-relaxed-load-count-2x-case.json';PRIOR=OUT/'relaxed-load-count-response.json';RUST=Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/hex_block_probe');MFEM=Path('/tmp/stage2-mfem-equilibrium');LIMIT=2*1024**3;DEST=OUT/'large-solver-resource-comparison.json'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
def cap():resource.setrlimit(resource.RLIMIT_AS,(LIMIT,LIMIT))
def timed(cmd,path):
 start=time.perf_counter()
 try:
  p=subprocess.run(['/usr/bin/time','-f','%M','-o',str(path),*map(str,cmd)],capture_output=True,text=True,timeout=360,preexec_fn=cap)
 except subprocess.TimeoutExpired as e:return {'status':'timeout','elapsed_seconds':time.perf_counter()-start,'error':str(e)},None
 result={'status':'passed' if p.returncode==0 else 'failed','exit_code':p.returncode,'elapsed_seconds':time.perf_counter()-start,'peak_rss_kib':int(path.read_text().splitlines()[-1]) if path.exists() and path.read_text().splitlines()[-1].isdigit() else None}
 if p.returncode:result['stderr_tail']=p.stderr[-2000:]
 return result,p.stdout
prior=json.loads(PRIOR.read_bytes())
if sha(CASE)!=prior['candidate_sha256'] or sha(MFEM)!=prior['mfem_executable_sha256']:raise SystemExit('fixture or MFEM identity mismatch')
report={'case_sha256':sha(CASE),'prior_receipt_sha256':sha(PRIOR),'rust_sha256':sha(RUST),'mfem_sha256':sha(MFEM),'rust_source_sha256':sha(ROOT/'crates/analysis/src/fem.rs'),'mfem_source_sha256':sha(ROOT/'benchmarks/mfem_hex_equilibrium.cpp'),'script_sha256':sha(Path(__file__)),'platform':platform.platform(),'address_space_limit_bytes':LIMIT,'per_process_timeout_seconds':360,'repetitions':3,'runs':[],'passed':False,'qualification':'research_only_unqualified','limitations':['different output formats and output costs','one previously examined mesh and uncontrolled system load','same discrete inputs, no CAD, calibration, packaging or cancellation qualification']}
def save():DEST.write_text(json.dumps(report,indent=2)+'\n')
save()
with tempfile.TemporaryDirectory(prefix='gendesign-large-resource-') as d:
 t=Path(d);mi=t/'case.in';subprocess.run(['python3',str(ROOT/'scripts/prepare-mfem-hex.py'),str(CASE),str(mi)],check=True)
 report['mfem_input_sha256']=sha(mi)
 if sha(mi)!=prior['mfem_input_sha256']:raise SystemExit('MFEM input identity mismatch')
 for i in range(3):
  result={'index':i,'order':['rust','mfem'] if i%2==0 else ['mfem','rust']};ru=t/f'rust-{i}.json';mu=t/f'mfem-{i}.txt';outputs={}
  for name in result['order']:
   args=[RUST,CASE,ru] if name=='rust' else [MFEM,mi,mu]
   result[name],outputs[name]=timed(args,t/f'{name}-{i}.time')
   if result[name]['status']!='passed':break
  if all(name in result and result[name]['status']=='passed' for name in ('rust','mfem')):
   r=json.loads(ru.read_bytes());m=json.loads(outputs['mfem']);u=[v for node in r['displacement_m'] for v in node];v=[float(x) for x in mu.read_text().split()]
   if len(u)!=len(v) or len(u)!=3*r['nodes']:raise ValueError('displacement shape mismatch')
   norm=math.sqrt(sum(x*x for x in v));work=abs(m['applied_work_j'])
   if norm<=1e-12 or work<=1e-12:raise ValueError('reference scale too small')
   result['metrics']={'displacement_relative_l2':math.sqrt(sum((a-b)**2 for a,b in zip(u,v)))/norm,'work_relative_error':abs(r['applied_work_j']-m['applied_work_j'])/work,'rust_residual':r['free_relative_residual'],'mfem_residual':m['original_free_relative_residual']}
   result['passed']=all(result['metrics'][k]<=1e-6 for k in ('displacement_relative_l2','work_relative_error')) and all(result['metrics'][k]<=1e-8 for k in ('rust_residual','mfem_residual'))
  else:result['passed']=False
  report['runs'].append(result);save();print(json.dumps(result,sort_keys=True),flush=True)
  if not result['passed']:break
 report['passed']=len(report['runs'])==3 and all(r['passed'] for r in report['runs'])
 if report['passed']:
  report['summary']={name:{'median_elapsed_seconds':statistics.median(r[name]['elapsed_seconds'] for r in report['runs']),'median_peak_rss_kib':statistics.median(r[name]['peak_rss_kib'] for r in report['runs'])} for name in ('rust','mfem')}
 save()
if not report['passed']:raise SystemExit('large comparison did not pass')
