#!/usr/bin/env python3
"""Reconstruct Hex8 Gauss fields from independent MFEM nodal displacement."""
import hashlib,itertools,json,math,struct,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];RUN=ROOT/'outputs/stage2-benchmarks/cuboid-refinement-20261027';OUT=ROOT/'outputs/stage2-benchmarks/cuboid-fields-mfem-20261027.json'
MFEM=Path('/tmp/gendesign-mfem-cuboid');CLI=Path('/tmp/gendesign-stage2-fresh-20261026/debug/gendesign')
def sha(raw):return hashlib.sha256(raw).hexdigest()
def norm(v):return math.sqrt(sum(x*x for x in v))
def line(v):return ' '.join(format(x,'.17g') if isinstance(x,float) else str(x) for x in v)+'\n'
def field(path,child,name,expected):
    raw=(path/f'{name}.manifest.json').read_bytes();meta=json.loads(raw)
    if sha(raw)!=child['chunked_fields'][name]['sha256'] or meta['quantity']!=name or meta['location']!='integration_point' or meta['case_id']!='service' or meta['record_count']!=expected:raise ValueError('FIELD_MANIFEST')
    out=[]
    for i,c in enumerate(meta['chunks']):
        b=(path/f'{name}-{i:06}.bin').read_bytes()
        if sha(b)!=c['sha256'] or len(b)!=c['bytes'] or c['start_record']*6!=len(out):raise ValueError('FIELD_CHUNK')
        out.extend(v[0] for v in struct.iter_unpack('<d',b))
    if len(out)!=6*expected or any(not math.isfinite(x) for x in out):raise ValueError('FIELD_DATA')
    return out,sha(raw)
def main():
    signs=[(-1,-1,-1),(1,-1,-1),(1,1,-1),(-1,1,-1),(-1,-1,1),(1,-1,1),(1,1,1),(-1,1,1)]
    gauss=[-1/math.sqrt(3),1/math.sqrt(3)]; E=2e9;nu=.25;mu=E/(2*(1+nu));lam=E*nu/((1+nu)*(1-2*nu));cases=[]
    with tempfile.TemporaryDirectory(prefix='gendesign-cuboid-fields-') as td:
        tmp=Path(td)
        for n in (1,2,4,8):
            bundle=RUN/f'bundle-{n}';raw=(bundle/'manifest.json').read_bytes();m=json.loads(raw);inp=(bundle/'blobs'/m['base_input_sha256']).read_bytes()
            if sha(inp)!=m['base_input_sha256']:raise ValueError('INPUT_DIGEST')
            check=json.loads(subprocess.run([str(CLI),'inspect-research-jacobian',str(bundle)],capture_output=True,text=True,check=True,timeout=120).stdout)
            if check['analysis_admitted'] is not False or check['rectilinear_surface_match']['status']!='matched_parsed_tessellation_only':raise ValueError('BUNDLE_SCOPE')
            study=json.loads(inp)['study'];mesh=study['mesh'];case=study['cases'][0];nodes=mesh['nodes_m'];cells=mesh['cells'];constraints=case['constraints'];forces=case['forces']
            if study['material']!={'young_moduli_pa':[E]*3,'shear_moduli_pa':[mu]*3,'poisson_ratios':[nu]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]} or len(cells)!=n**3 or case['name']!='service':raise ValueError('SCOPE')
            text=[f'{len(nodes)} {len(cells)} {len(constraints)} {len(forces)}\n']+[line(v) for v in nodes]+[line(v) for v in cells]+[line([c['node'],c['axis'],c['displacement_m']]) for c in constraints]+[line([f['node'],*f['force_n']]) for f in forces]
            mfem_input=tmp/f'{n}.in';mfem_input.write_text(''.join(text));mfem_out=tmp/f'{n}.out';run=subprocess.run([str(MFEM),str(mfem_input),str(mfem_out)],capture_output=True,text=True,check=True,timeout=120);ref=json.loads(run.stdout);u=[float(v) for v in mfem_out.read_text().split()]
            if len(u)!=3*len(nodes) or ref['free_relative_residual']>1e-8:raise ValueError('MFEM_SOLUTION')
            path=bundle/'worker/case-000';child=json.loads((path/'manifest.json').read_bytes());ordering_raw=(path/'ordering.json').read_bytes();ordering=json.loads(ordering_raw)
            if sha(ordering_raw)!=child['ordering_sha256'] or ordering['integration_point_records']!='cells array order; x then y then z nested loops, each coordinate [-1/sqrt(3),+1/sqrt(3)]':raise ValueError('ORDERING')
            actual_strain,eh=field(path,child,'strain',8*len(cells));actual_stress,sh=field(path,child,'stress',8*len(cells));strains=[];stresses=[]
            for cell in cells:
                p=[nodes[i] for i in cell];lo=p[0];hi=p[6];length=[hi[a]-lo[a] for a in range(3)]
                if any(not math.isfinite(x) or x<=0 for x in length):raise ValueError('CELL_BOUNDS')
                for i,sign in enumerate(signs):
                    if any(p[i][a]!=(hi[a] if sign[a]>0 else lo[a]) for a in range(3)):raise ValueError('NON_RECTILINEAR')
                for q in itertools.product(gauss,repeat=3):
                    grad=[[0.]*3 for _ in range(3)]
                    for i,sign in enumerate(signs):
                        for a in range(3):
                            others=[j for j in range(3) if j!=a]
                            d=sign[a]*(1+sign[others[0]]*q[others[0]])*(1+sign[others[1]]*q[others[1]])/(4*length[a])
                            for component in range(3):grad[component][a]+=u[3*cell[i]+component]*d
                    e=[grad[0][0],grad[1][1],grad[2][2],grad[0][1]+grad[1][0],grad[1][2]+grad[2][1],grad[2][0]+grad[0][2]];trace=sum(e[:3]);s=[lam*trace+2*mu*e[i] for i in range(3)]+[mu*e[i] for i in range(3,6)]
                    strains.extend(e);stresses.extend(s)
            if min(norm(strains),norm(stresses))<1e-20:raise ValueError('REFERENCE_SCALE')
            strain_error=norm([a-b for a,b in zip(actual_strain,strains)])/norm(strains);stress_error=norm([a-b for a,b in zip(actual_stress,stresses)])/norm(stresses)
            cases.append({'subdivisions':n,'elements':len(cells),'bundle_manifest_sha256':sha(raw),'input_sha256':sha(inp),'mfem_input_sha256':sha(mfem_input.read_bytes()),'strain_manifest_sha256':eh,'stress_manifest_sha256':sh,'strain_relative_l2':strain_error,'stress_relative_l2':stress_error,'passed':strain_error<=1e-6 and stress_error<=1e-6})
    report={'status':'passed' if all(c['passed'] for c in cases) else 'failed','cases':cases,'mfem_executable_sha256':sha(MFEM.read_bytes()),'reference_source_sha256':sha((ROOT/'benchmarks/mfem_cuboid_reference.cpp').read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'relative_field_threshold':1e-6,'limitations':['Python field reconstruction from MFEM displacement, not MFEM-native field export','same discrete mesh and boundary inputs supplied to both solvers','synthetic isotropic material, no physical calibration','no independent CAD face identity or general geometry qualification']}
    OUT.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
    if report['status']!='passed':raise SystemExit(1)
if __name__=='__main__':main()
