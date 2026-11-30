#!/usr/bin/env python3
"""Compare research reaction fields and MFEM original-system equilibrium."""
import hashlib,json,math,struct,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];RUN=ROOT/'outputs/stage2-benchmarks/cuboid-refinement-20261027';OUT=ROOT/'outputs/stage2-benchmarks/cuboid-equilibrium-mfem-20261027.json'
MFEM=Path('/tmp/gendesign-mfem-cuboid-equilibrium');CLI=Path('/tmp/gendesign-stage2-fresh-20261026/debug/gendesign')
def sha(b):return hashlib.sha256(b).hexdigest()
def norm(v):return math.sqrt(sum(x*x for x in v))
def cross(a,b):return [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]
def line(v):return ' '.join(format(x,'.17g') if isinstance(x,float) else str(x) for x in v)+'\n'
def main():
    cases=[]
    with tempfile.TemporaryDirectory(prefix='gendesign-cuboid-equilibrium-') as td:
        tmp=Path(td)
        for n in (1,2,4,8):
            bundle=RUN/f'bundle-{n}'; raw=(bundle/'manifest.json').read_bytes();m=json.loads(raw);input_raw=(bundle/'blobs'/m['base_input_sha256']).read_bytes()
            if sha(input_raw)!=m['base_input_sha256']:raise ValueError('INPUT_DIGEST')
            check=json.loads(subprocess.run([str(CLI),'inspect-research-jacobian',str(bundle)],capture_output=True,text=True,check=True,timeout=120).stdout)
            if check['analysis_admitted'] is not False or check['rectilinear_surface_match']['status']!='matched_parsed_tessellation_only':raise ValueError('BUNDLE_SCOPE')
            study=json.loads(input_raw)['study'];mesh=study['mesh'];case=study['cases'][0];material=study['material'];nodes=mesh['nodes_m'];cells=mesh['cells'];constraints=case['constraints'];forces=case['forces']
            if material!={'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[8e8]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]} or case['name']!='service' or len(cells)!=n**3:raise ValueError('FIXTURE_SCOPE')
            path=bundle/'worker/case-000';child=json.loads((path/'manifest.json').read_bytes());field_raw=(path/'reaction.manifest.json').read_bytes();field=json.loads(field_raw);summary_raw=(path/'summary.json').read_bytes();summary=json.loads(summary_raw)
            if sha(field_raw)!=child['chunked_fields']['reaction']['sha256'] or sha(summary_raw)!=child['summary_sha256'] or field['case_id']!='service' or field['record_count']!=len(nodes):raise ValueError('FIELD_IDENTITY')
            values=[]
            for i,c in enumerate(field['chunks']):
                chunk=(path/f'reaction-{i:06}.bin').read_bytes()
                if sha(chunk)!=c['sha256'] or len(chunk)!=c['bytes'] or c['start_record']*3!=len(values):raise ValueError('FIELD_CHUNK')
                values.extend(v[0] for v in struct.iter_unpack('<d',chunk))
            if len(values)!=3*len(nodes) or any(not math.isfinite(x) for x in values):raise ValueError('FIELD_INVALID')
            fixed={(c['node'],c['axis']) for c in constraints}
            if any(values[3*i+a]!=0 for i in range(len(nodes)) for a in range(3) if (i,a) not in fixed):raise ValueError('FREE_REACTION')
            applied=[[0.,0.,0.] for _ in nodes]
            for f in forces:
                for a in range(3):applied[f['node']][a]+=f['force_n'][a]
            forcescale=sum(norm(v) for v in applied);momentscale=sum(norm(cross(p,f)) for p,f in zip(nodes,applied))
            if min(forcescale,momentscale)<=1e-20:raise ValueError('REFERENCE_SCALE')
            reaction=[sum(values[3*i+a] for i in range(len(nodes))) for a in range(3)]
            imbalance=[sum(applied[i][a]+values[3*i+a] for i in range(len(nodes))) for a in range(3)]
            moments=[cross(nodes[i],[applied[i][a]+values[3*i+a] for a in range(3)]) for i in range(len(nodes))];moment=[sum(m[a] for m in moments) for a in range(3)]
            lines=[f'{len(nodes)} {len(cells)} {len(constraints)} {len(forces)}\n']+[line(v) for v in nodes]+[line(v) for v in cells]+[line([c['node'],c['axis'],c['displacement_m']]) for c in constraints]+[line([f['node'],*f['force_n']]) for f in forces]
            inp=tmp/f'{n}.in';inp.write_text(''.join(lines));dest=tmp/f'{n}.out';run=subprocess.run([str(MFEM),str(inp),str(dest)],capture_output=True,text=True,check=True,timeout=120);ref=json.loads(run.stdout)
            metrics={'research_force_imbalance_relative':norm(imbalance)/forcescale,'research_moment_imbalance_relative':norm(moment)/momentscale,'mfem_force_imbalance_relative':norm(ref['force_imbalance_n'])/forcescale,'mfem_moment_imbalance_relative':norm(ref['moment_imbalance_nm'])/momentscale,'reaction_resultant_difference_relative':norm([a-b for a,b in zip(reaction,ref['reaction_force_n'])])/forcescale,'research_free_residual':summary['free_relative_residual'],'mfem_original_free_residual':ref['original_free_relative_residual']}
            passed=all(v<=1e-6 for k,v in metrics.items() if not k.endswith('residual')) and all(v<=1e-8 for k,v in metrics.items() if k.endswith('residual'))
            cases.append({'subdivisions':n,'bundle_manifest_sha256':sha(raw),'input_sha256':sha(input_raw),'reaction_field_sha256':sha(field_raw),'mfem_input_sha256':sha(inp.read_bytes()),'research_reaction_n':reaction,'mfem_reaction_n':ref['reaction_force_n'],'metrics':metrics,'passed':passed})
    report={'status':'passed' if all(c['passed'] for c in cases) else 'failed','cases':cases,'mfem_source_sha256':sha((ROOT/'benchmarks/mfem_cuboid_equilibrium.cpp').read_bytes()),'mfem_executable_sha256':sha(MFEM.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['both solvers use the same captured mesh and boundary arrays','research residual is reported by the solver; MFEM residual is independently assembled','synthetic material and loads; no physical calibration','not independent CAD identity or stress-field validation']}
    OUT.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
    if report['status']!='passed':raise SystemExit(1)
if __name__=='__main__':main()
