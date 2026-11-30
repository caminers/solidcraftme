#!/usr/bin/env python3
"""Rehash a zero-field result around a missing-support input and test import refusal."""
import argparse, hashlib, json, subprocess, tempfile
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--output', type=Path, required=True)
args = parser.parse_args()
root = Path(__file__).resolve().parents[1]
worker = root / 'target/debug/gendesign-research-worker'
verifier = root / 'target/debug/examples/verify_multicase'
old_verifier = Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/verify_multicase')
sha = lambda data: hashlib.sha256(data).hexdigest()
encode = lambda value: json.dumps(value, separators=(',', ':'), sort_keys=True).encode()
nodes = [[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[0.,0.,1.],[1.,0.,1.],[1.,1.,1.],[0.,1.,1.]]
material = {'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[.8e9]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]}
case = {'name':'zero','constraints':[{'node':n,'axis':a,'displacement_m':0.} for n in [0,3,4,7] for a in range(3)],'forces':[]}
req = {'schema_version':1,'revision_id':'synthetic-forgery','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes,'cells':[[0,1,2,3,4,5,6,7]]},'material':material,'cases':[case]}}
with tempfile.TemporaryDirectory() as temp:
    p=Path(temp); inp=p/'input.json'; inp.write_bytes(encode(req)); out=p/'out'
    run=subprocess.run([worker,inp,out],capture_output=True,text=True)
    if run.returncode: raise RuntimeError(run.stderr)
    def verify(exe): return subprocess.run([exe,out,inp,sha(inp.read_bytes())],capture_output=True,text=True)
    good=verify(verifier)
    if good.returncode: raise RuntimeError(good.stderr)
    req['study']['cases'][0]['constraints']=[]; inp.write_bytes(encode(req))
    child_input=out/'case-000.input.json'; child=json.loads(child_input.read_bytes()); child['case']['constraints']=[]; child_input.write_bytes(encode(child)); child_hash=sha(child_input.read_bytes())
    child_manifest=out/'case-000/manifest.json'; cm=json.loads(child_manifest.read_bytes()); cm['input_sha256']=child_hash; child_manifest.write_bytes(encode(cm))
    outer=out/'manifest.json'; top=json.loads(outer.read_bytes()); top['input_sha256']=sha(inp.read_bytes()); top['cases'][0]['input_sha256']=child_hash; top['cases'][0]['manifest_sha256']=sha(child_manifest.read_bytes()); outer.write_bytes(encode(top))
    refused=verify(verifier)
    if refused.returncode==0 or 'MULTICASE_CASE_INVALID [zero]: CONSTRAINT_RIGID_MODE' not in refused.stderr: raise RuntimeError(refused.stderr)
    legacy=verify(old_verifier)
    report={'status':'passed','valid_zero_case_verified':True,'underconstrained_zero_case_refused':True,'legacy_verifier_accepted_forgery':legacy.returncode==0,'legacy_verifier_stderr':legacy.stderr.strip(),'worker_sha256':sha(worker.read_bytes()),'verifier_sha256':sha(verifier.read_bytes()),'legacy_verifier_sha256':sha(old_verifier.read_bytes()),'forged_input_sha256':sha(inp.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['synthetic zero-load one-cell fixture','does not independently validate rigid-rank algorithm or CAD geometry','in-process verifier example; no service socket or desktop']}
    with args.output.open('x') as receipt: json.dump(report,receipt,indent=2); receipt.write('\n')
    print(json.dumps(report,indent=2))
