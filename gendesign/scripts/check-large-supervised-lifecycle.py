#!/usr/bin/env python3
"""Bounded in-process service lifecycle with two large research cases."""
import hashlib,json,os,re,resource,subprocess,tempfile,time
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks';build=Path('/tmp/gendesign-stage2-fresh-20261026/release');host=root/'.work/solidcraft/target/ci/examples/experimental_capture';service=build/'examples/research_tight_capture_multicase';worker=build/'gendesign-research-worker';launcher=build/'gendesign-research-launcher';replay=build/'examples/verify_research_boundary_replay';case=out/'native-six-nested2-uniform-case.json';LIMIT=4*1024**3

def sha(path):
 h=hashlib.sha256()
 with path.open('rb') as f:
  for block in iter(lambda:f.read(1024*1024),b''):h.update(block)
 return h.hexdigest()
def cap():resource.setrlimit(resource.RLIMIT_AS,(LIMIT,LIMIT))
bundle=out/'large-supervised-bundle-20261027'
if bundle.exists():raise ValueError('bundle destination already exists')
with tempfile.TemporaryDirectory(prefix='large-supervised-',dir=root/'.work') as d:
 p=Path(d);capture=p/'capture';host_result=json.loads(subprocess.run([host,capture],check=True,capture_output=True,text=True,timeout=90).stdout)
 env=os.environ.copy();env['TMPDIR']=str(p);env['GENDESIGN_RESEARCH_BUNDLE_DEST']=str(bundle);env['GENDESIGN_RESEARCH_LAUNCHER']=str(launcher);env['GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES']=str(2*1024**3)
 started=time.perf_counter();stamp=p/'service.time';run=subprocess.run(['/usr/bin/time','-v','-o',str(stamp),str(service),str(capture/'request.json'),str(case),str(worker),str(replay)],env=env,capture_output=True,text=True,timeout=900,preexec_fn=cap);elapsed=time.perf_counter()-started
 if run.returncode:raise RuntimeError(f'supervisor failed {run.returncode}: {run.stderr[-3000:]}\n{stamp.read_text()}')
 result=json.loads(run.stdout);match=re.search(r'Maximum resident set size \(kbytes\):\s*(\d+)',stamp.read_text())
 if not match:raise ValueError('missing peak memory')
 if result['nodes']!=131483 or result['elements']!=118272 or result['cases']!=['supplied-y','synthetic-z'] or not all(result[k] for k in ('supervised_publication','export_verified','field_ids_and_counts_verified','no_requests_reported')) or result['preflight_admitted'] is not False or result['qualification']!='research_only_unqualified' or result['source_surface_sha256']!=host_result['surface_sha256']:raise ValueError('lifecycle assertion failed')
 again=subprocess.run([str(replay),str(bundle)],capture_output=True,text=True,timeout=120)
 if again.returncode:raise RuntimeError(f'retained bundle replay failed: {again.stderr[-2000:]}')
 replay_result=json.loads(again.stdout)
 if replay_result['replay_status']!='no_requests_replayed':raise ValueError('retained replay scope differs')
 report={'bundle_manifest_sha256':sha(bundle/'manifest.json'),'retained_bundle_directory':str(bundle.relative_to(root)),'retained_bundle_replay_status':replay_result['replay_status'],'case_sha256':sha(case),'host_sha256':sha(host),'service_sha256':sha(service),'worker_sha256':sha(worker),'launcher_sha256':sha(launcher),'replay_sha256':sha(replay),'script_sha256':sha(Path(__file__)),'worker_limit_bytes':2*1024**3,'supervisor_limit_bytes':LIMIT,'wall_seconds':elapsed,'peak_rss_kib':int(match.group(1)),'peak_rss_scope':'GNU time command and waited children; not isolated supervisor RSS','host':host_result,'result':result,'passed':True,'qualification':'research_only_unqualified','limitations':['in-process service with separate worker, no socket or desktop','two cases use synthetic material and independently supplied unqualified mesh and loads','boundary requests absent; replay checks bundle integrity and declares this scope','RLIMIT_AS is per-process virtual memory, not a sandbox or aggregate bound','one run on one host; not a production performance or qualification claim']}
 (out/'large-supervised-retained-lifecycle-20261027.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
