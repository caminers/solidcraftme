#!/usr/bin/env python3
"""Compare a verified translated prism's saved displacement to the MFEM discrete solution."""
import argparse, hashlib, json, math, struct, subprocess, tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
BUNDLE=ROOT/'outputs/stage2-benchmarks/translated-prism-partition-final-20261027/bundle'
MFEM=Path('/tmp/gendesign-mfem-cuboid')
CLI=ROOT/'target/debug/gendesign'
def sha(data): return hashlib.sha256(data).hexdigest()
def line(values): return ' '.join(format(x,'.17g') if isinstance(x,float) else str(x) for x in values)+'\n'
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--bundle',type=Path,default=BUNDLE);p.add_argument('--mfem',type=Path,default=MFEM);p.add_argument('--cli',type=Path,default=CLI);a=p.parse_args()
    if a.output.exists(): raise ValueError('DESTINATION_EXISTS')
    bundle=a.bundle.resolve();raw=(bundle/'manifest.json').read_bytes();manifest=json.loads(raw);revision=manifest['revision'];face=json.loads((bundle/'blobs'/revision['face_map']['digest']).read_bytes());objects={x['object_id'] for x in face['bindings']}
    if len(objects)!=1: raise ValueError('OBJECT_IDENTITY')
    verified=json.loads(subprocess.run([str(a.cli.resolve()),'inspect-research-cuboid',str(bundle),str(next(iter(objects)))],capture_output=True,text=True,check=True,timeout=180).stdout)
    if verified['bundle_manifest_sha256']!=sha(raw) or verified['revision_id']!=revision['revision_id'] or verified['classification']['status']!='matched_parsed_tessellation_only' or verified['analysis_admitted'] is not False: raise ValueError('BUNDLE_VERIFICATION')
    stored=(bundle/'blobs'/manifest['base_input_sha256']).read_bytes()
    if sha(stored)!=manifest['base_input_sha256']: raise ValueError('INPUT_DIGEST')
    study=json.loads(stored)['study'];mesh=study['mesh'];case=study['cases'][0];material=study['material']
    expected={'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[8e8]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}
    if material!=expected or len(study['cases'])!=1 or case['name']!='service' or len(mesh['cells'])!=512 or len(mesh['nodes_m'])!=729: raise ValueError('FIXTURE_MISMATCH')
    saved=bundle/'worker/case-000';child=json.loads((saved/'manifest.json').read_bytes());field_raw=(saved/'displacement.manifest.json').read_bytes();summary_raw=(saved/'summary.json').read_bytes();field=json.loads(field_raw);summary=json.loads(summary_raw)
    if sha(field_raw)!=child['chunked_fields']['displacement']['sha256'] or sha(summary_raw)!=child['summary_sha256'] or field['case_id']!='service': raise ValueError('FIELD_IDENTITY')
    u=[]
    for i,chunk in enumerate(field['chunks']):
        b=(saved/f'displacement-{i:06}.bin').read_bytes()
        if sha(b)!=chunk['sha256'] or len(b)!=chunk['bytes'] or chunk['start_record']*3!=len(u): raise ValueError('FIELD_CHUNK')
        u.extend(v[0] for v in struct.iter_unpack('<d',b))
    nodes=mesh['nodes_m'];cells=mesh['cells'];constraints=case['constraints'];forces=case['forces']
    lines=[f'{len(nodes)} {len(cells)} {len(constraints)} {len(forces)}\n']+[line(v) for v in nodes]+[line(v) for v in cells]+[line([c['node'],c['axis'],c['displacement_m']]) for c in constraints]+[line([f['node'],*f['force_n']]) for f in forces]
    with tempfile.TemporaryDirectory(prefix='translated-mfem-',dir=ROOT/'.work') as d:
        inp=Path(d)/'case.in';out=Path(d)/'result';inp.write_text(''.join(lines));ref=json.loads(subprocess.run([str(a.mfem.resolve()),str(inp),str(out)],capture_output=True,text=True,check=True,timeout=180).stdout);v=[float(x) for x in out.read_text().split()];input_hash=sha(inp.read_bytes())
    if len(u)!=3*len(nodes) or len(v)!=len(u) or not all(math.isfinite(x) for x in u+v) or not all(math.isfinite(x) for x in (ref['applied_work_j'],ref['free_relative_residual'],summary['applied_work_j'],summary['free_relative_residual'])): raise ValueError('NONFINITE_OR_FIELD_SIZE')
    norm=math.hypot(*v);work_scale=abs(ref['applied_work_j'])
    if norm<1e-20 or work_scale<1e-20: raise ValueError('REFERENCE_SCALE')
    error=math.hypot(*(x-y for x,y in zip(u,v)))/norm;work=abs(summary['applied_work_j']-ref['applied_work_j'])/work_scale
    passed=error<=1e-6 and work<=1e-6 and 0<=summary['free_relative_residual']<=1e-8 and 0<=ref['free_relative_residual']<=1e-8
    result={'status':'passed' if passed else 'failed','revision_id':revision['revision_id'],'bundle_manifest_sha256':sha(raw),'input_sha256':sha(stored),'mfem_input_sha256':input_hash,'mfem_source_sha256':sha((ROOT/'benchmarks/mfem_cuboid_reference.cpp').read_bytes()),'mfem_executable_sha256':sha(a.mfem.read_bytes()),'cli_sha256':sha(a.cli.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'displacement_relative_l2':error,'work_relative_difference':work,'research_residual':summary['free_relative_residual'],'mfem_residual':ref['free_relative_residual'],'limits':{'relative_displacement_and_work':1e-6,'relative_residual':1e-8},'limitations':['same captured mesh and boundary arrays in both solvers','synthetic isotropic material','no independent CAD or boundary transfer verification','no stress-field comparison or convergence study','executable hash does not prove build chain']}
    with a.output.open('x') as f:json.dump(result,f,indent=2,allow_nan=False);f.write('\n')
    print(json.dumps(result,indent=2))
    if not passed: raise SystemExit(1)
if __name__=='__main__':main()
