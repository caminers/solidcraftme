#!/usr/bin/env python3
"""Compare exact Hex8 Bernstein sign reports on the retained native-six mesh."""
import ast,hashlib,importlib.util,itertools,json,os,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
CASE=ROOT/'outputs/stage2-benchmarks/native-six-uniform-overlap-case.json'
PYTHON=ROOT/'scripts/check-changed-jacobian-exact.py'
DECODER=ROOT/'scripts/audit-nonshared-hex-certificates.py'
BINARY=Path(os.environ['GENDESIGN_JACOBIAN_PROBE']).resolve()
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()

def main():
    tree=ast.parse(PYTHON.read_text())
    definitions=[n for n in tree.body if (isinstance(n,ast.FunctionDef) and n.name in ('det','coefficients')) or (isinstance(n,ast.Assign) and any(isinstance(t,ast.Name) and t.id in ('SIGNS','TRANS') for t in n.targets))]
    namespace={'itertools':itertools};exec(compile(ast.Module(body=definitions,type_ignores=[]),str(PYTHON),'exec'),namespace)
    calc=namespace['coefficients']
    cube=[(0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1)]
    if not all(x>0 for x in calc(cube)) or not all(x<0 for x in calc([(-x,y,z) for x,y,z in cube])) or not all(x==0 for x in calc([(x,y,0) for x,y,z in cube])):raise ValueError('synthetic fixtures failed')
    spec=importlib.util.spec_from_file_location('independent_bits',DECODER);decoder=importlib.util.module_from_spec(spec);spec.loader.exec_module(decoder)
    data=json.loads(CASE.read_bytes());mesh=data['mesh'];points,exponent=decoder.exact_grid(mesh['nodes_m']);cells=mesh['cells']
    if len(cells)!=14784:raise ValueError('unexpected cell count')
    first=[];inconclusive=0
    for i,cell in enumerate(cells):
        if len(cell)!=8 or any(n<0 or n>=len(points) for n in cell):raise ValueError('invalid mesh')
        if not all(x>0 for x in calc([points[n] for n in cell])):
            inconclusive+=1
            if len(first)<25:first.append(i)
    result=json.loads(subprocess.run([str(BINARY),str(CASE)],capture_output=True,text=True,check=True,timeout=300).stdout)
    passed=(result['cells']==len(cells) and result['inconclusive_cells']==inconclusive and result['strictly_positive_cells']==len(cells)-inconclusive and result['first_inconclusive_cells']==first)
    report={'mesh_case_sha256':sha(CASE),'python_coefficient_source_sha256':sha(PYTHON),'binary64_decoder_source_sha256':sha(DECODER),'rust_source_sha256':sha(ROOT/'crates/analysis/src/exact_jacobian.rs'),'rust_executable_sha256':sha(BINARY),'script_sha256':sha(Path(__file__)),
            'cells':len(cells),'python_strict_positive':len(cells)-inconclusive,'python_inconclusive':inconclusive,'python_first_inconclusive':first,'rust_report':result,'binary64_base_exponent':exponent,'unit_reflection_collapse_fixtures_passed':True,'passed':passed,
            'limitations':['Python and Rust implement the same Bernstein sufficient test and share mesh and Hex8 ordering','count and first 25 inconclusive indices compared, not every coefficient','positive determinant alone is not global injectivity or cell nonintersection','no exact CAD or physical calibration']}
    (ROOT/'outputs/stage2-benchmarks/native-six-exact-jacobian-crosscheck.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
    if not passed:raise SystemExit(1)
if __name__=='__main__':main()
