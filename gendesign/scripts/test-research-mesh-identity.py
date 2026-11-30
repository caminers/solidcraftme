#!/usr/bin/env python3
"""Check rejection of a self-consistently rehashed wrong research mesh."""
import hashlib,json,subprocess,tempfile
from pathlib import Path
root=Path(__file__).resolve().parents[1]
worker=Path('/tmp/gendesign-release-csv-20261026/release/gendesign-research-worker')
verify=Path('/tmp/gendesign-stage2-fresh-20261026/debug/examples/verify_multicase')
sha=lambda b:hashlib.sha256(b).hexdigest()
nodes=[[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]]
material={'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[.8e9]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}
case={'name':'load','constraints':[{'node':n,'axis':a,'displacement_m':0} for n in [0,3,4,7] for a in range(3)],'forces':[{'node':n,'force_n':[25,0,0]} for n in [1,2,5,6]]}
request={'schema_version':1,'revision_id':'mesh-identity-fixture','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes,'cells':[[0,1,2,3,4,5,6,7]]},'material':material,'cases':[case]}}
raw=json.dumps(request,separators=(',',':')).encode()
with tempfile.TemporaryDirectory(prefix='gendesign-mesh-identity-') as d:
 p=Path(d);inp=p/'input.json';inp.write_bytes(raw);out=p/'out';subprocess.run([worker,inp,out],check=True,capture_output=True)
 args=[verify,out,inp,sha(raw)];good=subprocess.run(args,capture_output=True,text=True);assert good.returncode==0,good.stderr
 top_path=out/'manifest.json';top=json.loads(top_path.read_bytes());child=out/top['cases'][0]['directory'];manifest_path=child/'manifest.json';manifest=json.loads(manifest_path.read_bytes())
 mesh=json.loads((child/'mesh.json').read_bytes());mesh['nodes_m'][6][0]+=0.01;mesh_bytes=json.dumps(mesh,separators=(',',':')).encode();(child/'mesh.json').write_bytes(mesh_bytes);manifest['mesh_sha256']=sha(mesh_bytes)
 for entry in manifest['chunked_fields'].values():
  path=child/entry['file'];field=json.loads(path.read_bytes());field['mesh_sha256']=sha(mesh_bytes);data=json.dumps(field,separators=(',',':')).encode();path.write_bytes(data);entry['sha256']=sha(data)
 manifest_bytes=json.dumps(manifest,separators=(',',':')).encode();manifest_path.write_bytes(manifest_bytes);top['cases'][0]['manifest_sha256']=sha(manifest_bytes);top_path.write_text(json.dumps(top,separators=(',',':')))
 bad=subprocess.run(args,capture_output=True,text=True);assert bad.returncode!=0 and 'RESEARCH_MESH_IDENTITY' in bad.stderr,bad.stderr
 report={'synthetic_fixture':True,'original_output_verified':True,'rehashed_different_mesh_refused':True,'worker_sha256':sha(worker.read_bytes()),'verifier_sha256':sha(verify.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['one in-process multicase verifier; no live socket','does not prove geometry, solver or physical qualification']}
 (root/'outputs/stage2-benchmarks/research-mesh-identity.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
