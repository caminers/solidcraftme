#!/usr/bin/env python3
"""Exercise the shared-mesh verifier and importer with two solved cases."""
import argparse,hashlib,json,subprocess,tempfile
from pathlib import Path
parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--output',type=Path,required=True);args=parser.parse_args()
root=Path(__file__).resolve().parents[1];worker=root/'target/debug/gendesign-research-worker';verifier=root/'target/debug/examples/verify_multicase';importer=root/'target/debug/examples/import_multicase'
sha=lambda b:hashlib.sha256(b).hexdigest(); file_sha=lambda p:sha(p.read_bytes())
nodes=[[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]]
support=[{'node':i,'axis':a,'displacement_m':0} for i in (0,3,4,7) for a in range(3)]
cases=[{'name':name,'constraints':support,'forces':[{'node':i,'force_n':[force,0,0]} for i in (1,2,5,6)]} for name,force in [('positive',25),('negative',-25)]]
req={'schema_version':1,'revision_id':'shared-validation-fixture','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes,'cells':[[0,1,2,3,4,5,6,7]]},'material':{'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[.8e9]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]},'cases':cases}}
with tempfile.TemporaryDirectory(dir=root/'.work') as td:
 p=Path(td);inp=p/'input.json';inp.write_text(json.dumps(req,separators=(',',':')));out=p/'out';digest=file_sha(inp)
 for cmd in ([worker,inp,out],[verifier,out,inp,digest],[importer,p/'store',out,inp,digest]):
  result=subprocess.run([str(x) for x in cmd],capture_output=True,text=True,check=True,timeout=60)
  if cmd[0]!=worker:
   receipt=json.loads(result.stdout);assert [x['case_id'] for x in receipt['cases']]==['positive','negative'];assert all(c['global_equilibrium']['qualification']=='research_only_unqualified' and c['global_equilibrium']['relative_force_imbalance'] <= 1e-6 and c['global_equilibrium']['relative_moment_imbalance'] <= 1e-6 and c['global_equilibrium']['force_scale_n'] > 0 and c['global_equilibrium']['moment_scale_nm'] > 0 for c in receipt['cases'])
 bad=json.loads(inp.read_text());bad['study']['cases'][1]['constraints']=[];inp.write_text(json.dumps(bad,separators=(',',':')))
 refusal=subprocess.run([verifier,out,inp,file_sha(inp)],capture_output=True,text=True,timeout=60)
 assert refusal.returncode and 'MULTICASE_CASE_INVALID [negative]: CONSTRAINT_RIGID_MODE' in refusal.stderr
 record={'status':'passed','case_names':['positive','negative'],'valid_worker_verify_and_import':True,'global_balance_receipt_checked':True,'global_equilibrium':[c['global_equilibrium'] for c in receipt['cases']],'invalid_second_case_refused':True,'worker_sha256':file_sha(worker),'verifier_sha256':file_sha(verifier),'importer_sha256':file_sha(importer),'script_sha256':file_sha(Path(__file__)),'limitations':['two synthetic one-cell cases','in-process verifier and artifact import; no live service or desktop','does not qualify CAD, mesh geometry, material or solver']}
 with args.output.open('x') as f:json.dump(record,f,indent=2);f.write('\n')
 print(json.dumps(record,indent=2))
