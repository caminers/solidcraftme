#!/usr/bin/env python3
"""Compare shared and repeated validation on a declared synthetic mesh."""
import hashlib,json,re,subprocess,tempfile
from pathlib import Path
root=Path(__file__).resolve().parents[1];n=16;dim=n+1
index=lambda x,y,z:(z*dim+y)*dim+x
nodes=[[x/n,y/n,z/n] for z in range(dim) for y in range(dim) for x in range(dim)]
cells=[[index(x,y,z),index(x+1,y,z),index(x+1,y+1,z),index(x,y+1,z),index(x,y,z+1),index(x+1,y,z+1),index(x+1,y+1,z+1),index(x,y+1,z+1)] for z in range(n) for y in range(n) for x in range(n)]
constraints=[{'node':index(0,y,z),'axis':axis,'displacement_m':0.} for z in range(dim) for y in range(dim) for axis in range(3)]
study={'schema_version':1,'mesh':{'nodes_m':nodes,'cells':cells},'material':{'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[.8e9]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]},'cases':[{'name':f'case-{i}','constraints':constraints,'forces':[]} for i in range(6)]}
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
exe=root/'target/release/examples/compare_multicase_validation'; runs=[]
with tempfile.TemporaryDirectory(dir=root/'.work') as td:
 p=Path(td);inp=p/'study.json';inp.write_text(json.dumps(study,separators=(',',':')))
 for i in range(3):
  timing=p/f'time-{i}';result=subprocess.run(['/usr/bin/time','-v','-o',str(timing),str(exe),str(inp)],capture_output=True,text=True,timeout=300,check=True)
  data=json.loads(result.stdout);m=re.search(r'Maximum resident set size \(kbytes\):\s*(\d+)',timing.read_text());assert m and data['cases']==6 and data['cells']==4096
  data['process_peak_rss_kib']=int(m.group(1));runs.append(data)
 report={'status':'passed','study_sha256':sha(inp),'executable_sha256':sha(exe),'analysis_source_sha256':sha(root/'crates/analysis/src/fem.rs'),'probe_source_sha256':sha(root/'crates/analysis/examples/compare_multicase_validation.rs'),'script_sha256':sha(Path(__file__)),'runs':runs,'limits':['synthetic grid, six cases and one host','repeated always measured before shared','peak RSS covers whole process, not separate phases','input checks only, not import, solve, geometry, or material qualification']}
 (root/'outputs/stage2-benchmarks/shared-mesh-validation-20261027.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
