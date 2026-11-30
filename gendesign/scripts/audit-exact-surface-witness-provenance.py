#!/usr/bin/env python3
"""Audit exact witness mapping independently; does not rewrite source receipts."""
import hashlib,json,random
from fractions import Fraction
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';SOURCE=ROOT/'scripts/exact-adaptive-surface-witness.py';RECEIPT=OUT/'whole-surface-exact-adaptive-witness.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
receipt=json.loads(RECEIPT.read_bytes())
if sha(SOURCE)!=receipt['script_sha256']:raise ValueError('script hash mismatch')
text=SOURCE.read_text();prefix=text.split('a=-1;b=-1;checks_a=0;checks_b=0;count_a=0',1)
if len(prefix)!=2:raise ValueError('source layout mismatch')
ns={'__file__':str(SOURCE),'__name__':'surface_audit_import'}
import contextlib,io
with contextlib.redirect_stdout(io.StringIO()):exec(compile(prefix[0],str(SOURCE),'exec'),ns)
tri=ns['tri'];quad=ns['quad'];te=np.asarray(ns['te']);tp=np.asarray(ns['tp']);steps=ns['steps'];targets=ns['target_t'];qtargets=ns['target_q'];qparams=ns['qparams'];den=ns['den']
if len(te)!=len(targets) or len(tp)!=len(targets):raise ValueError('target count mismatch')
if np.any(te<0) or np.any(te>=len(tri)) or np.any(tp[:,2]!=steps[te]) or np.any(tp[:,:2]<0) or np.any(tp[:,0]+tp[:,1]>tp[:,2]):raise ValueError('triangle provenance invalid')
u=tp[:,0]/tp[:,2];v=tp[:,1]/tp[:,2];p=tri[te]
expected=p[:,0]*(1-u-v)[:,None]+p[:,1]*u[:,None]+p[:,2]*v[:,None]
max_t=float(np.max(np.abs(expected-targets)))
if max_t>1e-12:raise ValueError('triangle mapping mismatch')
qexpected=[]
for i,j,n in qparams:
    u=i/n;v=j/n;qexpected.append(quad[:,0]*(1-u)*(1-v)+quad[:,1]*u*(1-v)+quad[:,2]*u*v+quad[:,3]*(1-u)*v)
max_q=float(np.max(np.abs(np.concatenate(qexpected)-qtargets)))
if max_q>1e-12:raise ValueError('quad mapping mismatch')
if int(np.sum(steps.astype(np.int64)**2))!=receipt['capture_to_mesh']['patches'] or len(quad)*16!=receipt['mesh_to_capture']['patches']:raise ValueError('patch coverage count mismatch')
if len(targets)!=receipt['mesh_to_capture']['witness_points'] or len(qtargets)!=receipt['capture_to_mesh']['witness_points']:raise ValueError('receipt witness count mismatch')
rng=random.Random(20261026)
def frac(x):return Fraction.from_float(float(x))
for _ in range(256):
    idx=rng.randrange(len(targets));element=int(te[idx]);i,j,n=map(int,tp[idx]);p=tri[element];u=Fraction(i,n);v=Fraction(j,n)
    exact=ns['tw'](ns['ti'][element],i,j,n)
    for k in range(3):
        ref=(1-u-v)*frac(p[0,k])+u*frac(p[1,k])+v*frac(p[2,k])
        if Fraction(exact[k],den*4096)!=ref:raise ValueError('triangle witness exact mismatch')
    idx=rng.randrange(len(qtargets));group,element=divmod(idx,len(quad));i,j,n=qparams[group];p=quad[element];u=Fraction(i,n);v=Fraction(j,n);exact=ns['qw'](ns['qi'][element],i,j,n)
    for k in range(3):
        ref=(1-u)*(1-v)*frac(p[0,k])+u*(1-v)*frac(p[1,k])+u*v*frac(p[2,k])+(1-u)*v*frac(p[3,k])
        if Fraction(exact[k],den*4096)!=ref:raise ValueError('quad witness exact mismatch')
report={'script_sha256':sha(Path(__file__)),'audited_script_sha256':sha(SOURCE),'audited_receipt_sha256':sha(RECEIPT),'triangle_witnesses_checked':len(targets),'quad_witnesses_checked':len(qtargets),'max_triangle_float_difference_mm':max_t,'max_quad_float_difference_mm':max_q,'exact_fraction_samples_per_surface':256,'source_patch_count_checked':True,'qualification':'research_only_unqualified','limitations':['does not independently audit all per-patch assignments or surface parser','compares parsed binary64 surfaces, not exact CAD','no region correspondence, geometry admission or physical calibration']}
(OUT/'exact-surface-witness-provenance-audit.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
