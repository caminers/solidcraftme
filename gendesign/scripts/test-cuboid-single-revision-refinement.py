#!/usr/bin/env python3
"""Predeclared captured-cube refinement; synthetic, unqualified research only."""
import argparse, hashlib, json, math, os, struct, subprocess, tempfile, sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
BUILD=Path('/tmp/gendesign-stage2-fresh-20261026/release')
HOST=ROOT/'.work/solidcraft/target/ci/debug/examples/experimental_cuboid_capture'
SERVICE=Path(os.environ.get('GENDESIGN_REFINE_SERVICE',str(BUILD/'examples/research_boundaries_worker')));WORKER=Path(os.environ.get('GENDESIGN_REFINE_WORKER',str(BUILD/'examples/experimental_multicase_direct')));REPLAY=Path(os.environ.get('GENDESIGN_REFINE_REPLAY',str(BUILD/'examples/verify_research_boundary_replay')));CLI=Path(os.environ.get('GENDESIGN_REFINE_CLI',str(BUILD/'gendesign')))
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def execute(args):
    r=subprocess.run([str(x) for x in args],capture_output=True,text=True,timeout=1800)
    if r.returncode: raise RuntimeError(r.stderr)
    return json.loads(r.stdout)
def fixture(n):
    node=lambda x,y,z: (z*(n+1)+y)*(n+1)+x
    points=[[.01*x/n,.01*y/n,.01*z/n] for z in range(n+1) for y in range(n+1) for x in range(n+1)]
    cells=[[node(x,y,z),node(x+1,y,z),node(x+1,y+1,z),node(x,y+1,z),node(x,y,z+1),node(x+1,y,z+1),node(x+1,y+1,z+1),node(x,y+1,z+1)] for z in range(n) for y in range(n) for x in range(n)]
    load=[[node(x,0,z),node(x+1,0,z),node(x+1,0,z+1),node(x,0,z+1)] for z in range(n) for x in range(n)]
    support=[[node(x,y,0),node(x,y+1,0),node(x+1,y+1,0),node(x+1,y,0)] for y in range(n) for x in range(n)]
    mesh={'nodes_m':points,'cells':cells};common={'schema_version':1,'mesh':mesh,'surface_weld_tolerance_m':1e-9,'plane_tolerance_m':1e-9}
    l={**common,'mesh_faces':load,'load_case_name':'service','plane_origin_m':[0,0,0],'plane_u':[1,0,0],'plane_v':[0,0,1],'moment_origin_m':[0,0,0]}
    s={**common,'mesh_faces':support,'support_case_name':'mount','plane_origin_m':[0,0,0],'plane_u':[1,0,0],'plane_v':[0,1,0]}
    material={'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[8e8]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}
    return {'load':l,'support':s,'material':material},node(n,n,n)
def main():
    p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);args=p.parse_args()
    args.output.mkdir(parents=True,exist_ok=False); results=[]
    os.environ["GENDESIGN_TEST_SHARED_STATE"]=str((args.output/"service-state").resolve()); identity=None
    with tempfile.TemporaryDirectory(prefix='gendesign-cuboid-refine-') as td:
        tmp=Path(td);capture=tmp/'capture';execute([HOST,capture])
        for n in (8,16,32):
            case,corner=fixture(n); source=tmp/f'case-{n}.json';source.write_text(json.dumps(case,separators=(',',':')));bundle=args.output/f'bundle-{n}'
            r=execute([SERVICE,capture/'request.json',source,WORKER,REPLAY,CLI,bundle.resolve()]);manifest=json.loads((bundle/'manifest.json').read_bytes());revision=manifest['revision']; current={k:revision[k] for k in ('revision_id','geometry_fingerprint','source','surface','face_map')}
            if identity is None:identity=current
            elif current!=identity:raise ValueError('IMMUTABLE_REVISION_MISMATCH')
            rows=r['load_forces'];force=[sum(x['force_n'][a] for x in rows) for a in range(3)];moment=[0.,0.,0.]
            for row in rows:
                x,y,z=case['load']['mesh']['nodes_m'][row['node']];fx,fy,fz=row['force_n']
                for a,v in enumerate([y*fz-z*fy,z*fx-x*fz,x*fy-y*fx]): moment[a]+=v
            cons={(x['node'],x['axis'],x['displacement_m']) for x in r['constraints']}; expected={(i,a,0.) for i in range((n+1)**2) for a in range(3)}
            path=bundle/'worker/case-000';summary=json.loads((path/'summary.json').read_bytes());chunks=json.loads((path/'displacement.manifest.json').read_bytes())['chunks']; chunk=next(c for c in chunks if c['start_record']<=corner<c['start_record']+c['record_count']);data=(path/('displacement-%06d.bin'%chunks.index(chunk))).read_bytes()
            if hashlib.sha256(data).hexdigest()!=chunk['sha256']:raise ValueError('displacement digest')
            uy=struct.unpack_from('<3d',data,24*(corner-chunk['start_record']))[1]
            checks={'force':all(abs(a-b)<1e-10 for a,b in zip(force,[0,-10,0])),'moment':all(abs(a-b)<1e-12 for a,b in zip(moment,[.05,0,-.05])),'support':cons==expected and len(cons)==len(r['constraints']),'coverage':r['load_uncovered_fraction']<1e-10 and r['support_uncovered_fraction']<1e-10,'residual':summary['free_relative_residual']<1e-8,'surface':r['cli_jacobian']['rectilinear_surface_match']['status']=='matched_parsed_tessellation_only','replay':r['portable_replay']['replayed_cases']==['service'],'non_admitting':r['qualification']=='research_only_unqualified'}
            result={'n':n,'cells':n**3,'nodes':len(case['load']['mesh']['nodes_m']),'input_sha256':sha(source),'bundle_manifest_sha256':sha(bundle/'manifest.json'),'force_n':force,'moment_nm':moment,'free_relative_residual':summary['free_relative_residual'],'applied_work_j':summary['applied_work_j'],'corner_displacement_y_m':uy,'checks':checks};results.append(result)
            if not all(checks.values()): raise ValueError('predeclared check failed: '+json.dumps(result))
    changes=[]
    for prev,final in zip(results,results[1:]):
        values={k:abs(final[k]-prev[k])/abs(final[k]) for k in ['applied_work_j','corner_displacement_y_m']}
        changes.append({'from':prev['n'],'to':final['n'],'relative_changes':values,'passed':all(v<.02 for v in values.values())})
    receipt={'results':results,'shared_revision_identity':identity,'same_immutable_revision':True,'refinement_changes':changes,'two_percent_screen_passed':all(x['passed'] for x in changes),'host_sha256':sha(HOST),'service_sha256':sha(SERVICE),'worker_sha256':sha(WORKER),'replay_sha256':sha(REPLAY),'cli_sha256':sha(CLI),'script_sha256':sha(Path(__file__)),'qualification':'research_only_unqualified','limitations':['one persisted captured revision, cuboid and synthetic isotropic material','same-implementation transfer and replay','no independent CAD identity or production geometry thresholds','no physical validation, live socket or desktop','does not establish convergence of stress']}
    (args.output/'receipt.json').write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
    if not receipt['two_percent_screen_passed']: raise SystemExit(1)
if __name__=='__main__':
    try:
        main()
    except Exception as exc:
        if '--output' in sys.argv:
            output=Path(sys.argv[sys.argv.index('--output')+1])
            if output.is_dir():
                failure=output/'failure.json'
                if not failure.exists():failure.write_text(json.dumps({'status':'failed','error':str(exc),'script_sha256':sha(Path(__file__))},indent=2)+'\n')
        raise
