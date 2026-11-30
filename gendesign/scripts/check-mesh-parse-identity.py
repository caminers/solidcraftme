#!/usr/bin/env python3
"""Compare Python and solver-type Rust decoded mesh bits."""
import hashlib,json,struct,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
CASE=OUT/'native-six-relaxed-load-count-2x-case.json';CERT=OUT/'relaxed-load-count-exact-jacobian-whole.json';BIN=ROOT/'target/release/examples/mesh_parse_identity'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def identity(case):
    nodes=case['mesh']['nodes_m'];cells=case['mesh']['cells'];h=hashlib.sha256()
    h.update(struct.pack('<QQ',len(nodes),len(cells)))
    for point in nodes:h.update(struct.pack('<ddd',*point))
    for cell in cells:h.update(struct.pack('<8Q',*cell))
    return h.hexdigest()
def rust(path):return json.loads(subprocess.run([str(BIN),str(path)],check=True,capture_output=True,text=True,timeout=30).stdout)
case=json.loads(CASE.read_bytes());cert=json.loads(CERT.read_bytes())
if cert['case_sha256']!=sha(CASE) or not cert['all_evaluated_cells_strictly_positive_coefficients']:raise ValueError('certificate identity')
reference=identity(case);actual=rust(CASE)
if reference!=actual['decoded_mesh_sha256'] or actual['nodes']!=len(case['mesh']['nodes_m']) or actual['cells']!=len(case['mesh']['cells']):raise ValueError('mesh parser mismatch')
fixture=dict(case);fixture['mesh']={'nodes_m':[[0.,-0.,0.1],[1.,2.,3.],[4.,5.,6.],[7.,8.,9.],[10.,11.,12.],[13.,14.,15.],[16.,17.,18.],[19.,20.,21.]],'cells':[[0,1,2,3,4,5,6,7]]}
with tempfile.TemporaryDirectory(prefix='gendesign-parser-fixture-') as td:
    path=Path(td)/'fixture.json';path.write_text(json.dumps(fixture,separators=(',',':'),allow_nan=False))
    if rust(path)['decoded_mesh_sha256']!=identity(fixture):raise ValueError('signed-zero fixture mismatch')
    before=identity(fixture);fixture['mesh']['nodes_m'][0][1]=0.
    if identity(fixture)==before:raise ValueError('signed zero not distinguished')
    path.write_text(json.dumps(fixture,separators=(',',':'),allow_nan=False))
    if rust(path)['decoded_mesh_sha256']!=identity(fixture):raise ValueError('modified fixture mismatch')
report={'case_sha256':sha(CASE),'exact_certificate_sha256':sha(CERT),'rust_executable_sha256':sha(BIN),'script_sha256':sha(Path(__file__)),
        'nodes':actual['nodes'],'cells':actual['cells'],'rust_decoded_mesh_sha256':actual['decoded_mesh_sha256'],
        'python_decoded_mesh_sha256':reference,'decoded_bits_match':True,'signed_zero_and_decimal_fixture_passed':True,
        'qualification':'research_only_unqualified','limitations':['identity pertains to this exact serialized artifact',
        'hash agreement does not certify solver operations or element separation','no CAD or physical calibration qualification']}
(OUT/'relaxed-load-count-mesh-parser-identity.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
