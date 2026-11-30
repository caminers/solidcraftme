#!/usr/bin/env python3
"""Compare retained cube meshes to a separately built MFEM discrete solve."""
import argparse,hashlib,json,math,struct,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
RUN=ROOT/'outputs/stage2-benchmarks/cuboid-refinement-extended-20261027'
OUT=ROOT/'outputs/stage2-benchmarks/cuboid-refinement-extended-mfem-20261027.json'
MFEM=Path('/tmp/gendesign-mfem-cuboid')
CLI=Path('/tmp/gendesign-stage2-fresh-20261026/release/gendesign')
def sha(raw):return hashlib.sha256(raw).hexdigest()
def norm(v):return math.sqrt(sum(x*x for x in v))
def line(v):return ' '.join(format(x,'.17g') if isinstance(x,float) else str(x) for x in v)+'\n'
def main():
    parser=argparse.ArgumentParser();parser.add_argument('--run',type=Path,default=RUN);parser.add_argument('--output',type=Path,required=True);parser.add_argument('--require-single-revision',action='store_true');parser.add_argument('--cli',type=Path,default=CLI);parser.add_argument('--mfem',type=Path,default=MFEM);args=parser.parse_args()
    if args.output.exists():raise ValueError('DESTINATION_EXISTS')
    cases=[];revision_identity=None
    with tempfile.TemporaryDirectory(prefix='gendesign-cuboid-mfem-') as td:
        tmp=Path(td)
        for n in (8,16,32):
            bundle=args.run/f'bundle-{n}'; raw=(bundle/'manifest.json').read_bytes();manifest=json.loads(raw);input_bytes=(bundle/'blobs'/manifest['base_input_sha256']).read_bytes()
            revision=manifest['revision'];identity={k:revision[k] for k in ('revision_id','geometry_fingerprint','source','surface','face_map')}
            if revision_identity is None:revision_identity=identity
            elif args.require_single_revision and identity!=revision_identity:raise ValueError('REVISION_IDENTITY_MISMATCH')
            if sha(input_bytes)!=manifest['base_input_sha256']:raise ValueError('INPUT_DIGEST')
            verified=subprocess.run([str(args.cli),'inspect-research-jacobian',str(bundle)],capture_output=True,text=True,check=True,timeout=1800)
            check=json.loads(verified.stdout)
            if check['rectilinear_surface_match']['status']!='matched_parsed_tessellation_only' or check['analysis_admitted'] is not False:raise ValueError('BUNDLE_SCOPE')
            data=json.loads(input_bytes);study=data['study'];mesh=study['mesh'];case=study['cases'][0];mat=study['material']
            if mat!={'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[8e8]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]} or case['name']!='service' or len(mesh['cells'])!=n**3:raise ValueError('MATERIAL_OR_CASE')
            path=bundle/'worker/case-000';child_raw=(path/'manifest.json').read_bytes();child=json.loads(child_raw);field_raw=(path/'displacement.manifest.json').read_bytes();field=json.loads(field_raw);summary_raw=(path/'summary.json').read_bytes();summary=json.loads(summary_raw)
            if sha(field_raw)!=child['chunked_fields']['displacement']['sha256'] or sha(summary_raw)!=child['summary_sha256'] or field['case_id']!='service':raise ValueError('FIELD_IDENTITY')
            u=[]
            for i,c in enumerate(field['chunks']):
                raw_chunk=(path/f'displacement-{i:06}.bin').read_bytes()
                if sha(raw_chunk)!=c['sha256'] or len(raw_chunk)!=c['bytes'] or c['start_record']*3!=len(u):raise ValueError('FIELD_CHUNK')
                u.extend(v[0] for v in struct.iter_unpack('<d',raw_chunk))
            nodes=mesh['nodes_m'];cells=mesh['cells'];constraints=case['constraints'];forces=case['forces']
            lines=[f'{len(nodes)} {len(cells)} {len(constraints)} {len(forces)}\n']+[line(v) for v in nodes]+[line(v) for v in cells]+[line([c['node'],c['axis'],c['displacement_m']]) for c in constraints]+[line([f['node'],*f['force_n']]) for f in forces]
            input_path=tmp/f'{n}.in';input_path.write_text(''.join(lines)); output=tmp/f'{n}.out'
            run=subprocess.run([str(args.mfem),str(input_path),str(output)],capture_output=True,text=True,check=True,timeout=1800);ref=json.loads(run.stdout);v=[float(s) for s in output.read_text().split()]
            if len(v)!=3*len(nodes) or len(u)!=len(v) or norm(v)<1e-20 or abs(ref['applied_work_j'])<1e-20:raise ValueError('REFERENCE_SCALE')
            err=norm([a-b for a,b in zip(u,v)])/norm(v);work=abs(summary['applied_work_j']-ref['applied_work_j'])/abs(ref['applied_work_j']); passed=err<=1e-6 and work<=1e-6 and summary['free_relative_residual']<=1e-8 and ref['free_relative_residual']<=1e-8
            cases.append({'subdivisions':n,'elements':len(cells),'bundle_manifest_sha256':sha(raw),'input_sha256':sha(input_bytes),'mfem_input_sha256':sha(input_path.read_bytes()),'displacement_relative_l2':err,'work_relative_difference':work,'research_residual':summary['free_relative_residual'],'mfem_residual':ref['free_relative_residual'],'passed':passed})
    receipt={'status':'passed' if all(c['passed'] for c in cases) else 'failed','cases':cases,'single_revision_required':args.require_single_revision,'revision_id':revision_identity['revision_id'] if args.require_single_revision else None,'mfem_source_sha256':sha((ROOT/'benchmarks/mfem_cuboid_reference.cpp').read_bytes()),'mfem_executable_sha256':sha(args.mfem.read_bytes()),'cli_sha256':sha(args.cli.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'thresholds':{'relative_displacement_and_work':1e-6,'relative_residual':1e-8},'limitations':['same captured mesh and boundary arrays supplied to both solvers','synthetic isotropic material, no physical calibration','does not independently verify CAD face identity, transfer, or stress fields','same discrete solutions do not prove continuum convergence or production qualification']}
    with args.output.open('x') as f:json.dump(receipt,f,indent=2);f.write('\n')
    print(json.dumps(receipt,indent=2))
    if receipt['status']!='passed':raise SystemExit(1)
if __name__=='__main__':main()
