#!/usr/bin/env python3
"""Independent MFEM check of synthetic support-node sensitivity."""
import hashlib,json,math,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';CASE=OUT/'native-six-uniform-overlap-case.json';FOOT=OUT/'support-node-footprint.json';SENS=OUT/'support-node-response-sensitivity.json';RUST=ROOT/'target/release/examples/hex_block_probe';MFEM=Path('/tmp/stage2-mfem-hex');PREP=ROOT/'scripts/prepare-mfem-hex.py'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def norm(v):return math.sqrt(sum(x*x for x in v))
rec=json.loads(SENS.read_bytes());case=json.loads(CASE.read_bytes())
if rec['case_sha256']!=sha(CASE) or rec['footprint_sha256']!=sha(FOOT) or rec['solver_sha256']!=sha(RUST):raise ValueError('record identity')
release=set(rec['released_nodes']);trial=dict(case);trial['constraints']=[c for c in case['constraints'] if c['node'] not in release]
with tempfile.TemporaryDirectory(prefix='gendesign-support-mfem-') as t:
    temp=Path(t);trial_path=temp/'trial.json';trial_path.write_text(json.dumps(trial,separators=(',',':'),allow_nan=False)+'\n')
    if sha(trial_path)!=rec['trial_sha256']:raise ValueError('trial hash')
    results=[]
    for label,path in [('original',CASE),('released',trial_path)]:
        ref_input=temp/f'{label}.in';ref_u=temp/f'{label}.u';rust_out=temp/f'{label}.json'
        subprocess.run(['python3',str(PREP),str(path),str(ref_input)],check=True,timeout=90)
        subprocess.run([str(RUST),str(path),str(rust_out)],check=True,timeout=120)
        ref=json.loads(subprocess.run([str(MFEM),str(ref_input),str(ref_u)],check=True,capture_output=True,text=True,timeout=120).stdout)
        rust=json.loads(rust_out.read_bytes());u=[x for row in rust['displacement_m'] for x in row];v=[float(x) for x in ref_u.read_text().split()]
        if len(u)!=len(v) or norm(v)<1e-20 or abs(ref['applied_work_j'])<1e-20:raise ValueError('invalid reference scale')
        result={'name':label,'input_sha256':sha(path),'mfem_input_sha256':sha(ref_input),'displacement_relative_l2_error':norm([a-b for a,b in zip(u,v)])/norm(v),'work_relative_error':abs(rust['applied_work_j']-ref['applied_work_j'])/abs(ref['applied_work_j']),'rust_residual':rust['free_relative_residual'],'mfem_residual':ref['free_relative_residual']}
        result['passed']=result['displacement_relative_l2_error']<=1e-6 and result['work_relative_error']<=1e-6 and result['rust_residual']<=1e-8 and result['mfem_residual']<=1e-8
        results.append((result,v,ref['applied_work_j']))
    old,new=results;mfem_change=norm([x-y for x,y in zip(new[1],old[1])])/norm(old[1]);mfem_work_change=abs(new[2]-old[2])/abs(old[2])
    report={'case_sha256':sha(CASE),'trial_sha256':sha(trial_path),'prior_sensitivity_sha256':sha(SENS),'script_sha256':sha(Path(__file__)),'mfem_input_preparer_sha256':sha(PREP),'rust_executable_sha256':sha(RUST),'mfem_executable_sha256':sha(MFEM),'mfem_reference_source_sha256':sha(ROOT/'benchmarks/mfem_hex_bracket_reference.cpp'),'cases':[old[0],new[0]],'mfem_displacement_relative_l2_change':mfem_change,'rust_displacement_relative_l2_change':rec['full_displacement_relative_l2_change'],'mfem_work_relative_change':mfem_work_change,'rust_work_relative_change':rec['applied_work_relative_change'],'comparison_limits':{'displacement_and_work_relative':1e-6,'free_residual_relative':1e-8},'passed':all(r[0]['passed'] for r in results),'qualification':'research_only_unqualified','limitations':['same unqualified discrete mesh, supports and transferred load','synthetic material; no physical validation','does not establish CAD mapping, support correctness or stress accuracy']}
    (OUT/'support-node-mfem-comparison.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
    if not report['passed']:raise SystemExit(1)
