#!/usr/bin/env python3
"""Sensitivity of the bracket to releasing outside-footprint support nodes."""
import hashlib,json,math,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';CASE=OUT/'native-six-uniform-overlap-case.json';FOOT=OUT/'support-node-footprint.json';SOLVER=ROOT/'target/release/examples/hex_block_probe'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def norm(v):return math.sqrt(sum(x*x for x in v))
foot=json.loads(FOOT.read_bytes());case=json.loads(CASE.read_bytes())
if foot['case_sha256']!=sha(CASE) or foot['nodes_over_1e-6_mm']!=2:raise ValueError('footprint identity or count')
release={r['node_index'] for r in foot['worst_10'] if r['distance_mm']>1e-6}
if len(release)!=2:raise ValueError('release set')
trial=dict(case);trial['constraints']=[c for c in case['constraints'] if c['node'] not in release]
if len(case['constraints'])-len(trial['constraints'])!=6 or trial['mesh']!=case['mesh'] or trial['forces']!=case['forces'] or trial['material']!=case['material']:raise ValueError('trial scope')
with tempfile.TemporaryDirectory(prefix='gendesign-support-sensitivity-') as td:
    td=Path(td);path=td/'trial.json';path.write_text(json.dumps(trial,separators=(',',':'),allow_nan=False)+'\n');trial_hash=sha(path);results=[]
    for i,p in enumerate((CASE,path)):
        output=td/f'{i}.json';subprocess.run([str(SOLVER),str(p),str(output)],check=True,timeout=120);results.append(json.loads(output.read_bytes()))
a,b=results;ua=[x for v in a['displacement_m'] for x in v];ub=[x for v in b['displacement_m'] for x in v]
if len(ua)!=len(ub) or norm(ua)<1e-20 or abs(a['applied_work_j'])<1e-20 or abs(ua[3*17287+1])<1e-20:raise ValueError('response scale')
def summary(r):return {'free_relative_residual':r['free_relative_residual'],'force_imbalance_n':r['force_imbalance_n'],'moment_imbalance_nm':r['moment_imbalance_nm'],'applied_work_j':r['applied_work_j'],'max_displacement_m':max(norm(x) for x in r['displacement_m'])}
report={'case_sha256':sha(CASE),'trial_sha256':trial_hash,'footprint_sha256':sha(FOOT),'solver_sha256':sha(SOLVER),'script_sha256':sha(Path(__file__)),'released_nodes':sorted(release),'released_constraints':6,'selected_node':17287,'full_displacement_relative_l2_change':norm([x-y for x,y in zip(ub,ua)])/norm(ua),'applied_work_relative_change':abs(b['applied_work_j']-a['applied_work_j'])/abs(a['applied_work_j']),'selected_y_displacement_relative_change':abs(ub[3*17287+1]-ua[3*17287+1])/abs(ua[3*17287+1]),'original':summary(a),'released':summary(b),'qualification':'research_only_unqualified','limitations':['changed support model is exploratory, not a recommendation or qualified contact model','same solver used for both results; no independent validation','mesh/CAD correspondence and physical material remain unqualified']}
(OUT/'support-node-response-sensitivity.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
