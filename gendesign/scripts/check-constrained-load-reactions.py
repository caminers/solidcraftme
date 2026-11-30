#!/usr/bin/env python3
"""Cross-check reactions for loads on constrained DOFs; experimental fixture."""
import hashlib,json,math,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';CASE=OUT/'native-six-uniform-overlap-case.json';PRIOR=OUT/'load-support-overlap-diagnostic.json';RUST=ROOT/'target/release/examples/hex_block_probe';MFEM=Path('/tmp/stage2-mfem-equilibrium');PREP=ROOT/'scripts/prepare-mfem-hex.py'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def norm(x):return math.sqrt(sum(v*v for v in x))
case=json.loads(CASE.read_bytes());prior=json.loads(PRIOR.read_bytes())
if prior['case_sha256']!=sha(CASE):raise ValueError('case identity')
fixed={(c['node'],c['axis']) for c in case['constraints']}
if any(c['displacement_m']!=0 for c in case['constraints']):raise ValueError('nonzero support')
modified=json.loads(CASE.read_bytes());removed={}
for f in modified['forces']:
    original=f['force_n'];drop=[original[i] if (f['node'],i) in fixed else 0. for i in range(3)]
    if any(drop):removed[f['node']]=drop
    f['force_n']=[original[i]-drop[i] for i in range(3)]
if len(removed)!=prior['shared_node_count']:raise ValueError('shared node count')
removed_resultant=[sum(f[i] for f in removed.values()) for i in range(3)];scale=norm(removed_resultant)
if scale<1e-12:raise ValueError('invalid reaction scale')
with tempfile.TemporaryDirectory(prefix='gendesign-reaction-accounting-') as td:
    td=Path(td);altered=td/'altered.json';altered.write_text(json.dumps(modified,separators=(',',':'),allow_nan=False))
    if sha(altered)!=prior['altered_case_sha256']:raise ValueError('altered identity')
    outputs=[]
    for label,path in [('original',CASE),('altered',altered)]:
        rust_out=td/f'result-{label}.json';mfem_input=td/f'{label}.in';mfem_u=td/f'{label}.u'
        subprocess.run([str(RUST),str(path),str(rust_out)],check=True,timeout=120)
        subprocess.run(['python3',str(PREP),str(path),str(mfem_input)],check=True,timeout=90)
        ref=json.loads(subprocess.run([str(MFEM),str(mfem_input),str(mfem_u)],check=True,capture_output=True,text=True,timeout=120).stdout)
        outputs.append((json.loads(rust_out.read_bytes()),ref,sha(mfem_input)))
    (a,ma,ha),(b,mb,hb)=outputs
    ua=[v for p in a['displacement_m'] for v in p];ub=[v for p in b['displacement_m'] for v in p]
    if len(ua)!=len(ub) or norm(ua)<1e-20 or abs(a['applied_work_j'])<1e-20:raise ValueError('invalid response scale')
    reaction_err=[]
    for node,(ra,rb) in enumerate(zip(a['reactions_n'],b['reactions_n'],strict=True)):
        expected=removed.get(node,[0.,0.,0.]);reaction_err.extend(ra[k]-rb[k]+expected[k] for k in range(3))
    mfem_err=[ma['reaction_force_n'][k]-mb['reaction_force_n'][k]+removed_resultant[k] for k in range(3)]
    metrics={'rust_reaction_difference_relative_l2':norm(reaction_err)/scale,'mfem_reaction_resultant_difference_relative':norm(mfem_err)/scale,'displacement_relative_l2_change':norm([x-y for x,y in zip(ua,ub)])/norm(ua),'work_relative_change':abs(a['applied_work_j']-b['applied_work_j'])/abs(a['applied_work_j'])}
    for label,r,m in [('original',a,ma),('altered',b,mb)]:
        metrics[label]={'rust_residual':r['free_relative_residual'],'mfem_original_free_residual':m['original_free_relative_residual'],'rust_force_relative':norm(r['force_imbalance_n'])/m['force_scale_n'],'rust_moment_relative':norm(r['moment_imbalance_nm'])/m['moment_scale_nm'],'mfem_force_relative':norm(m['force_imbalance_n'])/m['force_scale_n'],'mfem_moment_relative':norm(m['moment_imbalance_nm'])/m['moment_scale_nm'],'mfem_input_sha256':ha if label=='original' else hb}
    passed=all(metrics[k]<=1e-8 for k in ('rust_reaction_difference_relative_l2','mfem_reaction_resultant_difference_relative','displacement_relative_l2_change','work_relative_change')) and all(metrics[label][k]<=1e-8 for label in ('original','altered') for k in ('rust_residual','mfem_original_free_residual','rust_force_relative','rust_moment_relative','mfem_force_relative','mfem_moment_relative'))
    report={'case_sha256':sha(CASE),'altered_case_sha256':sha(altered),'prior_receipt_sha256':sha(PRIOR),'script_sha256':sha(Path(__file__)),'rust_executable_sha256':sha(RUST),'mfem_executable_sha256':sha(MFEM),'mfem_source_sha256':sha(ROOT/'benchmarks/mfem_hex_equilibrium.cpp'),'removed_nodes':len(removed),'removed_force_n':removed_resultant,'metrics':metrics,'relative_tolerance':1e-8,'passed':passed,'qualification':'research_only_unqualified','limitations':['modified load intentionally drops force and is not an acceptable transfer','same unqualified mesh, supports and synthetic material','does not validate CAD mapping, support physical behavior or stress fields']}
    (OUT/'constrained-load-reaction-accounting.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
    if not passed:raise SystemExit(1)
