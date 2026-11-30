#!/usr/bin/env python3
"""Exercise standalone experimental worker publication and abrupt cancellation."""
import hashlib,json,subprocess,tempfile,time,struct,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';WORKER=ROOT/'target/release/examples/experimental_worker'; IMPORTER=ROOT/'target/release/examples/import_research'
def sha(b):return hashlib.sha256(b).hexdigest()
def make_request(casefile,revision):
 case=json.loads(casefile.read_text())['case'];return json.dumps({'schema_version':1,'revision_id':revision['revision_id'],'source_surface_sha256':revision['surface_sha256'],'process_sha256':revision['process_sha256'],'experimental_unqualified':True,'case':case},separators=(',',':')).encode()
def verify_chunked(dest, manifest, solution):
 mesh=(dest/'mesh.json').read_bytes(); ordering=(dest/'ordering.json').read_bytes()
 assert sha(mesh)==manifest['mesh_sha256'] and sha(ordering)==manifest['ordering_sha256']
 for name in ('displacement','strain','stress'):
  entry=manifest['chunked_fields'][name]; raw=(dest/entry['file']).read_bytes(); assert sha(raw)==entry['sha256']; field=json.loads(raw)
  assert field['mesh_sha256']==sha(mesh) and field['ordering_sha256']==sha(ordering)
  expected=solution['displacement_m'] if name=='displacement' else [f['strain' if name=='strain' else 'stress_pa'] for f in solution['fields']]
  offset=0
  for i, chunk in enumerate(field['chunks']):
   payload=(dest/f'{name}-{i:06}.bin').read_bytes(); count=chunk['record_count']; assert chunk['start_record']==offset and len(payload)==chunk['bytes'] and sha(payload)==chunk['sha256']
   values=[v for rec in expected[offset:offset+count] for v in rec]; assert payload==struct.pack('<'+'d'*len(values),*values)
   offset+=count
  assert offset==len(expected)==field['record_count']
 return max(len(json.loads((dest/manifest['chunked_fields'][name]['file']).read_bytes())['chunks']) for name in ('displacement','strain','stress'))
def main():
 preflight=json.loads((OUT/'service-analysis-preflight.json').read_text());report={}
 with tempfile.TemporaryDirectory(prefix='stage2-worker-') as temp:
  root=Path(temp);request=make_request(OUT/'tetra-isotropic-result.json',preflight);inp=root/'input.json';inp.write_bytes(request);dest=root/'result'
  run=subprocess.run([str(WORKER),str(inp),str(dest)],capture_output=True,text=True,timeout=60);assert run.returncode==0,run.stderr
  manifest=json.loads((dest/'manifest.json').read_text());fields=(dest/'fields.json').read_bytes();solution=json.loads(fields);assert manifest['input_sha256']==sha(request) and manifest['fields_sha256']==sha(fields) and manifest['fields_bytes']==len(fields);assert manifest['numerical_evidence']=='unqualified' and manifest['physical_evidence']=='not_run';assert solution['relative_residual']<1e-8; report['chunk_roundtrip_verified']=verify_chunked(dest,manifest,solution)>0
  import_args=[str(IMPORTER),str(root/'store'),str(dest),preflight['revision_id'],sha(request),preflight['surface_sha256'],preflight['process_sha256']]
  imported=subprocess.run(import_args,capture_output=True,text=True); assert imported.returncode==0,imported.stderr; receipt=json.loads(imported.stdout); assert receipt['status']=='verified_research_blobs_not_published'
  for artifact in receipt['artifacts']:
   blob=(root/'store'/artifact['digest']).read_bytes(); assert sha(blob)==artifact['digest'] and len(blob)==artifact['bytes']
  wrong=import_args.copy();wrong[4]='0'*64;assert subprocess.run(wrong,capture_output=True).returncode!=0
  chunk=dest/'stress-000000.bin';original=chunk.read_bytes();chunk.write_bytes(bytes([original[0]^1])+original[1:]);assert subprocess.run(import_args,capture_output=True).returncode!=0;chunk.write_bytes(original)
  report['content_store_ingestion_verified']=True;report['wrong_job_identity_and_corruption_refused']=True
  report['publication_integrity']=True;report['analysis_is_explicitly_unqualified']=True;report['existing_destination_refused']=subprocess.run([str(WORKER),str(inp),str(dest)],capture_output=True).returncode!=0;assert report['existing_destination_refused']
  # The large real research mesh gives a live long-running assembly/solve.
  large=make_request(OUT/'tetra-0.0005-result.json',preflight);big=root/'large.json';big.write_bytes(large);cancelled=root/'cancelled';proc=subprocess.Popen([str(WORKER),str(big),str(cancelled)],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
  for _ in range(500):
   if cancelled.exists():break
   if proc.poll() is not None:raise RuntimeError('worker exited before cancellation boundary')
   time.sleep(.02)
  assert cancelled.exists() and proc.poll() is None;proc.kill();proc.wait(timeout=10);assert not (cancelled/'manifest.json').exists();report['abrupt_kill_leaves_no_published_manifest']=True
  if '--large' in sys.argv:
   large_dest=root/'large-result'; large_run=subprocess.run([str(WORKER),str(big),str(large_dest)],capture_output=True,text=True,timeout=180); assert large_run.returncode==0,large_run.stderr
   large_manifest=json.loads((large_dest/'manifest.json').read_text()); large_solution=json.loads((large_dest/'fields.json').read_bytes()); chunk_count=verify_chunked(large_dest,large_manifest,large_solution); assert chunk_count>1; large_args=[str(IMPORTER),str(root/'large-store'),str(large_dest),preflight['revision_id'],sha(large),preflight['surface_sha256'],preflight['process_sha256']]; imported_large=subprocess.run(large_args,capture_output=True,text=True); assert imported_large.returncode==0,imported_large.stderr; report['large_fixture_store_ingested']=True; report['large_fixture_max_chunks']=chunk_count; report['large_fixture_fields_bytes']=large_manifest['fields_bytes']
  report['worker_input_sha256']=sha(request);report['fields_sha256']=sha(fields);report['worker_pid']=proc.pid;report['passed']=True
 (OUT/('worker-evidence.json' if '--large' in sys.argv else 'worker-quick-evidence.json')).write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if __name__=='__main__':main()
