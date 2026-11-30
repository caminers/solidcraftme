#!/usr/bin/env python3
"""Compare guarded bracket trial fields with an independently assembled MFEM solve."""
import argparse
import hashlib
import importlib.util
import json
import math
from pathlib import Path
import subprocess
import tempfile
import numpy as np

ROOT=Path(__file__).resolve().parents[1]
BUNDLE=ROOT/'outputs/stage2-benchmarks/bracket-chord-research-lifecycle-fixed2-20261027/bundle'
CLI=ROOT/'target/release/gendesign'
MFEM=Path('/tmp/gendesign-mfem-cuboid-fields')
HELPER=ROOT/'scripts/compare-current-hex-backends.py'
# Fixed project benchmark limits, set before running this comparison.
FIELD_LIMIT=1e-6
RESIDUAL_LIMIT=1e-8

def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def line(values):
    return ' '.join(format(x,'.17g') if isinstance(x,float) else str(x) for x in values)+'\n'

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--output',type=Path,required=True);parser.add_argument('--bundle',type=Path,required=True);parser.add_argument('--mfem',type=Path,required=True);a=parser.parse_args()
    global BUNDLE, MFEM
    BUNDLE=a.bundle.resolve()
    MFEM=a.mfem.resolve()
    if a.output.exists():raise ValueError('OUTPUT_EXISTS')
    manifest=json.loads((BUNDLE/'manifest.json').read_bytes());base=BUNDLE/'blobs'/manifest['base_input_sha256']
    if sha(base)!=manifest['base_input_sha256']:raise ValueError('INPUT_DIGEST')
    check=subprocess.run([str(CLI),'inspect-research-summary',str(BUNDLE),'service'],capture_output=True,text=True,timeout=120)
    if check.returncode:raise RuntimeError('BUNDLE_INSPECTION_FAILED: '+check.stderr)
    inspected=json.loads(check.stdout)
    if inspected['job_id']!=manifest['result']['job_id'] or inspected['analysis_admitted'] is not False:raise ValueError('BUNDLE_IDENTITY')
    study=json.loads(base.read_bytes())['study'];mesh=study['mesh'];nodes=mesh['nodes_m'];cells=mesh['cells'];cases=study['cases']
    material={'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[8e8]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}
    if study['material']!=material or len(cases)!=1 or len(cells)!=7728 or cases[0]['name']!='service':raise ValueError('FIXTURE_SCOPE')
    c=cases[0];constraints=c['constraints'];forces=c['forces'];spec=importlib.util.spec_from_file_location('compare_helpers',HELPER);h=importlib.util.module_from_spec(spec);spec.loader.exec_module(h)
    with tempfile.TemporaryDirectory(prefix='chord-mfem-',dir=ROOT/'.work') as td:
        temp=Path(td);inp=temp/'mfem.in';disp=temp/'displacement.txt';fields=temp/'fields.txt'
        inp.write_text(''.join([f'{len(nodes)} {len(cells)} {len(constraints)} {len(forces)}\n']+[line(x) for x in nodes]+[line(x) for x in cells]+[line([x['node'],x['axis'],x['displacement_m']]) for x in constraints]+[line([x['node'],*x['force_n']]) for x in forces]))
        result=subprocess.run([str(MFEM),str(inp),str(disp),str(fields)],capture_output=True,text=True,timeout=600)
        if result.returncode:raise RuntimeError('MFEM_FAILED: '+result.stderr[-2000:])
        ref_summary=json.loads(result.stdout);child=BUNDLE/'worker/case-000';worker_summary=json.loads((child/'summary.json').read_bytes())
        u=h.field(child,'displacement',len(nodes),3);strain=h.field(child,'strain',len(cells)*8,6);stress=h.field(child,'stress',len(cells)*8,6)
        ref_u=np.fromstring(disp.read_text(),sep=' ').reshape(-1,3);ref=np.fromstring(fields.read_text(),sep=' ').reshape(-1,12)
        wr=worker_summary['free_relative_residual'];mr=ref_summary['free_relative_residual'];ww=worker_summary['applied_work_j'];mw=ref_summary['applied_work_j']
        if not math.isfinite(mw) or abs(mw)<=1e-20:raise ValueError('WORK_REFERENCE_SCALE')
        metrics={'displacement_relative_l2':h.relative(u,ref_u),'strain_relative_l2':h.relative(strain,ref[:,:6]),'stress_relative_l2':h.relative(stress,ref[:,6:]),'work_relative':abs(ww-mw)/abs(mw),'worker_residual':wr,'mfem_residual':mr}
        passed=all(math.isfinite(metrics[k]) and metrics[k]<=FIELD_LIMIT for k in ('displacement_relative_l2','strain_relative_l2','stress_relative_l2','work_relative')) and all(math.isfinite(metrics[k]) and metrics[k]<=RESIDUAL_LIMIT for k in ('worker_residual','mfem_residual'))
        report={'status':'passed' if passed else 'failed','project_id':manifest['revision']['study']['project_id'],'revision_id':manifest['revision']['revision_id'],'job_id':manifest['result']['job_id'],
                'manifest_sha256':sha(BUNDLE/'manifest.json'),'input_sha256':sha(base),'mfem_input_sha256':sha(inp),'mfem_displacement_sha256':sha(disp),'mfem_fields_sha256':sha(fields),'cli_sha256':sha(CLI),'mfem_binary_sha256':sha(MFEM),'mfem_source_sha256':sha(ROOT/'benchmarks/mfem_cuboid_fields.cpp'),'helper_sha256':sha(HELPER),'script_sha256':sha(Path(__file__)),
                'metrics':metrics,'limits':{'relative_fields_and_work':FIELD_LIMIT,'residual':RESIDUAL_LIMIT},'nodes':len(nodes),'cells':len(cells),
                'limitations':['both solvers use the same approximate mesh, load and support arrays','synthetic isotropic material, no physical calibration','MFEM executable build provenance not independently established','not a continuum convergence or CAD fidelity proof']}
        with a.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
        print(json.dumps(report,indent=2))
        if not passed:raise SystemExit(1)

if __name__=='__main__':main()
