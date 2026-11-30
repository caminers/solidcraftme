#!/usr/bin/env python3
"""Exercise a fully rehashed wrong-mesh single-case research bundle."""
import hashlib,json,os,subprocess,tempfile
from pathlib import Path
root=Path(__file__).resolve().parents[1]
example=Path('/tmp/gendesign-stage2-fresh-20261026/debug/examples/research_hex_lifecycle')
verify=Path('/tmp/gendesign-stage2-fresh-20261026/debug/examples/verify_research_bundle')
worker=Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/experimental_hex_worker')
fixture=root/'tests/fixtures/research-hex-small-synthetic.json'
sha=lambda b:hashlib.sha256(b).hexdigest()
with tempfile.TemporaryDirectory(prefix='gendesign-forged-bundle-') as d:
 bundle=Path(d)/'bundle'; env=os.environ.copy();env['GENDESIGN_TEST_BUNDLE_COPY']=str(bundle)
 lifecycle=subprocess.run([example,'/tmp/gendesign-lifecycle-fixture',fixture,worker],env=env,check=True,capture_output=True,text=True)
 valid=subprocess.run([verify,bundle],capture_output=True,text=True);assert valid.returncode==0,valid.stderr
 root_manifest=bundle/'manifest.json';doc=json.loads(root_manifest.read_bytes());directory=bundle/'worker';top_path=directory/'manifest.json';top=json.loads(top_path.read_bytes()); replacements={}
 def replace_file(path,data):
  old=sha(path.read_bytes());new=sha(data);path.write_bytes(data);(bundle/'blobs'/new).write_bytes(data);replacements[old]=(new,len(data));return new
 path=directory/'mesh.json';mesh=json.loads(path.read_bytes());mesh['nodes_m'][0][0]+=0.01;encoded=json.dumps(mesh,separators=(',',':')).encode();new_mesh=replace_file(path,encoded);top['mesh_sha256']=new_mesh
 for entry in top['chunked_fields'].values():
  path=directory/entry['file'];field=json.loads(path.read_bytes());field['mesh_sha256']=new_mesh;data=json.dumps(field,separators=(',',':')).encode();entry['sha256']=replace_file(path,data)
 top_bytes=json.dumps(top,separators=(',',':')).encode();replace_file(top_path,top_bytes)
 for artifact in doc['result']['receipt']['artifacts']:
  if artifact['digest'] in replacements: artifact['digest'],artifact['bytes']=replacements[artifact['digest']]
 doc['blob_digests']=[replacements[h][0] if h in replacements else h for h in doc['blob_digests']]
 assert len(doc['blob_digests'])==len(set(doc['blob_digests']))
 root_manifest.write_text(json.dumps(doc,separators=(',',':')))
 forged=subprocess.run([verify,bundle],capture_output=True,text=True);assert forged.returncode!=0 and 'RESEARCH_MESH_IDENTITY' in forged.stderr,forged.stderr
 report={'synthetic_fixture':True,'original_bundle_verified':True,'rehashed_wrong_mesh_bundle_refused':True,'replacement_count':len(replacements),'lifecycle':json.loads(lifecycle.stdout),'worker_sha256':sha(worker.read_bytes()),'verifier_sha256':sha(verify.read_bytes()),'example_sha256':sha(example.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['in-process synthetic fixture, no live socket','does not authenticate source or qualify geometry, solver or material']}
 (root/'outputs/stage2-benchmarks/forged-research-bundle.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
