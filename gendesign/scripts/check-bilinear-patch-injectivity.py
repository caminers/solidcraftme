#!/usr/bin/env python3
"""Exact projection-based injectivity checks for individual bilinear quads."""
import contextlib,hashlib,io,itertools,json,runpy
from collections import Counter
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';CASE=OUT/'native-six-relaxed-load-count-2x-case.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    ref=runpy.run_path(str(ROOT/'scripts/refine_hex_uniform.py'));helper=runpy.run_path(str(ROOT/'scripts/check-all-shared-exact.py'))
sub=helper['exact'].sub;cross=helper['exact'].cross;dot=helper['exact'].dot
def add(a,b):return tuple(x+y for x,y in zip(a,b))
def normals(q):
    a,b,c,d=q;e=sub(b,a);f=sub(d,a);twist=add(sub(a,b),sub(c,d))
    return [cross(add(e,tuple(v*x for x in twist)),add(f,tuple(u*x for x in twist))) for u,v in ((0,0),(1,0),(1,1),(0,1))]
def certify(q):
    n=normals(q);aggregate=tuple(sum(x[k] for x in n) for k in range(3))
    for direction in [aggregate,*n]:
        values=[dot(direction,v) for v in n]
        if all(v>0 for v in values) or all(v<0 for v in values):return True
    return False
square=((0,0,0),(2,0,0),(2,2,0),(0,2,0));warped=((0,0,0),(2,0,0),(2,2,1),(0,2,0));folded=((0,0,0),(2,2,0),(0,2,0),(2,0,0));collapsed=((0,0,0),(1,0,0),(2,0,0),(3,0,0))
if not certify(square) or not certify(warped) or certify(folded) or certify(collapsed):raise ValueError('analytic fixture failure')
case=json.loads(CASE.read_bytes());points=np.asarray(case['mesh']['nodes_m']);cells=case['mesh']['cells']
if not np.isfinite(points).all():raise ValueError('nonfinite mesh')
inc=Counter(tuple(sorted(cell[i] for i in f)) for cell in cells for f in ref['FACES'])
if any(v not in (1,2) for v in inc.values()):raise ValueError('nonmanifold')
faces=[]
for cell in cells:
    for f in ref['FACES']:
        q=tuple(cell[i] for i in f)
        if inc[tuple(sorted(q))]==1:faces.append(q)
integer,den=helper['integer_points'](points.tolist());inconclusive=[]
for i,face in enumerate(faces):
    if not certify(tuple(integer[k] for k in face)):inconclusive.append(i)
# Independently compute floating corner normals from local tangent vectors.
max_err=0.
for i in np.linspace(0,len(faces)-1,100,dtype=int):
    face=faces[i];p=points[list(face)];e=p[1]-p[0];f=p[3]-p[0];twist=p[0]-p[1]+p[2]-p[3]
    float_normals=np.array([np.cross(e+v*twist,f+u*twist) for u,v in ((0,0),(1,0),(1,1),(0,1))])
    exact_normals=np.asarray([[float(x)/float(den)**2 for x in n] for n in normals(tuple(integer[k] for k in face))])
    error=np.max(np.abs(float_normals-exact_normals))/max(np.max(np.abs(exact_normals)),1e-300);max_err=max(max_err,float(error))
if max_err>1e-8:raise ValueError('floating normal cross-check')
report={'case_sha256':sha(CASE),'script_sha256':sha(Path(__file__)),'integer_helper_sha256':sha(ROOT/'scripts/check-all-shared-exact.py'),
        'boundary_quads':len(faces),'injective_projection_certified_quads':len(faces)-len(inconclusive),'inconclusive_quads':len(inconclusive),
        'first_inconclusive_face_indices':inconclusive[:25],'floating_crosscheck_faces':100,'max_relative_normal_difference':max_err,
        'integer_grid_denominator_power_of_two':den.bit_length()-1,'planar_warped_folded_collapsed_fixtures_passed':True,
        'qualification':'research_only_unqualified','limitations':['only sufficient projection directions tested; inconclusive is not failure',
        'individual patches only; shared-node interactions and volume injectivity not checked',
        'parsed binary64 geometry is not exact CAD; no physical calibration']}
(OUT/'relaxed-load-count-bilinear-patch-injectivity.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
