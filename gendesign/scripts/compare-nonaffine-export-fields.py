#!/usr/bin/env python3
"""Independent dense tensor-energy assembly versus exported Hex8 research fields."""
import hashlib
import itertools
import json
import math
import os
import subprocess
import tempfile
from contextlib import nullcontext
from pathlib import Path
import numpy as np

ROOT=Path(__file__).resolve().parents[1]
WORKER=Path(os.environ.get('GENDESIGN_NONAFFINE_WORKER', ROOT/'target/debug/gendesign-research-worker'))
VERIFY=Path(os.environ.get('GENDESIGN_NONAFFINE_VERIFIER', ROOT/'target/debug/examples/verify_multicase'))
OUT=Path(os.environ.get('GENDESIGN_NONAFFINE_OUTPUT', ROOT/'outputs/stage2-benchmarks/nonaffine-export-fields.json'))
ARTIFACTS=Path(os.environ['GENDESIGN_NONAFFINE_ARTIFACTS']) if os.environ.get('GENDESIGN_NONAFFINE_ARTIFACTS') else None
if ARTIFACTS:
    if OUT.exists():raise ValueError('OUTPUT_EXISTS')
    ARTIFACTS.mkdir()
sha=lambda b:hashlib.sha256(b).hexdigest()
SIGNS=np.array([[-1,-1,-1],[1,-1,-1],[1,1,-1],[-1,1,-1],[-1,-1,1],[1,-1,1],[1,1,1],[-1,1,1]],dtype=float)
a=math.pi/6; R=np.array([[math.cos(a),-math.sin(a),0],[math.sin(a),math.cos(a),0],[0,0,1]])
E=np.array([10e9,5e9,3e9]);G=np.array([2e9,1.2e9,1.5e9]); nu=[0.2,0.15,0.1]
S=np.array([[1/E[0],-nu[0]/E[0],-nu[2]/E[2]],[-nu[0]/E[0],1/E[1],-nu[1]/E[1]],[-nu[2]/E[2],-nu[1]/E[1],1/E[2]]])
C=np.linalg.inv(S)

def stress(eps):
    local=R.T@eps@R
    out=np.diag(C@np.diag(local))
    for (i,j),modulus in zip([(0,1),(1,2),(2,0)],G):out[i,j]=out[j,i]=2*modulus*local[i,j]
    return R@out@R.T

def voigt_strain(e):return np.array([e[0,0],e[1,1],e[2,2],2*e[0,1],2*e[1,2],2*e[2,0]])
def voigt_stress(s):return np.array([s[0,0],s[1,1],s[2,2],s[0,1],s[1,2],s[2,0]])
def index(i,j,k):return 9*i+3*j+k
nodes=[]
for i,j,k in itertools.product(range(3),repeat=3):
    x,y,z=i/2,j/2,k/2
    nodes.append([x+0.07*y*z,y+0.05*x*z,z+0.04*x*y])
cells=[]
for i,j,k in itertools.product(range(2),repeat=3):
    cells.append([index(i,j,k),index(i+1,j,k),index(i+1,j+1,k),index(i,j+1,k),index(i,j,k+1),index(i+1,j,k+1),index(i+1,j+1,k+1),index(i,j+1,k+1)])
nodes=np.array(nodes); ndof=nodes.size; stiffness=np.zeros((ndof,ndof)); quadrature=[]
g=1/math.sqrt(3)
for cell in cells:
    coords=nodes[cell]; dofs=np.array([3*n+d for n in cell for d in range(3)])
    for point in itertools.product([-g,g],repeat=3):
        grad_natural=np.array([[SIGNS[n,q]*np.prod([1+SIGNS[n,t]*point[t] for t in range(3) if t!=q])/8 for q in range(3)] for n in range(8)])
        jac=coords.T@grad_natural; det=np.linalg.det(jac)
        if det<=0:raise ValueError('reference mesh inverted')
        grad=grad_natural@np.linalg.inv(jac)
        basis=np.empty((24,3,3))
        for n in range(8):
            for axis in range(3):
                unit=np.eye(3)[axis];basis[3*n+axis]=(np.outer(unit,grad[n])+np.outer(grad[n],unit))/2
        stresses=np.array([stress(e) for e in basis])
        local=np.einsum('aij,bij->ab',basis,stresses)*det
        stiffness[np.ix_(dofs,dofs)]+=local
        quadrature.append((dofs,basis))
