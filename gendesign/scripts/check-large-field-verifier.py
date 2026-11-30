#!/usr/bin/env python3
"""Bounded worker and retained-field verification on the research 2x mesh."""
import hashlib,json,resource,subprocess,tempfile,time,re
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks';case_path=out/'native-six-nested2-uniform-case.json';build=Path('/tmp/gendesign-stage2-fresh-20261026/release');worker=build/'examples/experimental_multicase_direct';verifier=build/'examples/verify_multicase';LIMIT=2*1024**3

def sha(path):
 h=hashlib.sha256()
 with path.open('rb') as f:
  for chunk in iter(lambda:f.read(1024*1024),b''):h.update(chunk)
 return h.hexdigest()
def limit():resource.setrlimit(resource.RLIMIT_AS,(LIMIT,LIMIT))
def run(args,stamp):
 start=time.perf_counter();p=subprocess.run(['/usr/bin/time','-v','-o',str(stamp),*map(str,args)],capture_output=True,text=True,timeout=900,preexec_fn=limit);elapsed=time.perf_counter()-start
 if p.returncode:raise RuntimeError(f'process failed {p.returncode}: {p.stderr[-2000:]}\n{stamp.read_text()}')
 match=re.search(r'Maximum resident set size \(kbytes\):\s*(\d+)',stamp.read_text())
 if not match:raise ValueError('missing memory measurement')
 return p.stdout,elapsed,int(match.group(1))
artifact_dir=out/'large-field-verifier-artifacts-20261027'
if artifact_dir.exists():raise ValueError('artifact destination already exists')
case=json.loads(case_path.read_bytes());nodes=len(case['mesh']['nodes_m']);cells=len(case['mesh']['cells'])
if (nodes,cells)!=(131483,118272):raise ValueError('unexpected fixture')
req={'schema_version':1,'revision_id':'large-field-consistency-20261027','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':case['mesh'],'material':case['material'],'cases':[{'name':'bracket','constraints':case['constraints'],'forces':case['forces']}]}}
with tempfile.TemporaryDirectory(prefix='large-field-verifier-',dir=root/'.work') as d:
 p=Path(d);inp=p/'input.json';inp.write_text(json.dumps(req,separators=(',',':'),allow_nan=False));dest=p/'result'
 _,worker_time,worker_rss=run([worker,inp,dest],p/'worker.time')
 receipt_text,verify_time,verify_rss=run([verifier,dest,inp,sha(inp)],p/'verifier.time')
 receipt=json.loads(receipt_text)
 if receipt['qualification']!='research_only_unqualified' or len(receipt['cases'])!=1 or receipt['cases'][0]['case_id']!='bracket':raise ValueError('receipt identity mismatch')
 child=dest/'case-000';top=json.loads((child/'manifest.json').read_bytes());summary=json.loads((child/'summary.json').read_bytes())
 counts={}
 for name in ['displacement','reaction','strain','stress']:
  field=json.loads((child/f'{name}.manifest.json').read_bytes());counts[name]=field['record_count'];expected=nodes if name in ('displacement','reaction') else cells*8
  if field['record_count']!=expected:raise ValueError('record count mismatch')
 if summary['free_relative_residual']>1e-8:raise ValueError('residual exceeded')
 report={'case_sha256':sha(case_path),'request_sha256':sha(inp),'worker_sha256':sha(worker),'verifier_sha256':sha(verifier),'analysis_source_sha256':sha(root/'crates/analysis/src/fem.rs'),'verifier_source_sha256':sha(root/'crates/artifacts/src/research_multicase.rs'),'script_sha256':sha(Path(__file__)),'nodes':nodes,'elements':cells,'field_record_counts':counts,'worker_wall_seconds':worker_time,'worker_peak_rss_kib':worker_rss,'verifier_wall_seconds':verify_time,'verifier_peak_rss_kib':verify_rss,'address_space_limit_bytes':LIMIT,'worker_summary':summary,'result_manifest_sha256':sha(child/'manifest.json'),'retained_artifact_directory':str(artifact_dir.relative_to(root)),'passed':True,'qualification':'research_only_unqualified','limitations':['one observation on one host with a fixed synthetic case; timing not a general performance guarantee','direct worker and standalone verification, not service or full portable export lifecycle','both solvers and verification share element, material and quadrature assumptions','mesh, CAD mapping and physical material are unqualified']}
 (p/'report.json').write_text(json.dumps(report,indent=2)+'\n');p.rename(artifact_dir)
 (out/'large-field-verifier-retained-20261027.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
