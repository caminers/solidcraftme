#!/usr/bin/env python3
"""Cross-check reusable Rust traction integration against prior Python fixture."""
import hashlib,json,math,runpy,subprocess,tempfile
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks'
m=runpy.run_path(str(root/'scripts/inspect-native-six-boundary.py'));case_path=out/'native-six-conservative-case.json';case=json.loads(case_path.read_bytes());ref=out/'analytic-load-face-comparison.json';analytic=json.loads(ref.read_bytes())
labels=sorted(m['nodes']);indices={n:i for i,n in enumerate(labels)};faces=[]
for (elem,num),tags in m['face_tags'].items():
    if any(t[0]==1 and t[2]=='F2:side:a' for t in tags):faces.append([indices[m['elements'][elem][i]] for i in m['v'].faces[num-1]])
request={'mesh':case['mesh'],'load':{'faces':faces,'resultant_n':[0.,-10.,0.],'moment_origin_m':[0.,0.,0.]},'model':{'direction_part':[1.,0.,0.],'target_moment_nm':analytic['analytic_moment_nm'],'max_relative_distortion':0.01}}
worker=root/'target/debug/examples/conservative_probe';sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest();norm=lambda v:math.sqrt(sum(x*x for x in v))
with tempfile.TemporaryDirectory(prefix='conservative-check-') as td:
    a=Path(td)/'input.json';b=Path(td)/'result.json';a.write_text(json.dumps(request,separators=(',',':')));p=subprocess.run([worker,a,b],capture_output=True,text=True,timeout=30)
    if p.returncode:raise RuntimeError(p.stderr)
    actual=json.loads(b.read_bytes());f={x['node']:x['force_n'] for x in actual['integrated']['forces']};g={x['node']:x['force_n'] for x in case['forces']}
    if set(f)!=set(g):raise ValueError('nodal identity mismatch')
    keys=sorted(f);diff=norm([f[n][i]-g[n][i] for n in keys for i in range(3)])/norm([g[n][i] for n in keys for i in range(3)])
    old=json.loads((out/'native-six-conservative-load.json').read_bytes());target=analytic['analytic_moment_nm'];moment=actual['integrated']['total_moment_nm'];me=norm([x-y for x,y in zip(moment,target)])/norm(target)
    result={'case_sha256':sha(case_path),'input_sha256':sha(a),'rust_executable_sha256':sha(worker),'rust_source_sha256':sha(root/'crates/analysis/src/surface.rs'),'python_fixture_sha256':sha(root/'scripts/prepare-native-conservative-load.py'),'script_sha256':sha(Path(__file__)),'faces':len(faces),'loaded_nodes':len(f),'nodal_force_relative_l2':diff,'moment_relative_error':me,'rust_ratio_min':actual['traction_ratio_min'],'rust_ratio_max':actual['traction_ratio_max'],'python_ratio_min':old['traction_ratio_min'],'python_ratio_max':old['traction_ratio_max'],'nodal_tolerance':1e-9,'passed':diff<=1e-9 and me<=1e-6,'qualification':'research_only_unqualified','limitations':['same quadrature and input mesh in both implementations','modified traction is not the requested uniform distribution','face mapping, mesh, physical material and calibration remain unqualified']}
    (out/'conservative-integrator-comparison.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
    if not result['passed']:raise SystemExit(1)
