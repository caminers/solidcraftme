#!/usr/bin/env python3
"""Compare assembly over four faces with exact rational polygon moments."""
import argparse
from fractions import Fraction as F
import hashlib
import json
from pathlib import Path
import random
import subprocess
import tempfile

root=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser()
p.add_argument('--probe',type=Path,default=root/'target/release/examples/planar_overlap_probe')
args=p.parse_args()
rng=random.Random(20261028)
def det(a,b,c):
    return (b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])
def clip(poly,axis,bound,greater):
    if not poly: return []
    out=[]
    def inside(p): return p[axis]>=bound if greater else p[axis]<=bound
    for a,b in zip(poly,poly[1:]+poly[:1]):
        ai,bi=inside(a),inside(b)
        if ai!=bi:
            t=(bound-a[axis])/(b[axis]-a[axis])
            out.append((a[0]+t*(b[0]-a[0]),a[1]+t*(b[1]-a[1])))
        if bi: out.append(b)
    return out

def moments(poly):
    area=F(0); sx=F(0); sy=F(0); sxy=F(0)
    for i in range(1,len(poly)-1):
        tri=[poly[0],poly[i],poly[i+1]]; a=abs(det(*tri))/2
        x=sum(v[0] for v in tri);y=sum(v[1] for v in tri)
        area+=a;sx+=a*x/3;sy+=a*y/3
        sxy+=a*(x*y+sum(v[0]*v[1] for v in tri))/12
    return area,sx,sy,sxy

def square_clip(tri,x,y):
    poly=tri[:]
    for axis,bound,greater in [(0,F(x,2),True),(0,F(x+1,2),False),(1,F(y,2),True),(1,F(y+1,2),False)]:
        poly=clip(poly,axis,bound,greater)
    return moments(poly)

nodes=[[i/2,j/2,k] for k in range(2) for j in range(3) for i in range(3)]
def node(i,j,k):return k*9+j*3+i
cells=[];faces=[]
for y in range(2):
    for x in range(2):
        bottom=[node(x,y,0),node(x+1,y,0),node(x+1,y+1,0),node(x,y+1,0)]
        top=[v+9 for v in bottom];cells.append(bottom+top);faces.append(top)
mesh={'nodes_m':nodes,'cells':cells};cases=[]
while len(cases)<200:
    tri=[(F(rng.randint(-100,200),100),F(rng.randint(-100,200),100)) for _ in range(3)]
    signed=det(*tri);source=abs(signed)/2
    if source<F(1,100):continue
    if (signed>0)!=(len(cases)%2==0):tri.reverse()
    pieces=[square_clip(tri,x,y) for y in range(2) for x in range(2)]
    area=sum(p[0] for p in pieces)
    if not F(1,50)<area/source<F(49,50) or sum(p[0]>0 for p in pieces)<2:continue
    cases.append((tri,pieces,source))
raw=json.dumps([[[str(x),str(y)] for x,y in tri] for tri,_,_ in cases],separators=(',',':')).encode()
maximum=0.
with tempfile.TemporaryDirectory(prefix='gendesign-multiface-patch-') as directory:
    path=Path(directory)/'input.json'
    for tri,pieces,source in cases:
        load={'faces':faces,'source_triangles_m':[[[float(x),float(y),1.] for x,y in tri]],
              'plane_origin_m':[0,0,1],'plane_u':[1,0,0],'plane_v':[0,1,0],'plane_tolerance_m':1e-9,
              'resultant_n':[0,0,10],'moment_origin_m':[0,0,0]}
        path.write_text(json.dumps({'mesh':mesh,'load':load},separators=(',',':')))
        result=json.loads(subprocess.run([args.probe,path],check=True,capture_output=True,text=True,timeout=20).stdout)
        factor=F(10)/source;expected={n:F(0) for n in range(9,18)}
        for index,(area,sx,sy,sxy) in enumerate(pieces):
            x=index%2;y=index//2
            u=2*sx-x*area;v=2*sy-y*area;uv=4*sxy-2*y*sx-2*x*sy+x*y*area
            for n,w in zip(faces[index],[area-u-v+uv,u-uv,uv,v-uv]):expected[n]+=factor*w
        forces={item['node']:item['force_n'] for item in result['forces']}
        errors=[abs(forces.get(n,[0,0,0])[2]-float(v)) for n,v in expected.items()]
        area=sum(p[0] for p in pieces);sx=sum(p[1] for p in pieces);sy=sum(p[2] for p in pieces)
        errors += [abs(a-float(b)) for a,b in zip(result['transferred_force_n'],[0,0,factor*area])]
        errors += [abs(a-float(b)) for a,b in zip(result['transferred_moment_nm'],[factor*sy,-factor*sx,0])]
        errors += [abs(result['uncovered_fraction']-float(1-area/source))]
        errors += [abs(result['face_coverage'][i]['overlap_area_m2']-float(p[0])) for i,p in enumerate(pieces)]
        maximum=max(maximum,*errors)
        if max(errors)>1e-9:raise ValueError(f'analytic mismatch: {max(errors)}')
sha=lambda b:hashlib.sha256(b).hexdigest()
report={'cases':len(cases),'clockwise_cases':100,'counterclockwise_cases':100,'seed':20261028,
        'input_sha256':sha(raw),'probe_sha256':sha(args.probe.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),
        'maximum_absolute_error':maximum,'passed':True,'qualification':'experimental_unqualified',
        'limitations':['four equal planar square faces and rational-coordinate triangles',
                       'binary64 implementation is not exactly certified','no CAD, support, curved-face or physical material qualification']}
(root/'outputs/stage2-benchmarks/multiface-triangular-patch-sweep.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report,indent=2))
