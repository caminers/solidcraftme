#!/usr/bin/env python3
"""Compare retained cuboid orthotropic fields against MFEM on identical discrete systems."""
import argparse, hashlib, importlib.util, json, math, struct, subprocess, tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
RUN=ROOT/'outputs/stage2-benchmarks/cuboid-orthotropic-finer-compact-final-20261027'
CLI=Path('/tmp/gendesign-stage2-fresh-20261026/release/gendesign')
MFEM=Path('/tmp/gendesign-mfem-distinct-orthotropic-fields')
SOURCE=ROOT/'benchmarks/mfem_distinct_orthotropic_fields.cpp'
HELPER=ROOT/'scripts/compare-distinct-orthotropic-mfem-fields.py'
spec=importlib.util.spec_from_file_location('field_helper',HELPER);helper=importlib.util.module_from_spec(spec);spec.loader.exec_module(helper)
def sha(data):return hashlib.sha256(data).hexdigest()
def row(v):return ' '.join(format(x,'.17g') if isinstance(x,float) else str(x) for x in v)+'\n'
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);args=p.parse_args()
 if args.output.exists():raise ValueError('DESTINATION_EXISTS')
 results=[]; expected={'young_moduli_pa':[4e9,2.5e9,1.3e9],'shear_moduli_pa':[1.1e9,.65e9,.83e9],'poisson_ratios':[.17,.12,.08],'material_to_part':[[.6,-.8,0],[.8,.6,0],[0,0,1]]}
 with tempfile.TemporaryDirectory(prefix='gendesign-ortho-refine-mfem-') as td:
  tmp=Path(td);rotation=tmp/'rotation.txt';rotation.write_text(''.join(row(v) for v in expected['material_to_part']))
  for n in (24,48):
   bundle=RUN/f'bundle-{n}';manifest_raw=(bundle/'manifest.json').read_bytes();manifest=json.loads(manifest_raw);raw=(bundle/'blobs'/manifest['base_input_sha256']).read_bytes()
   if sha(raw)!=manifest['base_input_sha256']:raise ValueError('INPUT_DIGEST')
   check=json.loads(subprocess.run([str(CLI),'inspect-research-jacobian',str(bundle)],capture_output=True,text=True,check=True,timeout=1800).stdout)
   if check['rectilinear_surface_match']['status']!='matched_parsed_tessellation_only' or check['analysis_admitted'] is not False:raise ValueError('BUNDLE_SCOPE')
   study=json.loads(raw)['study'];mesh=study['mesh'];case=study['cases'][0];nodes=mesh['nodes_m'];cells=mesh['cells']
   if study['material']!=expected or case['name']!='service' or len(cells)!=n**3:raise ValueError('INPUT_SCOPE')
   path=bundle/'worker/case-000';child=json.loads((path/'manifest.json').read_bytes());summary_raw=(path/'summary.json').read_bytes()
   if sha(summary_raw)!=child['summary_sha256']:raise ValueError('SUMMARY_DIGEST')
   summary=json.loads(summary_raw);c=case['constraints'];f=case['forces'];lines=[f'{len(nodes)} {len(cells)} {len(c)} {len(f)}\n']+[row(v) for v in nodes]+[row(v) for v in cells]+[row([v['node'],v['axis'],v['displacement_m']]) for v in c]+[row([v['node'],*v['force_n']]) for v in f]
   source=tmp/f'{n}.in';source.write_text(''.join(lines));uout=tmp/f'{n}.u';fout=tmp/f'{n}.fields'
   ref=json.loads(subprocess.run([str(MFEM),str(source),str(uout),str(fout),str(rotation)],capture_output=True,text=True,check=True,timeout=1800).stdout)
   u=[float(x) for x in uout.read_text().split()];field=[float(x) for x in fout.read_text().split()]
   if len(u)!=3*len(nodes) or len(field)!=96*len(cells) or not all(math.isfinite(x) for x in u+field):raise ValueError('REFERENCE_VALUES')
   actual=[]
   for name,count,components in [('displacement',len(nodes),3),('strain',8*len(cells),6),('stress',8*len(cells),6)]:actual.append(helper.field(path,child,name,'service',count,components)[0])
   references=[u,[field[i+j] for i in range(0,len(field),12) for j in range(6)],[field[i+j] for i in range(0,len(field),12) for j in range(6,12)]]
   errors=[]
   for a,b in zip(actual,references):
    den=math.sqrt(sum(x*x for x in b))
    if not math.isfinite(den) or den<=1e-20:raise ValueError('REFERENCE_SCALE')
    errors.append(math.sqrt(sum((x-y)**2 for x,y in zip(a,b)))/den)
   residuals=[summary['free_relative_residual'],ref['free_relative_residual']];passed=all(math.isfinite(x) and x<=1e-6 for x in errors) and all(math.isfinite(x) and x<=1e-8 for x in residuals)
   results.append({'subdivisions':n,'cells':len(cells),'manifest_sha256':sha(manifest_raw),'input_sha256':sha(raw),'mfem_input_sha256':sha(source.read_bytes()),'relative_l2_displacement_strain_stress':errors,'worker_and_mfem_residual':residuals,'passed':passed})
 report={'status':'passed' if all(r['passed'] for r in results) else 'failed','results':results,'script_sha256':sha(Path(__file__).read_bytes()),'helper_sha256':sha(HELPER.read_bytes()),'mfem_source_sha256':sha(SOURCE.read_bytes()),'mfem_executable_sha256':sha(MFEM.read_bytes()),'cli_sha256':sha(CLI.read_bytes()),'thresholds':{'relative_l2':1e-6,'relative_residual':1e-8},'limitations':['same discrete mesh, nodal loads and constraints','single synthetic orthotropic material and rotation','executable source hash does not prove build chain','no independent CAD transfer or physical calibration','not production qualification or proof of stress convergence']}
 with args.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps(report,indent=2))
 if report['status']!='passed':raise SystemExit(1)
if __name__=='__main__':main()
