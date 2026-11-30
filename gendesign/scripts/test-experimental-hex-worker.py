#!/usr/bin/env python3
"""Exercise large Hex8 research worker and verify complete chunk integrity."""
import hashlib,json,math,struct,subprocess,tempfile,time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';WORKER=ROOT/'target/release/examples/experimental_hex_worker'
def sha(b):return hashlib.sha256(b).hexdigest()
def main():
 fixture=json.loads(Path('/tmp/fieldcraft-hex-case.json').read_bytes());pre=json.loads((OUT/'service-analysis-preflight.json').read_bytes());baseline=json.loads(Path('/tmp/fieldcraft-hex-block-result.json').read_bytes());request=json.dumps({'schema_version':1,'revision_id':pre['revision_id'],'source_surface_sha256':pre['surface_sha256'],'process_sha256':pre['process_sha256'],'experimental_unqualified':True,'case':fixture},separators=(',',':')).encode()
 with tempfile.TemporaryDirectory(prefix='gendesign-hex-worker-') as td:
  root=Path(td);inp=root/'input.json';inp.write_bytes(request);dest=root/'result';proc=subprocess.run([str(WORKER),str(inp),str(dest)],capture_output=True,text=True,timeout=180);assert proc.returncode==0,proc.stderr
  top=json.loads((dest/'manifest.json').read_bytes());assert top['input_sha256']==sha(request) and top['backend']=='experimental-rust-hex8-block-v1' and top['geometry_mapping']=='unqualified';mesh=(dest/'mesh.json').read_bytes();order=(dest/'ordering.json').read_bytes();summary=(dest/'summary.json').read_bytes();assert sha(mesh)==top['mesh_sha256'] and sha(order)==top['ordering_sha256'] and sha(summary)==top['summary_sha256'];sm=json.loads(summary);assert sm['free_relative_residual']<1e-8
  expected={'displacement':len(fixture['mesh']['nodes_m']),'reaction':len(fixture['mesh']['nodes_m']),'strain':len(fixture['mesh']['cells'])*8,'stress':len(fixture['mesh']['cells'])*8};counts={};displacement=[];reaction_sum=[0.,0.,0.]
  for name in expected:
   entry=top['chunked_fields'][name];raw=(dest/entry['file']).read_bytes();assert sha(raw)==entry['sha256'];man=json.loads(raw);assert man['mesh_sha256']==sha(mesh) and man['ordering_sha256']==sha(order) and man['record_count']==expected[name];offset=0;components=3 if name in ('displacement','reaction') else 6
   for i,ch in enumerate(man['chunks']):
    data=(dest/f'{name}-{i:06}.bin').read_bytes();assert ch['start_record']==offset and sha(data)==ch['sha256'] and len(data)==ch['bytes']==ch['record_count']*components*8;values=struct.iter_unpack('<d',data)
    for j,(v,) in enumerate(values):
     assert math.isfinite(v)
     if name=='displacement':displacement.append(v)
     if name=='reaction':reaction_sum[j%3]+=v
    offset+=ch['record_count']
   assert offset==expected[name];counts[name]=len(man['chunks'])
  # Independently check selected stress records against the unrotated engineering-constant compliance.
  def solve3(A,b):
   M=[list(row)+[v] for row,v in zip(A,b)]
   for i in range(3):
    pivot=M[i][i];assert pivot>0
    for j in range(i+1,3):
     factor=M[j][i]/pivot
     for k in range(i,4):M[j][k]-=factor*M[i][k]
   x=[0.,0.,0.]
   for i in reversed(range(3)):x[i]=(M[i][3]-sum(M[i][j]*x[j] for j in range(i+1,3)))/M[i][i]
   return x
  E=[3e9,2.7e9,1.8e9];S=[[1/E[0],-.2/E[0],-.1/E[2]],[-.2/E[0],1/E[1],-.15/E[1]],[-.1/E[2],-.15/E[1],1/E[2]]]
  for i in [0,counts['stress']-1]:
   strain=struct.unpack('<6d',(dest/f'strain-{i:06}.bin').read_bytes()[:48]);stress=struct.unpack('<6d',(dest/f'stress-{i:06}.bin').read_bytes()[:48]);calc=solve3(S,strain[:3])+[strain[3]*1e9,strain[4]*.7e9,strain[5]*.7e9];assert all(abs(a-b)<=1e-7*max(1.,abs(b)) for a,b in zip(stress,calc))
  reference=[v for p in baseline['displacement_m'] for v in p];assert len(reference)==len(displacement);diff=math.sqrt(sum((a-b)**2 for a,b in zip(displacement,reference))/sum(a*a for a in reference));assert diff<1e-12
  forces=[sum(x['force_n'][i] for x in fixture['forces']) for i in range(3)];assert all(abs(forces[i]+reaction_sum[i]-sm['force_imbalance_n'][i])<1e-8 for i in range(3));assert counts['stress']>1 and counts['strain']>1
  assert subprocess.run([str(WORKER),str(inp),str(dest)],capture_output=True).returncode!=0
  cancelled=root/'cancelled';p=subprocess.Popen([str(WORKER),str(inp),str(cancelled)],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
  for _ in range(500):
   if cancelled.exists():break
   if p.poll() is not None:raise RuntimeError('worker exited before cancellation')
   time.sleep(.02)
  assert cancelled.exists() and p.poll() is None;p.kill();p.wait(timeout=10);assert not (cancelled/'manifest.json').exists()
  receipt={'passed':True,'source_case_sha256':sha(Path('/tmp/fieldcraft-hex-case.json').read_bytes()),'request_sha256':sha(request),'worker_sha256':sha(WORKER.read_bytes()),'mesh_sha256':sha(mesh),'field_counts':expected,'chunk_counts':counts,'all_chunks_finite_and_digest_verified':True,'displacement_relative_l2_against_previous_solve':diff,'reaction_equilibrium_checked':True,'sampled_stress_constitutive_checks':True,'existing_destination_refused':True,'killed_worker_has_no_manifest':True,'qualification':'research_only_unqualified'}
  (OUT/'hex-worker-evidence.json').write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
if __name__=='__main__':main()
