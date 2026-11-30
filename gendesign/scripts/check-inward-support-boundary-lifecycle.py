#!/usr/bin/env python3
"""Run refined captured boundary requests through compact research lifecycle."""
import contextlib,hashlib,io,json,os,re,resource,runpy,subprocess,tempfile,time
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks';build=Path('/tmp/gendesign-stage2-fresh-20261026/release');host=root/'.work/solidcraft/target/ci/examples/experimental_capture';service=build/'examples/research_compact_large_boundaries';worker=build/'gendesign-research-worker';launcher=build/'gendesign-research-launcher';replay=build/'examples/verify_research_boundary_replay';coarse_path=out/'native-six-uniform-overlap-case.json';fine_path=out/'native-six-support-boundary-inward-2x-case.json';bundle=out/'inward-support-boundary-bundle-20261027';LIMIT=4*1024**3
if bundle.exists():raise ValueError('bundle already exists')
def sha(path):
 h=hashlib.sha256()
 with path.open('rb') as f:
  for block in iter(lambda:f.read(1024*1024),b''):h.update(block)
 return h.hexdigest()
def cap():resource.setrlimit(resource.RLIMIT_AS,(LIMIT,LIMIT))
with contextlib.redirect_stdout(io.StringIO()):
 native=runpy.run_path(str(root/'scripts/inspect-native-six-boundary.py'));refiner=runpy.run_path(str(root/'scripts/refine_hex_uniform.py'))
coarse=json.loads(coarse_path.read_bytes());case=json.loads(fine_path.read_bytes());_,cells,grids=refiner['refine'](coarse['mesh']['nodes_m'],coarse['mesh']['cells'],2)
if cells!=case['mesh']['cells']:raise ValueError('refinement identity mismatch')
faces={'F2:bottom':[],'F2:side:a':[]}
for element,grid in zip(sorted(native['elements']),grids,strict=True):
 conn=native['elements'][element]
 for side,face in enumerate(native['v'].faces,1):
  ids=[conn[i] for i in face]
  if native['inc'][tuple(sorted(ids))]!=1:continue
  tags=[t[2] for t in native['face_tags'].get((element,side),[]) if t[0]==1]
  if len(tags)==1 and tags[0] in faces:faces[tags[0]].extend(refiner['face_children'](grid,side-1,2))
if not all(faces.values()):raise ValueError('missing faces')
common={'schema_version':1,'mesh':case['mesh'],'surface_weld_tolerance_m':1e-9,'plane_tolerance_m':1e-9}
load=dict(common,mesh_faces=faces['F2:side:a'],load_case_name='service',plane_origin_m=[0,0,0],plane_u=[1,0,0],plane_v=[0,1,0],moment_origin_m=[0,0,0],transfer_policy={'max_force_mismatch_n':10.,'max_moment_mismatch_nm':10.,'max_uncovered_source_fraction':1.,'max_excess_mesh_fraction':1.,'max_uncovered_face_fraction':1.,'max_uncovered_source_triangle_fraction':1.})
support=dict(common,mesh_faces=faces['F2:bottom'],support_case_name='mount',plane_origin_m=[0,-.06,0],plane_u=[1,0,0],plane_v=[0,0,1],coverage_policy={'max_uncovered_source_fraction':0.001,'max_excess_mesh_fraction':1e-8,'max_uncovered_face_fraction':1e-6,'max_uncovered_source_triangle_fraction':0.10})
with tempfile.TemporaryDirectory(prefix='inward-support-boundary-',dir=root/'.work') as d:
 p=Path(d);capture=p/'capture';host_result=json.loads(subprocess.run([host,capture],check=True,capture_output=True,text=True,timeout=90).stdout);fixture=p/'fixture.json';fixture.write_text(json.dumps({'load':load,'support':support,'material':case['material']},separators=(',',':'),allow_nan=False))
 env=os.environ.copy();env['TMPDIR']=str(p);env['GENDESIGN_RESEARCH_LAUNCHER']=str(launcher);env['GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES']=str(2*1024**3);env['GENDESIGN_RESEARCH_BUNDLE_DEST']=str(bundle)
 stamp=p/'service.time';start=time.perf_counter();run=subprocess.run(['/usr/bin/time','-v','-o',str(stamp),str(service),str(capture/'request.json'),str(fixture),str(worker),str(replay)],env=env,capture_output=True,text=True,timeout=900,preexec_fn=cap);elapsed=time.perf_counter()-start
 if run.returncode:raise RuntimeError(f'large compact lifecycle failed {run.returncode}: {run.stderr[-2500:]}\n{stamp.read_text()}')
 result=json.loads(run.stdout);match=re.search(r'Maximum resident set size \(kbytes\):\s*(\d+)',stamp.read_text())
 if not match or not result['wrong_reference_refused'] or not result['supervised_publication'] or not result['export_verified'] or result['replay_status']!='all_cases_replayed' or result['qualification']!='research_only_unqualified':raise ValueError('result assertion failed')
 again=subprocess.run([str(replay),str(bundle)],capture_output=True,text=True,timeout=300)
 if again.returncode or json.loads(again.stdout)['replay_status']!='all_cases_replayed':raise ValueError(f'retained replay failed: {again.stderr[-1000:]}')
 report={'source_case_sha256':sha(fine_path),'coarse_case_sha256':sha(coarse_path),'host_sha256':sha(host),'service_sha256':sha(service),'worker_sha256':sha(worker),'launcher_sha256':sha(launcher),'replay_sha256':sha(replay),'script_sha256':sha(Path(__file__)),'bundle_manifest_sha256':sha(bundle/'manifest.json'),'bundle_directory':str(bundle.relative_to(root)),'wall_seconds':elapsed,'peak_rss_kib':int(match.group(1)),'peak_rss_scope':'GNU time command and waited children; not isolated supervisor','supervisor_limit_bytes':LIMIT,'worker_limit_bytes':2*1024**3,'host':host_result,'result':result,'passed':True,'qualification':'research_only_unqualified','limitations':['in-process service and separate worker; no socket or desktop','caller-selected illustrative coverage limits and synthetic material','source face labels, volume mesh and CAD mapping unqualified','same-implementation replay does not authenticate or independently qualify inputs','one run on one host, no production or physical validation']}
 (out/'inward-support-boundary-lifecycle-20261027.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
