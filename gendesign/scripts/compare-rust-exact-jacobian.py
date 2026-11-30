#!/usr/bin/env python3
"""Cross-check opt-in Rust exact determinant signs against Python integers."""
import ast,hashlib,itertools,json,random,subprocess,tempfile,time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
CASE=OUT/'native-six-relaxed-load-count-2x-case.json';PYTHON=OUT/'relaxed-load-count-exact-jacobian-whole.json';BIN=ROOT/'target/release/examples/exact_jacobian_probe'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
source=ROOT/'scripts/check-changed-jacobian-exact.py';tree=ast.parse(source.read_text())
# Load only mathematical functions and constants; do not execute the fixture script.
nodes=[n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name in ('det','coefficients') or isinstance(n,ast.Assign) and any(isinstance(t,ast.Name) and t.id in ('SIGNS','TRANS') for t in n.targets)]
namespace={'itertools':itertools};exec(compile(ast.Module(body=nodes,type_ignores=[]),str(source),'exec'),namespace)
case=json.loads(CASE.read_bytes());prior=json.loads(PYTHON.read_bytes())
if prior['case_sha256']!=sha(CASE) or prior['evaluated_cells']!=len(case['mesh']['cells']):raise ValueError('input identity')
start=time.perf_counter();run=subprocess.run([str(BIN),str(CASE)],check=True,capture_output=True,text=True,timeout=300);result=json.loads(run.stdout);elapsed=time.perf_counter()-start
if result['cells']!=prior['evaluated_cells'] or result['inconclusive_cells']!=prior['exact_nonpositive_coefficient_cells']:raise ValueError('whole mesh mismatch')
rng=random.Random(20261026);tested=mismatches=0
cube=[[0,0,0],[8,0,0],[8,8,0],[0,8,0],[0,0,8],[8,0,8],[8,8,8],[0,8,8]]
with tempfile.TemporaryDirectory(prefix='gendesign-exact-compare-') as td:
    path=Path(td)/'fixture.json'
    for batch in range(8):
        positions=[];cells=[];expected=[]
        for i in range(16):
            p=[[v+rng.randint(-5,5) for v in node] for node in cube]
            if i%5==0:p=[[-x,y,z] for x,y,z in p]
            if i%11==0:p=[[x,y,0] for x,y,z in p]
            expected.append(all(c>0 for c in namespace['coefficients'](p)))
            offset=len(positions);positions.extend(p);cells.append(list(range(offset,offset+8)))
        fixture=dict(case);fixture['mesh']={'nodes_m':positions,'cells':cells}
        path.write_text(json.dumps(fixture,separators=(',',':')))
        actual=json.loads(subprocess.run([str(BIN),str(path)],check=True,capture_output=True,text=True,timeout=30).stdout)
        first=actual['first_inconclusive_cells'];expected_first=[i for i,v in enumerate(expected) if not v]
        mismatches+=int(first!=expected_first or actual['strictly_positive_cells']!=sum(expected));tested+=len(expected)
if mismatches:raise ValueError('random fixture mismatch')
report={'case_sha256':sha(CASE),'python_certificate_sha256':sha(PYTHON),'rust_executable_sha256':sha(BIN),'rust_source_sha256':sha(ROOT/'crates/analysis/src/exact_jacobian.rs'),
        'python_source_sha256':sha(source),'script_sha256':sha(Path(__file__)),'cargo_lock_sha256':sha(ROOT/'Cargo.lock'),
        'rust_report':result,'python_inconclusive_cells':prior['exact_nonpositive_coefficient_cells'],'whole_mesh_counts_match':True,
        'random_seed':20261026,'random_fixture_cells':tested,'mismatched_batches':mismatches,'elapsed_seconds':elapsed,
        'qualification':'research_only_unqualified','limitations':['same Bernstein formula in separate language implementations',
        'exact determinant sign does not prove injectivity or element separation','CAD mapping and material not qualified']}
(OUT/'rust-exact-jacobian-comparison.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
