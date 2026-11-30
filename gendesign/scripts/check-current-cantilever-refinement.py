#!/usr/bin/env python3
"""Verify current-worker bending fields and both final refinement transitions."""
import argparse
from fractions import Fraction
import hashlib
import importlib.util
import json
import math
import os
from pathlib import Path
import shutil
import subprocess
import time
import numpy as np

ROOT=Path(__file__).resolve().parents[1]
SPEC=ROOT/'docs/benchmarks/cantilever-current-refinement.md'
LEVELS=(8,10,12,16)
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()


def require(ok,message):
    if not ok:raise ValueError(message)


def fixture(n):
    nx=4*n
    def index(i,j,k):return (k*(n+1)+j)*(nx+1)+i
    nodes=[[8*i/nx,j/n,k/n] for k in range(n+1) for j in range(n+1) for i in range(nx+1)]
    cells=[[index(i+dx,j+dy,k+dz) for dx,dy,dz in ((0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1))] for k in range(n) for j in range(n) for i in range(nx)]
    fixed=[{'node':index(0,j,k),'axis':a,'displacement_m':0.0} for k in range(n+1) for j in range(n+1) for a in range(3)]
    forces=[]
    for k in range(n+1):
        for j in range(n+1):
            weight=Fraction((1 if j in (0,n) else 2)*(1 if k in (0,n) else 2),4*n*n)
            forces.append({'node':index(nx,j,k),'force_n':[0.0,-float(weight),0.0]})
    material={'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[2e9/(2*(1+.3))]*3,'poisson_ratios':[.3]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}
    payload={'schema_version':1,'revision_id':'synthetic-uniform-traction-cantilever-v1','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes,'cells':cells},'material':material,'cases':[{'name':'cantilever','constraints':fixed,'forces':forces}]}}
    require(nodes[index(nx,n//2,n//2)]==[8.0,.5,.5],'fixed sample moved')
    require(len(cells)==4*n**3 and len(fixed)==3*(n+1)**2 and len(forces)==(n+1)**2,'fixture counts')
    f=np.array([v['force_n'] for v in forces]);p=np.array([nodes[v['node']] for v in forces]);resultant=f.sum(axis=0);moment=np.cross(p,f).sum(axis=0)
    require(np.linalg.norm(resultant-[0,-1,0])<=1e-6 and np.linalg.norm(moment-[.5,0,-8])/math.sqrt(66)<=1e-6,'fixture resultant/moment')
    return payload,index(nx,n//2,n//2),resultant.tolist(),moment.tolist()


def run(command,base):
    started=time.monotonic()
    with base.with_suffix('.stdout').open('wb') as out,base.with_suffix('.stderr').open('wb') as err:
        p=subprocess.run([str(x) for x in command],stdout=out,stderr=err,timeout=900)
    require(p.returncode==0,'command failed: '+str(base));return time.monotonic()-started


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for key in ('worker','verifier','reference','output'):p.add_argument('--'+key,type=Path,required=True)
    a=p.parse_args();require(not a.output.exists(),'output exists');a.output.mkdir()
    source=a.reference.parent/'reference-build.json';refbuild=json.loads(source.read_bytes());require(refbuild['executable_sha256']==sha(a.reference) and refbuild['source_sha256']==sha(ROOT/'benchmarks/mfem_cantilever_fields.cpp'),'reference identity mismatch')
    helper=ROOT/'scripts/check-prism-fine-refinement.py';sp=importlib.util.spec_from_file_location('fields_helper',helper);module=importlib.util.module_from_spec(sp);sp.loader.exec_module(module)
    report={'status':'failed','qualification':'research_only_unqualified','worker_sha256':sha(a.worker),'verifier_sha256':sha(a.verifier),'reference_sha256':sha(a.reference),'reference_build_sha256':sha(source),'field_helper_sha256':sha(helper),'script_sha256':sha(Path(__file__)),'specification_sha256':sha(SPEC),'rows':[]}
    shutil.copy2(SPEC,a.output/'spec-at-execution.md');shutil.copy2(Path(__file__),a.output/'runner-at-execution.py')
    def save():(a.output/'receipt.json').write_text(json.dumps(report,indent=2)+'\n')
    save()
    try:
        for n in LEVELS:
            f=a.output/str(n);f.mkdir();payload,tip,force,moment=fixture(n);inp=f/'input.json';inp.write_text(json.dumps(payload,separators=(',',':'))+'\n');identity=sha(inp)
            worker_s=run(['/usr/bin/prlimit','--as=2147483648','--',a.worker,inp,f/'worker'],f/'worker-run')
            verify_s=run(['/usr/bin/prlimit','--as=2147483648','--',a.verifier,f/'worker',inp,identity],f/'verify-run')
            case=payload['study']['cases'][0];mesh=payload['study']['mesh'];text=lambda xs:' '.join(format(v,'.17g') if isinstance(v,float) else str(v) for v in xs)+'\n'
            ref_input=f/'reference.in'
            with ref_input.open('x') as stream:
                stream.write(f"{len(mesh['nodes_m'])} {len(mesh['cells'])} {len(case['constraints'])} {len(case['forces'])}\n")
                for v in mesh['nodes_m']+mesh['cells']:stream.write(text(v))
                for v in case['constraints']:stream.write(text([v['node'],v['axis'],v['displacement_m']]))
                for v in case['forces']:stream.write(text([v['node'],*v['force_n']]))
            reference_s=run(['/usr/bin/prlimit','--as=2147483648','--',a.reference,ref_input,f/'reference.u',f/'reference.fields'],f/'reference-run')
            ref=json.loads((f/'reference-run.stdout').read_bytes());summary=json.loads((f/'worker/case-000/summary.json').read_bytes());require(ref['free_relative_residual']<=1e-8 and summary['free_relative_residual']<=1e-8,'residual limit')
            u=np.loadtxt(f/'reference.u').reshape(-1,3);reference_fields=np.loadtxt(f/'reference.fields').reshape(-1,12);require(u.shape==(len(mesh['nodes_m']),3) and reference_fields.shape==(len(mesh['cells'])*8,12) and np.isfinite(u).all() and np.isfinite(reference_fields).all(),'reference field shape/finite')
            folder=f/'worker/case-000';actual_u=module.fields(folder,'displacement');actual_e=module.fields(folder,'strain');actual_s=module.fields(folder,'stress');errors={}
            for name,actual,expected in [('displacement',actual_u,u),('strain',actual_e,reference_fields[:,:6]),('stress',actual_s,reference_fields[:,6:])]:
                scale=float(np.linalg.norm(expected));require(actual.shape==expected.shape and scale>1e-20,'reference scale/shape');errors[name]=float(np.linalg.norm(actual-expected)/scale);require(errors[name]<=1e-6,'field reference mismatch: '+name)
            work=summary['applied_work_j'];refwork=ref['applied_work_j'];tip_y=float(actual_u[tip,1]);ref_tip=float(u[tip,1]);require(work>0 and refwork>0 and tip_y<0 and ref_tip<0,'response sign/scale');work_error=abs(work-refwork)/abs(refwork);tip_error=abs(tip_y-ref_tip)/abs(ref_tip);require(work_error<=1e-6 and tip_error<=1e-6,'reference scalar mismatch')
            force_imbalance=np.linalg.norm(summary['force_imbalance_n']);moment_imbalance=np.linalg.norm(summary['moment_imbalance_nm'])/math.sqrt(66);require(force_imbalance<=1e-6 and moment_imbalance<=1e-6,'global equilibrium')
            row={'n':n,'mesh':[4*n,n,n],'nodes':len(mesh['nodes_m']),'cells':len(mesh['cells']),'input_sha256':identity,'worker_manifest_sha256':sha(f/'worker/manifest.json'),'applied_work_j':work,'selected_y_m':tip_y,'worker_residual':summary['free_relative_residual'],'reference_residual':ref['free_relative_residual'],'field_relative_l2':errors,'work_reference_relative_error':work_error,'tip_reference_relative_error':tip_error,'relative_force_imbalance':float(force_imbalance),'relative_moment_imbalance':float(moment_imbalance),'applied_resultant_n':force,'applied_moment_nm':moment,'reference_input_sha256':sha(ref_input),'reference_displacement_sha256':sha(f/'reference.u'),'reference_fields_sha256':sha(f/'reference.fields'),'worker_seconds':worker_s,'importer_seconds':verify_s,'reference_seconds':reference_s}
            report['rows'].append(row);save();print(json.dumps(row),flush=True)
        transitions=[]
        for low,high in zip(report['rows'],report['rows'][1:]):
            dw=abs(high['applied_work_j']-low['applied_work_j'])/abs(high['applied_work_j']);du=abs(high['selected_y_m']-low['selected_y_m'])/abs(high['selected_y_m']);require(high['applied_work_j']>=low['applied_work_j'] and abs(high['selected_y_m'])>=abs(low['selected_y_m']),'unstable refinement trend');transitions.append({'from':low['n'],'to':high['n'],'work_relative_change':dw,'displacement_relative_change':du,'passed':dw<.02 and du<.02})
        report['transitions']=transitions;require(all(x['passed'] for x in transitions[-2:]),'both final transitions must pass')
        require(sha(a.worker)==report['worker_sha256'] and sha(a.verifier)==report['verifier_sha256'] and sha(a.reference)==report['reference_sha256'],'executables changed')
        report.update(status='passed',approximate_euler_bernoulli_m_per_n=1.024e-6,limits={'relative_fields_and_scalars':1e-6,'residual':1e-8,'global_equilibrium':1e-6,'final_two_changes_strict':.02},limitations=['original beam fixture with new worker/reference calculations; old results are not overwritten','independent MFEM assembly shares explicit mesh/load/support input','Euler-Bernoulli is an approximate beam comparison, not an exact 3D criterion','local reference build and identities are not authenticated supply-chain evidence','no native CAD, material/process, physical or production admission qualification'])
    except Exception as error:report['error']=str(error);raise
    finally:save()


if __name__=='__main__':main()