if np.linalg.norm(stiffness-stiffness.T)/np.linalg.norm(stiffness)>1e-12:raise ValueError('reference stiffness asymmetric')
fixed=np.array([3*index(0,j,k)+axis for j,k,axis in itertools.product(range(3),range(3),range(3))]);free=np.setdiff1d(np.arange(ndof),fixed)
constraints=[{'node':int(d//3),'axis':int(d%3),'displacement_m':0.0} for d in fixed]
load_cases=[]
for case_id in range(2):
    forces=[]
    for j,k in itertools.product(range(3),repeat=2):
        v=[1.0+j, -5.0*(1+j/3), 2.0+k] if case_id==0 else [-2.0-k, 1.0+j, 4.0*(1+k/3)]
        forces.append({'node':index(2,j,k),'force_n':v})
    load_cases.append({'name':f'nonaffine-{case_id}','constraints':constraints,'forces':forces})
request={'schema_version':1,'revision_id':'synthetic-nonaffine-field-check','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes.tolist(),'cells':cells},'material':{'young_moduli_pa':E.tolist(),'shear_moduli_pa':G.tolist(),'poisson_ratios':nu,'material_to_part':R.tolist()},'cases':load_cases}}
raw=json.dumps(request,separators=(',',':'),allow_nan=False).encode();reports=[]
with (nullcontext(str(ARTIFACTS)) if ARTIFACTS else tempfile.TemporaryDirectory(prefix='gendesign-nonaffine-')) as td:
    temp=Path(td);inp=temp/'input.json';out=temp/'worker';inp.write_bytes(raw)
    subprocess.run([str(WORKER),str(inp),str(out)],check=True,capture_output=True,text=True,timeout=45)
    verified=subprocess.run([str(VERIFY),str(out),str(inp),sha(raw)],check=True,capture_output=True,text=True,timeout=45)
    verification=json.loads(verified.stdout)
    if ARTIFACTS:(temp/'verification.json').write_text(verified.stdout)
    if [c['case_id'] for c in verification['cases']] != [c['name'] for c in load_cases]:raise ValueError('VERIFIED_CASE_IDENTITY')
    for c in verification['cases']:
        balance=c['global_equilibrium']
        if balance['qualification']!='research_only_unqualified' or balance['relative_force_imbalance']>1e-6 or balance['relative_moment_imbalance']>1e-6:raise ValueError('VERIFIED_GLOBAL_BALANCE')
    top=json.loads((out/'manifest.json').read_bytes())
    for i,case in enumerate(load_cases):
        f=np.zeros(ndof)
        for entry in case['forces']:f[3*entry['node']:3*entry['node']+3]+=entry['force_n']
        u=np.zeros(ndof);u[free]=np.linalg.solve(stiffness[np.ix_(free,free)],f[free])
        reaction=np.zeros(ndof);reaction[fixed]=(stiffness@u-f)[fixed]
        strains=[];stresses=[]
        for dofs,basis in quadrature:
            eps=np.einsum('a,aij->ij',u[dofs],basis);strains.append(voigt_strain(eps));stresses.append(voigt_stress(stress(eps)))
        reference={'displacement':u.reshape(-1,3),'reaction':reaction.reshape(-1,3),'strain':np.asarray(strains),'stress':np.asarray(stresses)}
        entry=top['cases'][i];child=out/entry['directory'];m=json.loads((child/'manifest.json').read_bytes());errs={}
        for quantity,expected in reference.items():
            pointer=m['chunked_fields'][quantity]; manifest_bytes=(child/pointer['file']).read_bytes()
            if sha(manifest_bytes)!=pointer['sha256']:raise ValueError('field manifest digest mismatch')
            field=json.loads(manifest_bytes);records=[]
            for j,chunk in enumerate(field['chunks']):
                data=(child/f'{quantity}-{j:06}.bin').read_bytes()
                if len(data)!=chunk['bytes'] or sha(data)!=chunk['sha256'] or chunk['start_record']!=len(records):raise ValueError('field chunk mismatch')
                records.extend(np.frombuffer(data,dtype='<f8').reshape(-1,expected.shape[1]))
            actual=np.asarray(records)
            if actual.shape!=expected.shape or not np.isfinite(actual).all() or np.linalg.norm(expected)==0:raise ValueError('bad field values')
            errs[quantity]=float(np.linalg.norm(actual-expected)/np.linalg.norm(expected))
        summary_bytes=(child/'summary.json').read_bytes()
        if sha(summary_bytes)!=m['summary_sha256']:raise ValueError('summary digest mismatch')
        summary=json.loads(summary_bytes);variation=float(np.linalg.norm(reference['strain']-np.mean(reference['strain'],axis=0))/np.linalg.norm(reference['strain']))
        energy=float(.5*u@stiffness@u);work=float(f@u)
        if not (math.isfinite(energy) and energy>0 and math.isfinite(work) and work>0):raise ValueError('ENERGY_REFERENCE_SCALE')
        energy_error=abs(summary['strain_energy_j']-energy)/energy
        work_error=abs(summary['applied_work_j']-work)/work
        balance_error=abs(2*summary['strain_energy_j']-summary['applied_work_j']-summary['constraint_work_j'])/(2*energy)
        passed=all(v<=1e-6 for v in errs.values()) and summary['free_relative_residual']<=1e-8 and variation>0.01 and max(energy_error,work_error,balance_error)<=1e-6
        reports.append({'case':case['name'],'relative_l2':errs,'strain_spatial_variation':variation,'free_relative_residual':summary['free_relative_residual'],'reference_strain_energy_j':energy,'reference_applied_work_j':work,'relative_strain_energy_error':energy_error,'relative_applied_work_error':work_error,'energy_balance_scaled_error':balance_error,'passed':passed})
result={'fixture':'distorted_2x2x2_hex8_orthotropic_load_driven','input_sha256':sha(raw),'worker_sha256':sha(WORKER.read_bytes()),'verifier_sha256':sha(VERIFY.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'numpy_version':np.__version__,'nodes':len(nodes),'elements':len(cells),'gauss_records_per_case':len(quadrature),'tolerance_relative_l2':1e-6,'cases':reports,'verified_global_equilibrium':verification['cases'],'artifacts':str(ARTIFACTS) if ARTIFACTS else None,'passed':all(r['passed'] for r in reports),'qualification':'research_only_unqualified','limitations':['independent dense assembly solves same discrete mesh and uses the same quadrature convention','synthetic geometry and material; no CAD mapping, mesh convergence or physical calibration']}
OUT.write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
if not result['passed']:raise SystemExit('comparison failed')
