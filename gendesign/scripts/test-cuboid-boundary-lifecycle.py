#!/usr/bin/env python3
"""Compare transferred cube force/moment and support against analytic values."""
import argparse
import hashlib
import json
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BUILD = Path('/tmp/gendesign-stage2-fresh-20261026/debug')
HOST = ROOT / '.work/solidcraft/target/ci/debug/examples/experimental_cuboid_capture'
SERVICE = Path(os.environ.get('GENDESIGN_TEST_SERVICE_PATH', str(BUILD/'examples/research_boundaries_worker')))
WORKER = Path(os.environ.get('GENDESIGN_TEST_WORKER_PATH', str(BUILD/'examples/experimental_multicase_direct')))
REPLAY = BUILD/'examples/verify_research_boundary_replay'
CLI = BUILD/'gendesign'

def sha(path): return hashlib.sha256(path.read_bytes()).hexdigest()
def run(args): return subprocess.run([str(x) for x in args],capture_output=True,text=True,timeout=90)
def main():
    ap=argparse.ArgumentParser(); ap.add_argument('--bundle',type=Path,required=True); ap.add_argument('--receipt',type=Path,required=True); args=ap.parse_args()
    if args.bundle.exists() or args.receipt.exists(): raise SystemExit('destination exists')
    with tempfile.TemporaryDirectory(prefix='gendesign-cuboid-boundary-') as tmp:
        root=Path(tmp); capture=root/'capture'; process=run([HOST,capture])
        if process.returncode: raise RuntimeError(process.stderr)
        nodes=[[0,0,0],[.01,0,0],[.01,.01,0],[0,.01,0],[0,0,.01],[.01,0,.01],[.01,.01,.01],[0,.01,.01]]
        mesh={'nodes_m':nodes,'cells':[[0,1,2,3,4,5,6,7]]}
        base={'schema_version':1,'mesh':mesh,'surface_weld_tolerance_m':1e-9,'plane_tolerance_m':1e-9}
        load={**base,'mesh_faces':[[0,1,5,4]],'load_case_name':'service','plane_origin_m':[0,0,0],'plane_u':[1,0,0],'plane_v':[0,0,1],'moment_origin_m':[0,0,0]}
        support={**base,'mesh_faces':[[0,3,2,1]],'support_case_name':'mount','plane_origin_m':[0,0,0],'plane_u':[1,0,0],'plane_v':[0,1,0]}
        material={'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[8e8]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}
        fixture=root/'fixture.json';fixture.write_text(json.dumps({'load':load,'support':support,'material':material}))
        result=run([SERVICE,capture/'request.json',fixture,WORKER,REPLAY,CLI,args.bundle.resolve()])
        if result.returncode: raise RuntimeError(result.stderr)
        report=json.loads(result.stdout)
        if os.environ.get('GENDESIGN_TEST_COMPACT_BOUNDARIES') and (not report['auto_cuboid_wrong_ordered_face_refused'] or not report['auto_cuboid_preparation_lifecycle_checked'] or not report['prepared_input_added_policy_refused'] or not report['prepared_input_wire_and_client_checked'] or not report['prepared_input_builder_checked'] or not report['prepared_input_builder_multicase_checked']): raise ValueError('BUILDER_NOT_EXERCISED')
        forces=report['load_forces']; force=[sum(row['force_n'][i] for row in forces) for i in range(3)]
        moment=[0.,0.,0.]
        for row in forces:
            x,y,z=nodes[row['node']]; fx,fy,fz=row['force_n']
            for i,v in enumerate([y*fz-z*fy,z*fx-x*fz,x*fy-y*fx]): moment[i]+=v
        constraints={(v['node'],v['axis'],v['displacement_m']) for v in report['constraints']}
        assert constraints == {(n,a,0.) for n in range(4) for a in range(3)}
        assert len(constraints)==len(report['constraints']) and len(forces)==4
        assert all(abs(a-b)<1e-11 for a,b in zip(force,[0.,-10.,0.]))
        assert all(abs(a-b)<1e-12 for a,b in zip(moment,[.05,0.,-.05]))
        assert report['load_uncovered_fraction'] < 1e-12 and report['support_uncovered_fraction'] < 1e-12
        assert report['boundary_evidence_retained'] and report['corrupt_bundle_refused'] and report['rehashed_force_and_constraint_refused']
        assert report['cli_jacobian']['rectilinear_surface_match']['status']=='matched_parsed_tessellation_only'
        assert report['portable_replay']['replayed_cases']==['service'] and report['qualification']=='research_only_unqualified'
        replay=run([REPLAY,args.bundle.resolve()])
        if replay.returncode: raise RuntimeError(replay.stderr)
        assert json.loads(replay.stdout)['replayed_cases']==['service']
        receipt={'status':'passed','capture_sha256':sha(capture/'request.json'),'surface_sha256':sha(capture/'surface.3mf'),'fixture_sha256':sha(fixture),'script_sha256':sha(Path(__file__)),'bundle_manifest_sha256':sha(args.bundle/'manifest.json'),'host_sha256':sha(HOST),'service_sha256':sha(SERVICE),'worker_sha256':sha(WORKER),'cli_sha256':sha(CLI),'resultant_n':force,'moment_nm_about_origin':moment,'fixed_nodes':4,'fixed_dofs':len(constraints),'details':report,'limitations':['synthetic material and force','in-process host and service, no socket or desktop','face binding uses captured tessellation and host identity, not independent exact CAD proof','same-implementation boundary replay','no physical calibration or analysis admission']}
        args.receipt.write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps({'status':'passed','resultant_n':force,'moment_nm_about_origin':moment,'fixed_dofs':len(constraints)},indent=2))
if __name__=='__main__': main()
