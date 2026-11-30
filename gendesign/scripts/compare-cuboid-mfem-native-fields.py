#!/usr/bin/env python3
"""Compare retained Hex8 fields with MFEM's native physical vector gradients."""
import argparse
import hashlib
import importlib.util
import json
import math
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
RUN = ROOT / 'outputs/stage2-benchmarks/cuboid-refinement-20261027'
PREVIOUS = ROOT / 'scripts/compare-cuboid-fields-mfem.py'
spec = importlib.util.spec_from_file_location('previous_field_audit', PREVIOUS)
base = importlib.util.module_from_spec(spec)
spec.loader.exec_module(base)
sha = lambda b: hashlib.sha256(b).hexdigest()
SIGNS = [(-1,-1,-1),(1,-1,-1),(1,1,-1),(-1,1,-1),(-1,-1,1),(1,-1,1),(1,1,1),(-1,1,1)]

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--mfem', type=Path, required=True)
    parser.add_argument('--mfem-library', type=Path, required=True)
    parser.add_argument('--mfem-archive', type=Path, required=True)
    parser.add_argument('--cli', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--run', type=Path, default=RUN)
    parser.add_argument('--divisions', type=int, nargs='+', default=[1,2,4,8])
    parser.add_argument('--require-single-revision', action='store_true')
    args = parser.parse_args()
    if args.output.exists():
        raise ValueError('DESTINATION_EXISTS')
    if not args.divisions or len(set(args.divisions)) != len(args.divisions) or any(n <= 0 or n > 48 for n in args.divisions):
        raise ValueError('DIVISIONS_INVALID')
    cases = []; revision_identity = None
    with tempfile.TemporaryDirectory(prefix='gendesign-mfem-native-fields-') as directory:
        tmp = Path(directory)
        for n in args.divisions:
            bundle = args.run / f'bundle-{n}'
            raw = (bundle / 'manifest.json').read_bytes()
            manifest = json.loads(raw)
            revision = manifest['revision']; identity = {k:revision[k] for k in ('revision_id','geometry_fingerprint','source','surface','face_map')}
            if revision_identity is None: revision_identity = identity
            elif args.require_single_revision and identity != revision_identity: raise ValueError('REVISION_IDENTITY_MISMATCH')
            inp = (bundle / 'blobs' / manifest['base_input_sha256']).read_bytes()
            if sha(inp) != manifest['base_input_sha256']:
                raise ValueError('INPUT_DIGEST')
            verified = json.loads(subprocess.run([str(args.cli),'inspect-research-jacobian',str(bundle)],capture_output=True,text=True,check=True,timeout=120).stdout)
            if verified['analysis_admitted'] is not False or verified['rectilinear_surface_match']['status'] != 'matched_parsed_tessellation_only':
                raise ValueError('BUNDLE_SCOPE')
            study = json.loads(inp)['study']; mesh = study['mesh']; nodes = mesh['nodes_m']; cells = mesh['cells']
            if len(study['cases']) != 1 or len(cells) != n**3:
                raise ValueError('CASE_SCOPE')
            case = study['cases'][0]
            expected_material = {'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[0.8e9]*3,'poisson_ratios':[0.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}
            if case['name'] != 'service' or study['material'] != expected_material:
                raise ValueError('MATERIAL_OR_CASE')
            for cell in cells:
                points = [nodes[i] for i in cell]; lo,hi = points[0],points[6]
                if any(not math.isfinite(hi[a]-lo[a]) or hi[a] <= lo[a] for a in range(3)):
                    raise ValueError('CELL_BOUNDS')
                if any(points[i][a] != (hi[a] if sign[a]>0 else lo[a]) for i,sign in enumerate(SIGNS) for a in range(3)):
                    raise ValueError('NON_RECTILINEAR')
            constraints,forces = case['constraints'],case['forces']
            text = [f'{len(nodes)} {len(cells)} {len(constraints)} {len(forces)}\n'] + [base.line(v) for v in nodes] + [base.line(v) for v in cells] + [base.line([c['node'],c['axis'],c['displacement_m']]) for c in constraints] + [base.line([f['node'],*f['force_n']]) for f in forces]
            input_path=tmp/f'{n}.in'; displacement=tmp/f'{n}.displacement'; fields=tmp/f'{n}.fields';input_path.write_text(''.join(text))
            run=subprocess.run([str(args.mfem),str(input_path),str(displacement),str(fields)],capture_output=True,text=True,check=True,timeout=120)
            reference=json.loads(run.stdout);values=[float(s) for s in fields.read_text().split()]
            if len(values)!=len(cells)*8*12 or not all(math.isfinite(v) for v in values) or not math.isfinite(reference['free_relative_residual']) or reference['free_relative_residual']>1e-8:
                raise ValueError('MFEM_FIELD_OR_RESIDUAL')
            path=bundle/'worker/case-000'; child=json.loads((path/'manifest.json').read_bytes())
            ordering=(path/'ordering.json').read_bytes()
            if sha(ordering)!=child['ordering_sha256'] or json.loads(ordering)['integration_point_records']!='cells array order; x then y then z nested loops, each coordinate [-1/sqrt(3),+1/sqrt(3)]':
                raise ValueError('ORDERING')
            summary=(path/'summary.json').read_bytes()
            if sha(summary)!=child['summary_sha256']:
                raise ValueError('SUMMARY_DIGEST')
            residual=json.loads(summary)['free_relative_residual']
            if not math.isfinite(residual) or residual>1e-8:
                raise ValueError('RESEARCH_RESIDUAL')
            strain,eh=base.field(path,child,'strain',len(cells)*8);stress,sh=base.field(path,child,'stress',len(cells)*8)
            ref_strain=[values[i+j] for i in range(0,len(values),12) for j in range(6)]
            ref_stress=[values[i+j] for i in range(0,len(values),12) for j in range(6,12)]
            if min(base.norm(ref_strain),base.norm(ref_stress))<1e-20:
                raise ValueError('REFERENCE_SCALE')
            e=base.norm([a-b for a,b in zip(strain,ref_strain)])/base.norm(ref_strain)
            s=base.norm([a-b for a,b in zip(stress,ref_stress)])/base.norm(ref_stress)
            cases.append({'subdivisions':n,'elements':len(cells),'bundle_manifest_sha256':sha(raw),'input_sha256':sha(inp),'mfem_input_sha256':sha(input_path.read_bytes()),'mfem_fields_sha256':sha(fields.read_bytes()),'strain_manifest_sha256':eh,'stress_manifest_sha256':sh,'strain_relative_l2':e,'stress_relative_l2':s,'mfem_residual':reference['free_relative_residual'],'worker_residual':residual,'passed':e<=1e-6 and s<=1e-6})
    report={'status':'passed' if all(c['passed'] for c in cases) else 'failed','cases':cases,'single_revision_required':args.require_single_revision,'revision_id':revision_identity['revision_id'] if args.require_single_revision else None,'source_sha256':sha((ROOT/'benchmarks/mfem_cuboid_fields.cpp').read_bytes()),'mfem_executable_sha256':sha(args.mfem.read_bytes()),'mfem_library_sha256':sha(args.mfem_library.read_bytes()),'mfem_archive_sha256':sha(args.mfem_archive.read_bytes()),'numerical_spec_sha256':sha((ROOT/'docs/benchmarks/stage-2-numerics.md').read_bytes()),'cli_sha256':sha(args.cli.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'field_helper_sha256':sha(PREVIOUS.read_bytes()),'limits':{'relative_field_l2':1e-6,'free_relative_residual':1e-8},'limitations':['library and archive hashes record supplied files, not proof of how executable was built','same mesh and boundary inputs used by both solvers','isotropic synthetic fixture; no physical calibration','no independent CAD identity or general geometry qualification','does not prove continuum convergence or production backend qualification']}
    with args.output.open('x') as f:
        json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps(report,indent=2))
    if report['status']!='passed':
        raise SystemExit(1)

if __name__=='__main__':
    main()
