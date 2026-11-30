#!/usr/bin/env python3
"""Compare principal stress diagnostic with NumPy symmetric eigenvalues."""
import argparse,hashlib,json,subprocess,tempfile
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1]
parser=argparse.ArgumentParser();parser.add_argument('--probe',type=Path,default=ROOT/'target/release/examples/principal_stress_probe');PROBE=parser.parse_args().probe
sha=lambda b:hashlib.sha256(b).hexdigest();rng=np.random.default_rng(20261026)
tensors=[np.zeros((3,3)),np.eye(3)*3,np.array([[0,7,0],[7,0,0],[0,0,0]],dtype=float)]
for i in range(497):
 q,_=np.linalg.qr(rng.normal(size=(3,3)));scale=10.**rng.uniform(-200,200)
 eig=np.array([1.,1.+10.**rng.uniform(-13,-5),-0.4]) if i%2 else rng.uniform(-1,1,3)
 tensors.append((q@np.diag(eig)@q.T)*scale)
cases=[[float(s[0,0]),float(s[1,1]),float(s[2,2]),float(s[0,1]),float(s[1,2]),float(s[2,0])] for s in tensors];raw=json.dumps(cases,separators=(',',':'),allow_nan=False).encode()
with tempfile.TemporaryDirectory(prefix='gendesign-principal-') as d:
 path=Path(d)/'cases.json';path.write_bytes(raw);values=json.loads(subprocess.run([PROBE,path],check=True,capture_output=True,text=True,timeout=30).stdout)
if len(values)!=len(tensors):raise ValueError('case count mismatch')
max_error=0.;worst=None
for i,(tensor,got) in enumerate(zip(tensors,values)):
 expected=np.linalg.eigvalsh(tensor)[::-1];actual=np.array(got);scale=float(np.max(np.abs(expected)))
 if not np.isfinite(actual).all() or any(actual[j]<actual[j+1] for j in range(2)):raise ValueError(f'bad eigenvalues {i}')
 error=float(np.max(np.abs((actual-expected)/scale))) if scale else float(np.max(np.abs(actual)))
 if error>max_error:max_error=error;worst=i
 if error>1e-7:raise ValueError(f'comparison failed {i}: {error}')
report={'seed':20261026,'cases':len(cases),'maximum_scaled_absolute_error':max_error,'worst_case':worst,'input_sha256':sha(raw),'probe_sha256':sha(PROBE.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'numpy_version':np.__version__,'passed':True,'qualification':'research_only_unqualified','limitations':['floating-point reference and finite synthetic sample','principal stresses are tensor invariants, not strength or failure criteria','no CAD, material, physical or production qualification']};(ROOT/'outputs/stage2-benchmarks/principal-stress-reference.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
