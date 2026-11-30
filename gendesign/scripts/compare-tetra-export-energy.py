#!/usr/bin/env python3
"""Analytical rotated-orthotropic affine Tet4 exported energy cross-check."""
import hashlib,json,math,subprocess,tempfile
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';WORKER=ROOT/'target/debug/examples/experimental_worker';IMPORTER=ROOT/'target/debug/examples/import_research'
def sha(b):return hashlib.sha256(b).hexdigest()
angle=math.pi/6;r=np.array([[math.cos(angle),-math.sin(angle),0],[math.sin(angle),math.cos(angle),0],[0,0,1]])
nodes=np.array([[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[0.,0.,1.],[1.,0.,1.],[1.,1.,1.],[0.,1.,1.]])
cells=[[0,1,2,6],[0,2,3,6],[0,3,7,6],[0,7,4,6],[0,4,5,6],[0,5,1,6]]
mat={'young_moduli_pa':[10e9,5e9,3e9],'shear_moduli_pa':[2e9,1.2e9,1.5e9],'poisson_ratios':[.2,.15,.1],'material_to_part':r.tolist()}
def tensor(v):return np.array([[v[0],v[3]/2,v[5]/2],[v[3]/2,v[1],v[4]/2],[v[5]/2,v[4]/2,v[2]]])
def reference(v):
    local=r.T@tensor(v)@r;e1,e2,e3=mat['young_moduli_pa'];n12,n23,n31=mat['poisson_ratios'];compliance=np.array([[1/e1,-n12/e1,-n31/e3],[-n12/e1,1/e2,-n23/e2],[-n31/e3,-n23/e2,1/e3]])
    stress=np.diag(np.linalg.solve(compliance,np.diag(local)))
    for a,b,g in [(0,1,2e9),(1,2,1.2e9),(2,0,1.5e9)]:stress[a,b]=stress[b,a]=2*g*local[a,b]
    p=r@stress@r.T;return np.array([p[0,0],p[1,1],p[2,2],p[0,1],p[1,2],p[2,0]])
strains=[[.0001,-.0002,.00005,.0003,.0001,-.0001],[-.00015,.00012,.00008,-.0002,.00017,.00009]];results=[]
with tempfile.TemporaryDirectory(prefix='gendesign-tetra-energy-') as temp:
    td=Path(temp)
    for index,strain in enumerate(strains):
        u=np.array([tensor(strain)@p for p in nodes]);forces=[] if index==0 else [{'node':1,'force_n':[50.,-30.,20.]}]
        constraints=[{'node':i,'axis':j,'displacement_m':float(u[i,j])} for i in range(8) for j in range(3)]
        request={'schema_version':1,'revision_id':'synthetic-tetra-affine','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'case':{'mesh':{'nodes_m':nodes.tolist(),'cells':cells},'material':mat,'constraints':constraints,'forces':forces}}
        raw=json.dumps(request,separators=(',',':'),allow_nan=False).encode();inp=td/f'input-{index}.json';dest=td/f'worker-{index}';inp.write_bytes(raw)
        subprocess.run([str(WORKER),str(inp),str(dest)],check=True,capture_output=True,text=True,timeout=30)
        subprocess.run([str(IMPORTER),str(td/f'store-{index}'),str(dest),request['revision_id'],sha(raw),request['source_surface_sha256'],request['process_sha256']],check=True,capture_output=True,text=True,timeout=30)
        top=json.loads((dest/'manifest.json').read_bytes());summary_raw=(dest/'summary.json').read_bytes()
        if top['input_sha256']!=sha(raw) or top['summary_sha256']!=sha(summary_raw):raise ValueError('summary identity')
        summary=json.loads(summary_raw);fields={}
        for name,components in [('displacement',3),('reaction',3),('stress',6),('strain',6)]:
            pointer=top['chunked_fields'][name];mraw=(dest/pointer['file']).read_bytes()
            if sha(mraw)!=pointer['sha256']:raise ValueError('field manifest digest')
            fm=json.loads(mraw);chunks=[];count=0
            for j,c in enumerate(fm['chunks']):
                data=(dest/f'{name}-{j:06}.bin').read_bytes()
                if len(data)!=c['bytes'] or sha(data)!=c['sha256'] or c['start_record']!=count:raise ValueError('field chunk')
                arr=np.frombuffer(data,dtype='<f8').reshape(-1,components);chunks.append(arr);count+=len(arr)
            fields[name]=np.concatenate(chunks)
        stress=reference(strain);energy=.5*float(stress@np.asarray(strain));scale=2*abs(energy)
        if scale<1e-12:raise ValueError('zero scale')
        work=sum(float(np.dot(f['force_n'],u[f['node']])) for f in forces);reaction_work=float(np.sum(fields['reaction']*u))
        errors={'strain_l2':float(np.linalg.norm(fields['strain']-np.asarray(strain))/(math.sqrt(6)*np.linalg.norm(strain))),'stress_l2':float(np.linalg.norm(fields['stress']-stress)/(math.sqrt(6)*np.linalg.norm(stress))),'displacement_l2':float(np.linalg.norm(fields['displacement']-u)/np.linalg.norm(u)),'energy_scaled':abs(summary['strain_energy_j']-energy)/scale,'force_work_scaled':abs(summary['applied_work_j']-work)/scale,'reaction_work_scaled':abs(summary['constraint_work_j']-reaction_work)/scale,'analytical_balance_scaled':abs(2*energy-work-reaction_work)/scale,'reported_balance_scaled':abs(summary['energy_balance_error_j'])/scale}
        results.append({'case':index,'input_sha256':sha(raw),'expected_energy_j':energy,'force_dot_displacement_j':work,'reaction_dot_displacement_j':reaction_work,'errors':errors,'passed':all(v<=1e-6 for v in errors.values())})
report={'script_sha256':sha(Path(__file__).read_bytes()),'worker_sha256':sha(WORKER.read_bytes()),'artifact_importer_sha256':sha(IMPORTER.read_bytes()),'cases':results,'threshold':1e-6,'passed':all(x['passed'] for x in results),'qualification':'research_only_unqualified','limitations':['synthetic affine prescribed displacement on one six-tet cube','not time-integrated work, independent CAD, general meshes or physical material validation']}
(OUT/'tetra-export-energy.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if not report['passed']:raise SystemExit(1)
