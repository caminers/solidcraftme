#!/usr/bin/env python3
"""Exercise a translated non-cubic captured prism through the research lifecycle."""
import argparse,hashlib,importlib.util,json,math,os,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];BUILD=Path('/tmp/gendesign-stage2-fresh-20261026/debug');HOST=ROOT/'.work/solidcraft/target/ci/debug/examples/experimental_translated_prism_capture';SERVICE=Path(os.environ.get('GENDESIGN_TEST_SERVICE_PATH',str(BUILD/'examples/research_boundaries_worker')));WORKER=Path(os.environ.get('GENDESIGN_TEST_WORKER_PATH',str(BUILD/'examples/experimental_multicase_direct')));REPLAY=Path(os.environ.get('GENDESIGN_TEST_REPLAY_PATH',str(BUILD/'examples/verify_research_boundary_replay')));CLI=Path(os.environ.get('GENDESIGN_TEST_CLI_PATH',str(BUILD/'gendesign')))
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
def run(args,env=None):
 p=subprocess.run([str(x) for x in args],capture_output=True,text=True,timeout=300,env=env)
 if p.returncode:raise RuntimeError(p.stderr)
 return json.loads(p.stdout)
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);a=p.parse_args();a.output.mkdir(exist_ok=False)
 spec=importlib.util.spec_from_file_location('cube_fixture',ROOT/'scripts/test-cuboid-refinement.py');old=importlib.util.module_from_spec(spec);spec.loader.exec_module(old);fixture,_=old.fixture(8)
 nodes=fixture['load']['mesh']['nodes_m']
 for z in range(9):
  for y in range(9):
   for x in range(9):nodes[(z*9+y)*9+x]=[-.125+.25*x/8,.125+.125*y/8,.375*z/8]
 fixture['load']['plane_origin_m']=[-.125,.125,0.];fixture['support']['plane_origin_m']=[-.125,.125,0.]
 capture=a.output/'capture';run([HOST,capture]);input_path=a.output/'fixture.json';input_path.write_text(json.dumps(fixture,separators=(',',':')));bundle=a.output/'bundle'
 env=os.environ.copy();env['GENDESIGN_TEST_DERIVE_RECTILINEAR_FACES']='1';env['GENDESIGN_TEST_GENERATE_CUBOID_MESH']='1'
 result=run([SERVICE,capture/'request.json',input_path,WORKER,REPLAY,CLI,bundle.resolve()],env)
 if result.get('global_equilibrium_lifecycle_checked') is not True:raise ValueError('GLOBAL_BALANCE_LIFECYCLE_NOT_CHECKED')
 if env.get('GENDESIGN_TEST_REQUIRE_MESH_POLICY') and result.get('required_mesh_policy_checked') is not True:raise ValueError('REQUIRED_MESH_POLICY_NOT_CHECKED')
 if env.get('GENDESIGN_TEST_REQUIRE_MESH_POLICY') and env.get('GENDESIGN_TEST_COMPACT_BOUNDARIES') and result.get('prepared_mesh_policy_checked') is not True:raise ValueError('PREPARED_MESH_POLICY_NOT_CHECKED')
 if env.get('GENDESIGN_TEST_SCREEN_JOB_MESH') and result.get('job_mesh_screen_checked') is not True:raise ValueError('JOB_MESH_SCREEN_NOT_CHECKED')
 if not result['rectilinear_faces_derived'] or not result['cuboid_mesh_generated'] or result['qualification']!='research_only_unqualified' or not result['boundary_evidence_retained'] or result['portable_replay']['replayed_cases']!=['service']:raise ValueError('LIFECYCLE_SCOPE')
 if result['load_uncovered_fraction']>1e-10 or result['support_uncovered_fraction']>1e-10 or result['cli_jacobian']['rectilinear_surface_match']['status']!='matched_parsed_tessellation_only':raise ValueError('GEOMETRY_COVERAGE')
 grid=result['cli_jacobian']['rectilinear_surface_match']['report']['grid']
 if grid['bounds_min_m']!=[-.125,.125,0] or grid['bounds_max_m']!=[.125,.25,.375] or grid['grid_cells']!=[8,8,8]:raise ValueError('BOUNDS')
 if len(fixture['load']['mesh_faces'])!=64 or len(fixture['support']['mesh_faces'])!=64:raise ValueError('FACE_COUNT')
 def partition(faces,plane_axis,plane,axes,mins,steps):
  rectangles=set()
  for face in faces:
   points=[nodes[i] for i in face]
   if any(v[plane_axis]!=plane for v in points):raise ValueError('TARGET_PLANE')
   lo=[min(v[k] for v in points) for k in axes];hi=[max(v[k] for v in points) for k in axes]
   if {tuple(v[k] for k in axes) for v in points}!={(lo[0],lo[1]),(hi[0],lo[1]),(lo[0],hi[1]),(hi[0],hi[1])}:raise ValueError('TARGET_QUAD')
   rectangles.add((lo[0],lo[1],hi[0],hi[1]))
  expected={(mins[0]+i*steps[0],mins[1]+j*steps[1],mins[0]+(i+1)*steps[0],mins[1]+(j+1)*steps[1]) for i in range(8) for j in range(8)}
  if rectangles!=expected or len(rectangles)!=len(faces):raise ValueError('TARGET_PARTITION')
 partition(fixture['load']['mesh_faces'],1,.125,[0,2],[-.125,0],[.25/8,.375/8])
 partition(fixture['support']['mesh_faces'],2,0,[0,1],[-.125,.125],[.25/8,.125/8])
 manifest=json.loads((bundle/'manifest.json').read_bytes());saved_path=bundle/'blobs'/manifest['base_input_sha256']
 if sha(saved_path)!=manifest['base_input_sha256']:raise ValueError('INPUT_DIGEST')
 saved=json.loads(saved_path.read_bytes());evidence=saved['boundary_evidence'][0]
 for key,area in [('load_source_triangle_coverage',.25*.375),('support_source_triangle_coverage',.25*.125)]:
  triangles=evidence[key]
  if len(triangles)!=2 or abs(sum(t['source_area_m2'] for t in triangles)-area)>1e-12 or any(abs(t['source_area_m2']-t['overlap_area_m2'])>1e-10*t['source_area_m2'] for t in triangles):raise ValueError('SOURCE_TRIANGLE_COVERAGE')
 expected={(i,axis,0.) for i in range(81) for axis in range(3)};actual={(v['node'],v['axis'],v['displacement_m']) for v in result['constraints']}
 if actual!=expected or len(result['constraints'])!=243:raise ValueError('SUPPORT')
 force=[0.,0.,0.];moment=[0.,0.,0.];seen=set();max_nodal_error=0.
 for v in result['load_forces']:
  idx=v['node'];x,y,z=nodes[idx];fx,fy,fz=v['force_n'];force=[q+r for q,r in zip(force,(fx,fy,fz))];moment=[q+r for q,r in zip(moment,(y*fz-z*fy,z*fx-x*fz,x*fy-y*fx))]
  if idx in seen:raise ValueError('DUPLICATE_NODE')
  seen.add(idx);xi=idx%9;zi=idx//81
  if idx%81//9!=0:raise ValueError('LOAD_FACE')
  expected_f=-10/64*(.5 if xi in (0,8) else 1)*(.5 if zi in (0,8) else 1)
  max_nodal_error=max(max_nodal_error,abs(fx),abs(fy-expected_f),abs(fz))
 if len(seen)!=81 or max_nodal_error>1e-10 or any(abs(a-b)>1e-10 for a,b in zip(force,[0.,-10.,0.])) or any(abs(a-b)>1e-10 for a,b in zip(moment,[1.875,0.,0.])):raise ValueError('LOAD_BALANCE')
 summary=json.loads((bundle/'worker/case-000/summary.json').read_bytes());residual=summary['free_relative_residual']
 if not math.isfinite(residual) or residual>1e-8:raise ValueError('RESIDUAL')
 replay=run([REPLAY,bundle.resolve()])
 if replay['replayed_cases']!=['service']:raise ValueError('REPLAY')
 report={'status':'passed','global_equilibrium_lifecycle_checked':result['global_equilibrium_lifecycle_checked'],'global_equilibrium':result['result']['receipt']['cases'][0]['global_equilibrium'],'job_mesh_screen_checked':result.get('job_mesh_screen_checked',False),'required_mesh_policy_checked':result.get('required_mesh_policy_checked',False),'prepared_mesh_policy_checked':result.get('prepared_mesh_policy_checked',False),'bounds_min_m':grid['bounds_min_m'],'bounds_max_m':grid['bounds_max_m'],'cells':grid['cells'],'quads_per_face':64,'target_partitions_checked':True,'source_triangles_checked':True,'service_partition_classification_checked':True,'support_dofs':len(actual),'load_nodes':len(seen),'resultant_n':force,'moment_about_origin_nm':moment,'max_independent_nodal_force_error_n':max_nodal_error,'worker_residual':residual,'load_uncovered_fraction':result['load_uncovered_fraction'],'support_uncovered_fraction':result['support_uncovered_fraction'],'capture_sha256':sha(capture/'request.json'),'fixture_sha256':sha(input_path),'bundle_manifest_sha256':sha(bundle/'manifest.json'),'host_executable_sha256':sha(HOST),'service_executable_sha256':sha(SERVICE),'worker_sha256':sha(WORKER),'script_sha256':sha(Path(__file__)),'numerics_sha256':sha(ROOT/'docs/benchmarks/stage-2-numerics.md'),'limitations':['one translated non-cubic prism','capture and service exercised in process','tessellation match is not independent CAD fidelity qualification','synthetic material and unqualified research solver']}
 with (a.output/'receipt.json').open('x') as out:json.dump(report,out,indent=2);out.write('\n')
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
