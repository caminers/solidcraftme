#!/usr/bin/env python3
"""Compare 3D material-frame worker fields with MFEM native element gradients."""
import argparse, hashlib, json, math, shutil, struct, subprocess, tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
sha=lambda b:hashlib.sha256(b).hexdigest()
norm=lambda v:math.sqrt(sum(x*x for x in v))
def row(v):return ' '.join(format(x,'.17g') if isinstance(x,float) else str(x) for x in v)+'\n'
FRAMES={"x": [[1,0,0],[0,.6,-.8],[0,.8,.6]], "y": [[.6,0,.8],[0,1,0],[-.8,0,.6]], "mixed": [[-20/30,4/30,22/30],[20/30,-10/30,20/30],[10/30,28/30,4/30]]}

def fixture(n,frame):
 def idx(i,j,k):return i*(n+1)**2+j*(n+1)+k
 nodes=[[i/n,j/n,k/n] for i in range(n+1) for j in range(n+1) for k in range(n+1)]
 cells=[[idx(i,j,k),idx(i+1,j,k),idx(i+1,j+1,k),idx(i,j+1,k),idx(i,j,k+1),idx(i+1,j,k+1),idx(i+1,j+1,k+1),idx(i,j+1,k+1)] for i in range(n) for j in range(n) for k in range(n)]
 constraints=[{'node':idx(0,j,k),'axis':axis,'displacement_m':0.} for j in range(n+1) for k in range(n+1) for axis in range(3)]
 def forces(axis):
  return [{'node':idx(n,j,k),'force_n':[100/(n*n)*(0.5 if j in (0,n) else 1)*(0.5 if k in (0,n) else 1) if d==axis else 0. for d in range(3)]} for j in range(n+1) for k in range(n+1)]
 cases=[{'name':'axial','constraints':constraints,'forces':forces(0)},{'name':'lateral','constraints':constraints,'forces':forces(1)},{'name':'transverse','constraints':constraints,'forces':forces(2)}]
 material={'young_moduli_pa':[4e9,2.5e9,1.3e9],'shear_moduli_pa':[1.1e9,.65e9,.83e9],'poisson_ratios':[.17,.12,.08],'material_to_part':frame}
 return {'schema_version':1,'revision_id':'independent-synthetic','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes,'cells':cells},'material':material,'cases':cases}}
def field(path,child,name,case,records,components):
 raw=(path/f'{name}.manifest.json').read_bytes(); meta=json.loads(raw)
 if sha(raw)!=child['chunked_fields'][name]['sha256'] or meta['quantity']!=name or meta['case_id']!=case or meta['record_count']!=records or meta['ordering_sha256']!=child['ordering_sha256']:
  raise ValueError('FIELD_MANIFEST')
 expected_location='node' if name=='displacement' else 'integration_point'
 if meta['location']!=expected_location:raise ValueError('FIELD_LOCATION')
 values=[]
 for i,c in enumerate(meta['chunks']):
  data=(path/f'{name}-{i:06}.bin').read_bytes()
  if sha(data)!=c['sha256'] or len(data)!=c['bytes'] or c['start_record']*components!=len(values) or len(data)!=c['record_count']*components*8:raise ValueError('FIELD_CHUNK')
  values.extend(x[0] for x in struct.iter_unpack('<d',data))
 if len(values)!=records*components or not all(math.isfinite(v) for v in values):raise ValueError('FIELD_VALUES')
 return values,sha(raw)
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--worker',type=Path,required=True);p.add_argument('--mfem',type=Path,required=True);p.add_argument('--mfem-source',type=Path,required=True);p.add_argument('--frame',choices=sorted(FRAMES),required=True);p.add_argument('--artifacts',type=Path,required=True);p.add_argument('--output',type=Path,required=True);args=p.parse_args()
 if args.output.exists() or args.artifacts.exists():raise ValueError('DESTINATION_EXISTS')
 args.artifacts.mkdir()
 frame=FRAMES[args.frame]
 for i in range(3):
  for j in range(3):
   if abs(sum(frame[k][i]*frame[k][j] for k in range(3))-(1 if i==j else 0))>1e-12:raise ValueError('FRAME_NOT_ORTHONORMAL')
 det=frame[0][0]*(frame[1][1]*frame[2][2]-frame[1][2]*frame[2][1])-frame[0][1]*(frame[1][0]*frame[2][2]-frame[1][2]*frame[2][0])+frame[0][2]*(frame[1][0]*frame[2][1]-frame[1][1]*frame[2][0])
 if abs(det-1)>1e-12:raise ValueError('FRAME_NOT_RIGHT_HANDED')
 rotation=args.artifacts/'rotation.txt';rotation.write_text(''.join(row(v) for v in frame))
 results=[]
 with tempfile.TemporaryDirectory(prefix='gendesign-rotated-fields-') as td:
  temp=Path(td)
  for n in (2,4):
   request=fixture(n,frame);study=request['study'];nodes=study['mesh']['nodes_m'];cells=study['mesh']['cells'];raw=json.dumps(request,separators=(',',':')).encode();input_path=temp/f'{n}.json';input_path.write_bytes(raw);dest=temp/f'worker-{n}'
   subprocess.run([str(args.worker),str(input_path),str(dest)],capture_output=True,text=True,check=True,timeout=120)
   top=json.loads((dest/'manifest.json').read_bytes())
   if top['input_sha256']!=sha(raw) or [c['name'] for c in top['cases']]!=['axial','lateral','transverse']:raise ValueError('TOP_MANIFEST')
   for i,case in enumerate(study['cases']):
    entry=top['cases'][i];path=dest/f'case-{i:03}';child_raw=(path/'manifest.json').read_bytes();child=json.loads(child_raw)
    if entry['directory']!=path.name or sha(child_raw)!=entry['manifest_sha256'] or child['case_id']!=case['name']:raise ValueError('CASE_IDENTITY')
    ordering=(path/'ordering.json').read_bytes()
    if sha(ordering)!=child['ordering_sha256'] or json.loads(ordering)['integration_point_records']!='cells array order; x then y then z nested loops, each coordinate [-1/sqrt(3),+1/sqrt(3)]':raise ValueError('ORDERING')
    summary=(path/'summary.json').read_bytes()
    if sha(summary)!=child['summary_sha256']:raise ValueError('SUMMARY_DIGEST')
    worker_residual=json.loads(summary)['free_relative_residual']
    c,f=case['constraints'],case['forces'];lines=[f'{len(nodes)} {len(cells)} {len(c)} {len(f)}\n']+[row(v) for v in nodes]+[row(v) for v in cells]+[row([v['node'],v['axis'],v['displacement_m']]) for v in c]+[row([v['node'],*v['force_n']]) for v in f]
    mfem_in=temp/f'{n}-{i}.in';mfem_in.write_text(''.join(lines));uout=temp/f'{n}-{i}.u';fout=temp/f'{n}-{i}.fields'
    run=subprocess.run([str(args.mfem),str(mfem_in),str(uout),str(fout),str(rotation)],capture_output=True,text=True,check=True,timeout=120);reference=json.loads(run.stdout);u=[float(x) for x in uout.read_text().split()];values=[float(x) for x in fout.read_text().split()]
    if len(u)!=3*len(nodes) or len(values)!=12*8*len(cells) or not all(math.isfinite(x) for x in u+values):raise ValueError('REFERENCE_VALUES')
    actual_u,uh=field(path,child,'displacement',case['name'],len(nodes),3);actual_e,eh=field(path,child,'strain',case['name'],8*len(cells),6);actual_s,sh=field(path,child,'stress',case['name'],8*len(cells),6)
    ref_e=[values[t+j] for t in range(0,len(values),12) for j in range(6)];ref_s=[values[t+j] for t in range(0,len(values),12) for j in range(6,12)]
    if min(map(norm,(u,ref_e,ref_s)))<=1e-20:raise ValueError('REFERENCE_SCALE')
    errors=[norm([a-b for a,b in zip(actual,ref)])/norm(ref) for actual,ref in [(actual_u,u),(actual_e,ref_e),(actual_s,ref_s)]]
    mr=reference['free_relative_residual'];passed=all(math.isfinite(x) and x<=1e-6 for x in errors) and all(math.isfinite(x) and x<=1e-8 for x in (mr,worker_residual))
    for source in (mfem_in,uout,fout):shutil.copyfile(source,args.artifacts/source.name)
    results.append({'subdivisions':n,'case':case['name'],'elements':len(cells),'study_sha256':sha(raw),'case_manifest_sha256':sha(child_raw),'mfem_input_sha256':sha(mfem_in.read_bytes()),'mfem_displacement_sha256':sha(uout.read_bytes()),'mfem_fields_sha256':sha(fout.read_bytes()),'worker_field_manifests':{'displacement':uh,'strain':eh,'stress':sh},'displacement_relative_l2':errors[0],'strain_relative_l2':errors[1],'stress_relative_l2':errors[2],'mfem_residual':mr,'worker_residual':worker_residual,'passed':passed})
   shutil.copyfile(input_path,args.artifacts/input_path.name)
   shutil.copytree(dest,args.artifacts/dest.name)
 report={'status':'passed' if all(c['passed'] for c in results) else 'failed','artifacts':str(args.artifacts),'frame_name':args.frame,'frame':frame,'frame_determinant':det,'rotation_sha256':sha(rotation.read_bytes()),'cases':results,'worker_sha256':sha(args.worker.read_bytes()),'mfem_executable_sha256':sha(args.mfem.read_bytes()),'mfem_source_sha256':sha(args.mfem_source.read_bytes()),'numerics_sha256':sha((ROOT/'docs/benchmarks/stage-2-numerics.md').read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'thresholds':{'relative_l2':1e-6,'free_residual':1e-8},'limitations':['supplied source and executable hashes do not prove the build chain','same discrete mesh and nodal loads for both solvers','synthetic orthotropic material and one specified frame and material','not evidence of CAD transfer, physical calibration, continuum convergence or production backend qualification','interrupted runs can leave a partial artifacts directory']}
 with args.output.open('x') as out:json.dump(report,out,indent=2);out.write('\n')
 print(json.dumps(report,indent=2))
 if report['status']!='passed':raise SystemExit(1)
if __name__=='__main__':main()
