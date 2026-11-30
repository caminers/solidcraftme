#!/usr/bin/env python3
"""Exact-rational rigid-mode rank against research worker publication behavior."""
import hashlib,json,os,random,runpy,subprocess,tempfile
from pathlib import Path
os.environ.setdefault('GENDESIGN_RIGID_PROBE','/dev/null')
ROOT=Path(__file__).resolve().parents[1];WORKER=Path(os.environ.get('GENDESIGN_RIGID_WORKER','/tmp/gendesign-stage2-fresh-20261026/release/gendesign-research-worker'));VERIFIER=Path(os.environ['GENDESIGN_RIGID_VERIFIER']) if os.environ.get('GENDESIGN_RIGID_VERIFIER') else None;RANK=ROOT/'scripts/compare-rigid-rank-sweep.py';rank=runpy.run_path(str(RANK))['exact_rank'];sha=lambda b:hashlib.sha256(b).hexdigest();seed=20261026;rng=random.Random(seed)
nodes=[[4,-3,5],[5,-3,5],[5,-2,5],[4,-2,5],[4,-3,6],[5,-3,6],[5,-2,6],[4,-2,6]];dofs=[(n,a) for n in range(8) for a in range(3)];groups={False:[[]],True:[dofs]}
def rigid_rank(pattern):
 rows=[]
 for node,axis in pattern:
  x,y,z=nodes[node];rows.append(([1,0,0,0,z,-y],[0,1,0,-z,0,x],[0,0,1,y,-x,0])[axis])
 return rank(rows)
while min(map(len,groups.values()))<20:
 pattern=rng.sample(dofs,rng.randrange(25));full=rigid_rank(pattern)==6
 if len(groups[full])<20:groups[full].append(pattern)
material={'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[.8e9]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}
def case(name,pattern):return {'name':name,'constraints':[{'node':n,'axis':a,'displacement_m':0.} for n,a in pattern],'forces':[]}
def request(cases):return {'schema_version':1,'revision_id':'synthetic-rigid-worker','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes,'cells':[list(range(8))]},'material':material,'cases':cases}}
reports=[]
with tempfile.TemporaryDirectory(prefix='gendesign-worker-rigid-') as d:
 root=Path(d)
 for full in (False,True):
  for i,pattern in enumerate(groups[full]):
   name=f'{"full" if full else "deficient"}-{i}';inp=root/(name+'.json');out=root/(name+'-out');raw=json.dumps(request([case(name,pattern)]),separators=(',',':')).encode();inp.write_bytes(raw);p=subprocess.run([WORKER,inp,out],capture_output=True,text=True,timeout=30)
   if not full:
    if p.returncode==0 or 'CONSTRAINT_RIGID_MODE' not in p.stderr or (out/'manifest.json').exists():raise ValueError(f'deficient case accepted: {name}: {p.stderr}')
   else:
    if p.returncode:raise ValueError(f'full rank refused: {name}: {p.stderr}')
    if VERIFIER:
     verified=json.loads(subprocess.run([VERIFIER,out,inp,sha(raw)],capture_output=True,text=True,timeout=60,check=True).stdout)
     if verified['cases'][0]['case_id']!=name or verified['cases'][0]['global_equilibrium']['qualification']!='research_only_unqualified':raise ValueError('VERIFIER_SCOPE')
    top=json.loads((out/'manifest.json').read_bytes());entry=top['cases'][0];child=out/entry['directory'];child_raw=(child/'manifest.json').read_bytes();m=json.loads(child_raw)
    if top['input_sha256']!=sha(raw) or entry['name']!=name or entry['manifest_sha256']!=sha(child_raw):raise ValueError('identity mismatch')
    fraw=(child/'displacement.manifest.json').read_bytes();field=json.loads(fraw)
    if m['chunked_fields']['displacement']['sha256']!=sha(fraw) or field['case_id']!=name:raise ValueError('field identity mismatch')
    for j,chunk in enumerate(field['chunks']):
     data=(child/f'displacement-{j:06}.bin').read_bytes()
     if sha(data)!=chunk['sha256'] or any(data):raise ValueError('zero displacement invalid')
   reports.append({'name':name,'rank':rigid_rank(pattern),'constraints':pattern,'outcome':'completed' if full else 'refused_without_manifest'})
 inp=root/'mixed.json';out=root/'mixed-out';inp.write_bytes(json.dumps(request([case('first',groups[True][0]),case('second',groups[False][0])]),separators=(',',':')).encode());p=subprocess.run([WORKER,inp,out],capture_output=True,text=True,timeout=30)
 if p.returncode==0 or 'CONSTRAINT_RIGID_MODE' not in p.stderr or (out/'manifest.json').exists():raise ValueError('later refusal published study')
report={'seed':seed,'patterns':reports,'deficient_count':20,'full_rank_count':20,'later_failure_has_no_study_manifest':True,'worker_sha256':sha(WORKER.read_bytes()),'verifier_sha256':sha(VERIFIER.read_bytes()) if VERIFIER else None,'full_rank_verification':VERIFIER is not None,'rank_reference_sha256':sha(RANK.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'passed':True,'qualification':'research_only_unqualified','limitations':['one well-spaced synthetic element','exact rigid-mode rank does not assess internal mechanisms or near-singularity','no CAD, physical calibration or production-worker qualification']};Path(os.environ.get('GENDESIGN_RIGID_RECEIPT',ROOT/'outputs/stage2-benchmarks/worker-rigid-rank.json')).write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({k:v for k,v in report.items() if k!='patterns'},indent=2))
