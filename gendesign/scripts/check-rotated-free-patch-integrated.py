#!/usr/bin/env python3
"""Independent rotated tensor reference for a free-interior research Hex8 patch."""
import argparse,hashlib,itertools,json,math,subprocess,tempfile
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];parser=argparse.ArgumentParser();parser.add_argument('--worker',type=Path,default=Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/experimental_multicase_direct'));parser.add_argument('--verifier',type=Path,default=Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/verify_multicase'));parser.add_argument('--output',type=Path,default=ROOT/'outputs/stage2-benchmarks/rotated-free-patch-integrated-20261027.json');args=parser.parse_args();WORKER=args.worker.resolve();sha=lambda b:hashlib.sha256(b).hexdigest();index=lambda i,j,k:9*i+3*j+k
nodes=np.array(list(itertools.product([0.,.5,1.],repeat=3)));cells=[[index(i,j,k),index(i+1,j,k),index(i+1,j+1,k),index(i,j+1,k),index(i,j,k+1),index(i+1,j,k+1),index(i+1,j+1,k+1),index(i,j+1,k+1)] for i,j,k in itertools.product(range(2),repeat=3)]
a,b,c=.37,-.29,.41;rz=np.array([[math.cos(a),-math.sin(a),0],[math.sin(a),math.cos(a),0],[0,0,1]]);ry=np.array([[math.cos(b),0,math.sin(b)],[0,1,0],[-math.sin(b),0,math.cos(b)]]);rx=np.array([[1,0,0],[0,math.cos(c),-math.sin(c)],[0,math.sin(c),math.cos(c)]]);r=rz@ry@rx
material={'young_moduli_pa':[10e9,5e9,3e9],'shear_moduli_pa':[2e9,1.2e9,1.5e9],'poisson_ratios':[.2,.15,.1],'material_to_part':r.tolist()};states=[[.0001,-.0002,.00005,.0003,.0001,-.0001],[-.00015,.00012,.00008,-.0002,.00017,.00009]]
def tensor(v):return np.array([[v[0],v[3]/2,v[5]/2],[v[3]/2,v[1],v[4]/2],[v[5]/2,v[4]/2,v[2]]])
def analytic_stress(v):
 local=r.T@tensor(v)@r;e=material['young_moduli_pa'];n=material['poisson_ratios'];g=material['shear_moduli_pa'];compliance=np.array([[1/e[0],-n[0]/e[0],-n[2]/e[2]],[-n[0]/e[0],1/e[1],-n[1]/e[1]],[-n[2]/e[2],-n[1]/e[1],1/e[2]]]);stress=np.diag(np.linalg.solve(compliance,np.diag(local)))
 for (i,j),modulus in zip([(0,1),(1,2),(2,0)],g):stress[i,j]=stress[j,i]=2*modulus*local[i,j]
 s=r@stress@r.T;return np.array([s[0,0],s[1,1],s[2,2],s[0,1],s[1,2],s[2,0]])
cases=[]
for i,v in enumerate(states):
 t=tensor(v);constraints=[{'node':n,'axis':axis,'displacement_m':float((t@p)[axis])} for n,p in enumerate(nodes) if not np.all(p==.5) for axis in range(3)];cases.append({'name':f'rotated-free-{i}','constraints':constraints,'forces':[]})
request={'schema_version':1,'revision_id':'synthetic-rotated-free-patch','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes.tolist(),'cells':cells},'material':material,'cases':cases}};raw=json.dumps(request,separators=(',',':'),allow_nan=False).encode();reports=[]
with tempfile.TemporaryDirectory(prefix='gendesign-rotated-free-patch-') as d:
 p=Path(d);inp=p/'input.json';out=p/'result';inp.write_bytes(raw);subprocess.run([str(WORKER),str(inp),str(out)],check=True,capture_output=True,text=True,timeout=60);subprocess.run([str(args.verifier.resolve()),str(out),str(inp),sha(raw)],check=True,capture_output=True,text=True,timeout=60);top=json.loads((out/'manifest.json').read_bytes())
 if top['input_sha256']!=sha(raw) or len(top['cases'])!=len(cases):raise ValueError('study identity')
 for k,v in enumerate(states):
  entry=top['cases'][k];child=out/entry['directory'];child_raw=(child/'manifest.json').read_bytes()
  if entry['name']!=cases[k]['name'] or sha(child_raw)!=entry['manifest_sha256']:raise ValueError('case identity')
  manifest=json.loads(child_raw);reference={'displacement':nodes@tensor(v).T,'strain':np.tile(v,(64,1)),'stress':np.tile(analytic_stress(v),(64,1))};errors={}
  for quantity,expected in reference.items():
   pointer=manifest['chunked_fields'][quantity];field_raw=(child/pointer['file']).read_bytes()
   if sha(field_raw)!=pointer['sha256']:raise ValueError('field manifest digest')
   field=json.loads(field_raw)
   if field['case_id']!=entry['name'] or field['quantity']!=quantity:raise ValueError('field identity')
   chunks=[];offset=0
   for i,chunk in enumerate(field['chunks']):
    data=(child/f'{quantity}-{i:06}.bin').read_bytes()
    if len(data)!=chunk['bytes'] or sha(data)!=chunk['sha256'] or chunk['start_record']!=offset:raise ValueError('chunk identity')
    x=np.frombuffer(data,dtype='<f8').reshape(-1,expected.shape[1]);chunks.append(x);offset+=len(x)
   values=np.concatenate(chunks)
   if values.shape!=expected.shape or not np.isfinite(values).all():raise ValueError('invalid field')
   errors[quantity]=float(np.linalg.norm(values-expected)/np.linalg.norm(expected))
  summary_raw=(child/'summary.json').read_bytes()
  if sha(summary_raw)!=manifest['summary_sha256']:raise ValueError('summary digest')
  summary=json.loads(summary_raw);f=float(np.linalg.norm(summary['force_imbalance_n'])/1e6);m=float(np.linalg.norm(summary['moment_imbalance_nm'])/1e6);res=summary['free_relative_residual'];passed=all(x<=1e-6 for x in errors.values()) and res<=1e-8 and f<=1e-6 and m<=1e-6
  reports.append({'case':entry['name'],'relative_l2':errors,'free_relative_residual':res,'force_imbalance_scaled':f,'moment_imbalance_scaled':m,'passed':passed})
report={'fixture':'full_3d_rotated_orthotropic_free_interior_patch','input_sha256':sha(raw),'worker_sha256':sha(WORKER.read_bytes()),'verifier_sha256':sha(args.verifier.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'numpy_version':np.__version__,'nodes':len(nodes),'elements':len(cells),'free_dofs_per_case':3,'cases':reports,'passed':all(x['passed'] for x in reports),'qualification':'research_only_unqualified','limitations':['synthetic affine displacement-controlled regular mesh','independent tensor reference, not independent full FE implementation','no CAD mapping, production worker or physical calibration']};args.output.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if not report['passed']:raise SystemExit('patch benchmark failed')
