#!/usr/bin/env python3
"""Independent discrete MFEM check of retained synthetic material sensitivity."""
import argparse,hashlib,json,math,platform,subprocess,tempfile
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks/material-sensitivity-synthetic-20261027/review-sensitivity';OUT=ROOT/'outputs/stage2-benchmarks/material-sensitivity-mfem-20261027.json';MFEM=Path('/tmp/gendesign-mfem-variable-orthotropic');LIB=Path('/tmp/stage2-mfem-build/libmfem.a');ARCHIVE=Path('/tmp/stage2-mfem-4.10.tar.gz');SOURCE=ROOT/'benchmarks/mfem_variable_orthotropic_fields.cpp'
sha=lambda b:hashlib.sha256(b).hexdigest()
def line(v):return ' '.join(format(x,'.17g') if isinstance(x,float) else str(x) for x in v)+'\n'
def main():
 parser=argparse.ArgumentParser();parser.add_argument('--output',type=Path,default=OUT);args=parser.parse_args()
 if args.output.exists():raise ValueError('DESTINATION_EXISTS')
 receipt=json.loads((BASE/'receipt.json').read_bytes());expected=['baseline','g23-low','g23-high']
 if [x['scenario'] for x in receipt['runs']]!=expected:raise ValueError('SCENARIO_SET')
 reports=[];reference_displacements=[];baseline_input=None
 with tempfile.TemporaryDirectory(prefix='material-sensitivity-mfem-',dir=ROOT/'.work') as td:
  td=Path(td);base_material=None;low_input=None
  def solve(data,material,tag):
   mesh=data['mesh'];nodes=mesh['nodes_m'];cells=mesh['cells'];constraints=data['constraints'];forces=data['forces'];E=material['young_moduli_pa'];G=material['shear_moduli_pa'];nu=material['poisson_ratios'];R=material['material_to_part']
   S=np.diag(1/np.asarray(E,dtype=float));S[0,1]=S[1,0]=-nu[0]/E[0];S[1,2]=S[2,1]=-nu[1]/E[1];S[2,0]=S[0,2]=-nu[2]/E[2]
   if not np.isfinite(S).all() or np.linalg.eigvalsh(S).min()<=0 or min(G)<=0:raise ValueError('MATERIAL_NOT_POSITIVE_DEFINITE')
   inp=td/(tag+'.in');params=td/(tag+'.material');disp=td/(tag+'.displacement');fields=td/(tag+'.fields')
   lines=[f'{len(nodes)} {len(cells)} {len(constraints)} {len(forces)}\n']+[line(v) for v in nodes]+[line(v) for v in cells]+[line([c['node'],c['axis'],c['displacement_m']]) for c in constraints]+[line([f['node'],*f['force_n']]) for f in forces]
   inp.write_text(''.join(lines));params.write_text(line(E)+line(G)+line(nu)+''.join(line(row) for row in R))
   run=subprocess.run([str(MFEM),str(inp),str(disp),str(fields),str(params)],capture_output=True,text=True,timeout=120,check=True);summary=json.loads(run.stdout);v=np.asarray([float(x) for x in disp.read_text().split()]);
   if len(v)!=len(nodes)*3 or not np.isfinite(v).all() or not math.isfinite(summary['free_relative_residual']) or not 0<=summary['free_relative_residual']<=1e-8 or not math.isfinite(summary['applied_work_j']):raise ValueError('MFEM_RESULT_INVALID')
   return summary,v,{'mfem_input_sha256':sha(inp.read_bytes()),'material_parameters_sha256':sha(params.read_bytes()),'mfem_displacement_sha256':sha(disp.read_bytes()),'mfem_fields_sha256':sha(fields.read_bytes())}
  for r in receipt['runs']:
   name=r['scenario'];input_bytes=(BASE/(name+'-input.json')).read_bytes();result_bytes=(BASE/(name+'-result.json')).read_bytes()
   if sha(input_bytes)!=r['input_sha256'] or sha(result_bytes)!=r['result_sha256']:raise ValueError('RETAINED_DIGEST')
   data=json.loads(input_bytes);rust=json.loads(result_bytes);material=data['material']
   if name=='baseline':
    base_material=material;baseline_input=data
    if material!={'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[8e8]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}:raise ValueError('BASELINE_MATERIAL_INVALID')
   else:
    if any(data[k]!=baseline_input[k] for k in ('mesh','forces','constraints')):raise ValueError('CASE_CHANGED')
    expected_material=json.loads(json.dumps(base_material));expected_material['shear_moduli_pa'][1]=6e8 if name=='g23-low' else 1e9
    if material!=expected_material:raise ValueError('PERTURBATION_INVALID')
   if name=='g23-low':low_input=data
   reference,v,hashes=solve(data,material,name);u=np.asarray(rust['displacement_m']).reshape(-1);norm=np.linalg.norm(v);work=abs(reference['applied_work_j'])
   if len(u)!=len(v) or not np.isfinite(u).all() or norm<=1e-20 or work<=1e-20:raise ValueError('REFERENCE_SCALE')
   displacement=float(np.linalg.norm(u-v)/norm);difference=abs(rust['applied_work_j']-reference['applied_work_j'])/work
   if not all(map(math.isfinite,[displacement,difference,rust['free_relative_residual']])) or displacement>1e-6 or difference>1e-6 or not 0<=rust['free_relative_residual']<=1e-8:raise ValueError('SOLVER_MISMATCH: '+name)
   reports.append({'scenario':name,'displacement_relative_l2':displacement,'work_relative_difference':difference,'rust_residual':rust['free_relative_residual'],'mfem_residual':reference['free_relative_residual'],**hashes});reference_displacements.append(v)
  wrong,wrong_u,wrong_hash=solve(low_input,base_material,'wrong-low-material');control=float(np.linalg.norm(wrong_u-reference_displacements[1])/np.linalg.norm(reference_displacements[1]))
  if not math.isfinite(control) or control<=1e-4:raise ValueError('SENSITIVITY_CONTROL_FAILED')
 result={'status':'passed','cases':reports,'wrong_material_control_relative_l2':control,'wrong_material_control_hashes':wrong_hash,'sensitivity_receipt_sha256':sha((BASE/'receipt.json').read_bytes()),'mfem_source_sha256':sha(SOURCE.read_bytes()),'mfem_executable_sha256':sha(MFEM.read_bytes()),'mfem_library_sha256':sha(LIB.read_bytes()),'mfem_archive_sha256':sha(ARCHIVE.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'spec_sha256':sha((ROOT/'docs/benchmarks/stage-2-numerics.md').read_bytes()),'numpy_version':np.__version__,'platform':platform.platform(),'limitations':['library, archive and executable hashes do not prove build provenance','same discrete mesh, loads, restraints and material supplied to both solvers','one synthetic unqualified case, not continuum or physical qualification','MFEM field files hashed but not compared in this check']}
 with args.output.open('x') as f:json.dump(result,f,indent=2,allow_nan=False);f.write('\n')
 print(json.dumps(result,indent=2))
if __name__=='__main__':main()
