#!/usr/bin/env python3
"""Check packaged worker refuses underflowing free loads without a complete manifest."""
import argparse, hashlib, json, subprocess, tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
sha=lambda b:hashlib.sha256(b).hexdigest()
p=argparse.ArgumentParser();p.add_argument('--worker',required=True,type=Path);p.add_argument('--output',type=Path,default=ROOT/'outputs/stage2-benchmarks/worker-tiny-load-refusal.json');args=p.parse_args()
nodes=[[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]]
constraints=[{'node':i,'axis':a,'displacement_m':0.0} for i,p in enumerate(nodes) if p[0]==0 for a in range(3)]
def case(name,force):return {'name':name,'constraints':constraints,'forces':[{'node':1,'force_n':[force,0,0]}]}
base={'schema_version':1,'revision_id':'synthetic-tiny-load','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes,'cells':[[0,1,2,3,4,5,6,7]]},'material':{'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[8e8]*3,'poisson_ratios':[0.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]},'cases':[]}}
results=[]
with tempfile.TemporaryDirectory(prefix='gendesign-tiny-') as d:
    root=Path(d)
    for name,cases in [('tiny_only',[case('tiny',1e-200)]),('tiny_after_normal',[case('normal',1.0),case('tiny',1e-200)])]:
        base['study']['cases']=cases; raw=json.dumps(base,separators=(',',':'),allow_nan=False).encode();inp=root/(name+'.json');inp.write_bytes(raw);out=root/name
        result=subprocess.run([str(args.worker.resolve()),str(inp),str(out)],text=True,capture_output=True,timeout=45)
        if result.returncode==0 or 'SOLVE_' not in result.stderr or (out/'manifest.json').exists():raise ValueError('worker did not refuse tiny case without complete manifest')
        results.append({'case':name,'input_sha256':sha(raw),'exit_code':result.returncode,'error':result.stderr.strip(),'complete_manifest_present':False,'first_case_directory_present':(out/'case-000').is_dir()})
report={'worker_sha256':sha(args.worker.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'cases':results,'passed':True,'qualification':'research_only_unqualified','limitations':['extreme synthetic load on one mesh','partial files may exist without a completion manifest','does not test service publication or qualify geometry and material']}
args.output.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
