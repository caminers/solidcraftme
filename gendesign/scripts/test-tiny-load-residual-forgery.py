#!/usr/bin/env python3
"""Check a rehashed zero-field result against a nonzero tiny force."""
import argparse,hashlib,json,subprocess,tempfile
from pathlib import Path
parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--output',type=Path,required=True);args=parser.parse_args()
root=Path(__file__).resolve().parents[1]; worker=root/'target/debug/gendesign-research-worker';verifier=root/'target/debug/examples/verify_multicase';legacy=Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/verify_multicase')
sha=lambda b:hashlib.sha256(b).hexdigest();enc=lambda v:json.dumps(v,separators=(',',':'),sort_keys=True).encode()
nodes=[[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[0.,0.,1.],[1.,0.,1.],[1.,1.,1.],[0.,1.,1.]]
case={'name':'tiny','constraints':[{'node':n,'axis':a,'displacement_m':0.} for n in [0,3,4,7] for a in range(3)],'forces':[]}
req={'schema_version':1,'revision_id':'tiny-force-fixture','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes,'cells':[[0,1,2,3,4,5,6,7]]},'material':{'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[.8e9]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]},'cases':[case]}}
with tempfile.TemporaryDirectory(dir=root/'.work') as td:
 p=Path(td);inp=p/'input.json';inp.write_bytes(enc(req));out=p/'out';subprocess.run([worker,inp,out],capture_output=True,text=True,check=True)
 def verify(exe):return subprocess.run([exe,out,inp,sha(inp.read_bytes())],capture_output=True,text=True)
 good=verify(verifier);assert good.returncode==0,good.stderr
 tiny=[{'node':1,'force_n':[1e-40,0.,0.]}];req['study']['cases'][0]['forces']=tiny;inp.write_bytes(enc(req))
 child_path=out/'case-000.input.json';child=json.loads(child_path.read_bytes());child['case']['forces']=tiny;child_path.write_bytes(enc(child));child_hash=sha(child_path.read_bytes())
 summary_path=out/'case-000/summary.json';summary=json.loads(summary_path.read_bytes());summary['force_imbalance_n']=[1e-40,0.,0.];summary_path.write_bytes(enc(summary))
 manifest_path=out/'case-000/manifest.json';manifest=json.loads(manifest_path.read_bytes());manifest['input_sha256']=child_hash;manifest['summary_sha256']=sha(summary_path.read_bytes());manifest_path.write_bytes(enc(manifest))
 outer_path=out/'manifest.json';outer=json.loads(outer_path.read_bytes());outer['input_sha256']=sha(inp.read_bytes());outer['cases'][0]['input_sha256']=child_hash;outer['cases'][0]['manifest_sha256']=sha(manifest_path.read_bytes());outer_path.write_bytes(enc(outer))
 before=verify(legacy);after=verify(verifier)
 assert before.returncode==0,before.stderr
 assert after.returncode!=0 and any(code in after.stderr for code in ['MULTICASE_INTEGRATED_RESIDUAL_MISMATCH','GLOBAL_FORCE_IMBALANCE']),after.stderr
 # The actual worker must either solve the tiny case accurately or refuse it.
 actual=p/'actual';trial=subprocess.run([worker,inp,actual],capture_output=True,text=True)
 actual_result='refused' if trial.returncode else 'solved'
 if not trial.returncode:
  valid=subprocess.run([verifier,actual,inp,sha(inp.read_bytes())],capture_output=True,text=True);assert valid.returncode==0,valid.stderr
 report={'status':'passed','supported_zero_case_verified':True,'legacy_accepted_forgery':True,'current_refused_forgery':True,'current_refusal':after.stderr.strip(),'actual_tiny_worker':actual_result,'worker_sha256':sha(worker.read_bytes()),'current_verifier_sha256':sha(verifier.read_bytes()),'legacy_verifier_sha256':sha(legacy.read_bytes()),'input_sha256':sha(inp.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['synthetic one-cell example and one tiny force','old verifier is a historical local executable','in-process verifier, no desktop or socket','numerical checks do not establish physical material or CAD fidelity']}
 with args.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps(report,indent=2))
