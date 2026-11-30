#!/usr/bin/env python3
"""Exercise captured nonuniform cuboid request, boundary transfer and research solve."""
import argparse,hashlib,importlib.util,json,os,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
HOST=ROOT/'.work/solidcraft/target/ci/debug/examples/experimental_cuboid_capture'
BUILD=Path('/tmp/gendesign-stage2-fresh-20261026/debug')
SERVICE=BUILD/'examples/research_boundaries_worker';WORKER=BUILD/'examples/experimental_multicase_direct';REPLAY=BUILD/'examples/verify_research_boundary_replay';CLI=BUILD/'gendesign'
spec=importlib.util.spec_from_file_location('fixture',ROOT/'scripts/test-cuboid-orthotropic-refinement.py');f=importlib.util.module_from_spec(spec);spec.loader.exec_module(f)
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run(args,env=None):
 r=subprocess.run([str(x) for x in args],capture_output=True,text=True,timeout=180,env=env)
 if r.returncode:raise RuntimeError(r.stderr)
 return json.loads(r.stdout)
def main():
 p=argparse.ArgumentParser();p.add_argument('--bundle',type=Path,required=True);p.add_argument('--receipt',type=Path,required=True);a=p.parse_args()
 if a.bundle.exists() or a.receipt.exists():raise ValueError('DESTINATION_EXISTS')
 with tempfile.TemporaryDirectory(prefix='gendesign-graded-cube-') as td:
  tmp=Path(td);capture=tmp/'capture';run([HOST,capture]);case,_=f.fixture(2)
  for key in ('load','support'):
   for node in case[key]['mesh']['nodes_m']:
    for i in range(3):
     if node[i]==.005:node[i]=.0025
  src=tmp/'fixture.json';src.write_text(json.dumps(case,separators=(',',':')))
  env=os.environ.copy();env['GENDESIGN_TEST_GRADED_CUBOID_MESH']='1'
  r=run([SERVICE,capture/'request.json',src,WORKER,REPLAY,CLI,a.bundle.resolve()],env)
  if not r['graded_mesh_checked'] or r['qualification']!='research_only_unqualified' or not r['export_verified']:raise ValueError('LIFECYCLE_INVALID')
  forces=r['load_forces'];nodes=case['load']['mesh']['nodes_m'];force=[sum(v['force_n'][i] for v in forces) for i in range(3)];moment=[0.,0.,0.]
  for item in forces:
   x,y,z=nodes[item['node']];fx,fy,fz=item['force_n']
   for i,v in enumerate((y*fz-z*fy,z*fx-x*fz,x*fy-y*fx)):moment[i]+=v
  constraints={(v['node'],v['axis'],v['displacement_m']) for v in r['constraints']}
  if constraints!={(n,i,0.) for n in range(9) for i in range(3)} or any(abs(x-y)>1e-11 for x,y in zip(force,[0,-10,0])) or any(abs(x-y)>1e-12 for x,y in zip(moment,[.05,0,-.05])):raise ValueError('BOUNDARY_MISMATCH')
  result={'status':'passed','resultant_n':force,'moment_nm':moment,'constraint_dofs':len(constraints),'request_capture_sha256':sha(capture/'request.json'),'fixture_sha256':sha(src),'manifest_sha256':sha(a.bundle/'manifest.json'),'service_sha256':sha(SERVICE),'worker_sha256':sha(WORKER),'script_sha256':sha(Path(__file__)),'graded_mesh_checked':r['graded_mesh_checked'],'limitations':['in-process service and host capture; no socket or desktop','one synthetic cube and material','source tessellation match is not independent CAD qualification','no physical calibration or production analysis admission']}
  with a.receipt.open('x') as out:json.dump(result,out,indent=2);out.write('\n')
  print(json.dumps(result,indent=2))
if __name__=='__main__':main()
