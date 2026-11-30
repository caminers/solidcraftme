#!/usr/bin/env python3
"""Explore exact rank and worker refusal near dependent rigid supports."""
from fractions import Fraction
import hashlib,json,os,runpy,subprocess,tempfile
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];WORKER=Path('/tmp/gendesign-stage2-fresh-20261026/release/gendesign-research-worker');REFERENCE=ROOT/'scripts/compare-rigid-rank-sweep.py';os.environ.setdefault('GENDESIGN_RIGID_PROBE','/dev/null');rank=runpy.run_path(str(REFERENCE))['exact_rank'];sha=lambda b:hashlib.sha256(b).hexdigest();material={'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[.8e9]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]};supports=[(0,0),(0,1),(0,2),(1,1),(1,2),(3,2)];records=[]
with tempfile.TemporaryDirectory(prefix='gendesign-near-rigid-') as d:
 root=Path(d)
 for offset in [0.,100000.]:
  for epsilon in [1e-3,1e-4,1e-5,1e-6,1e-7,1e-8,0.]:
   nodes=[[0,0,0],[epsilon,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]];nodes=[[float(x+offset) for x in p] for p in nodes];rows=[]
   for node,axis in supports:
    x,y,z=map(Fraction.from_float,nodes[node]);rows.append(([1,0,0,0,z,-y],[0,1,0,-z,0,x],[0,0,1,y,-x,0])[axis])
   exact=rank(rows);center=np.mean(nodes,axis=0);extent=np.max(np.abs(np.array(nodes)-center));matrix=[]
   for node,axis in supports:
    x,y,z=(np.array(nodes[node])-center)/extent;matrix.append(([1,0,0,0,z,-y],[0,1,0,-z,0,x],[0,0,1,y,-x,0])[axis])
   singular=np.linalg.svd(np.array(matrix),compute_uv=False);name=f'case-{len(records)}';case={'name':name,'constraints':[{'node':n,'axis':a,'displacement_m':0.} for n,a in supports],'forces':[]};req={'schema_version':1,'revision_id':'synthetic-near-dependent','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes,'cells':[list(range(8))]},'material':material,'cases':[case]}};inp=root/(name+'.json');out=root/(name+'-out');inp.write_text(json.dumps(req,separators=(',',':')));p=subprocess.run([WORKER,inp,out],capture_output=True,text=True,timeout=30);outcome='completed' if p.returncode==0 else 'refused';reason=p.stderr.strip()[-300:]
   if outcome=='completed' and not (out/'manifest.json').is_file():raise ValueError('completed without manifest')
   if outcome=='refused' and (out/'manifest.json').exists():raise ValueError('refusal published manifest')
   if epsilon==0. and (exact==6 or outcome!='refused'):raise ValueError(f'rank-deficient case classification: {exact=} {outcome=} {reason=}')
   if epsilon==1e-3 and (exact!=6 or outcome!='completed'):raise ValueError('well-separated support refused')
   if epsilon==1e-8 and (exact!=6 or outcome!='refused' or 'CONSTRAINT_RIGID_MODE' not in reason):raise ValueError('near-dependent support unexpectedly accepted')
   records.append({'translation_m':offset,'requested_separation_m':epsilon,'actual_separation_m':nodes[1][0]-nodes[0][0],'exact_rank':exact,'smallest_singular_value':float(singular[-1]),'largest_singular_value':float(singular[0]),'outcome':outcome,'reason':reason})
report={'cases':records,'worker_sha256':sha(WORKER.read_bytes()),'rank_reference_sha256':sha(REFERENCE.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'numpy_version':np.__version__,'passed':True,'qualification':'research_only_unqualified','limitations':['synthetic warped element and zero load only','SVD is floating-point diagnostic, exact rank refers to parsed binary64 coordinates','guard is heuristic and does not establish structural conditioning or CAD/physical qualification']};(ROOT/'outputs/stage2-benchmarks/near-dependent-supports.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
