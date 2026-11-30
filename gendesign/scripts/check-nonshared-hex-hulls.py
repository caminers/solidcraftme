#!/usr/bin/env python3
"""Sufficient exact convex-hull separation for nonshared Hex8 cell pairs."""
import hashlib
import itertools
import json
from pathlib import Path
import numpy as np
from rtree import index

ROOT=Path(__file__).resolve().parents[1]
CASE=ROOT/'outputs/stage2-benchmarks/native-six-uniform-overlap-case.json'
FACES=((0,1,2,3),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7))
CAP=500_000

def sha(path): return hashlib.sha256(path.read_bytes()).hexdigest()
def sub(a,b): return tuple(x-y for x,y in zip(a,b))
def cross(a,b): return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def dot(a,b): return sum(x*y for x,y in zip(a,b))
def axes(q):
    for face in FACES:
        for a,b,c in itertools.combinations(face,3):
            axis=cross(sub(q[b],q[a]),sub(q[c],q[a]))
            if any(axis): yield axis

def separated(a,b):
    delta=tuple(sum(p[k] for p in b)-sum(p[k] for p in a) for k in range(3))
    for axis in itertools.chain(((1,0,0),(0,1,0),(0,0,1)),[delta],axes(a),axes(b)):
        if not any(axis): continue
        pa=[dot(axis,p) for p in a];pb=[dot(axis,p) for p in b]
        if max(pa)<min(pb) or max(pb)<min(pa):return True
    return False

def main():
    unit=((0,0,0),(2,0,0),(2,2,0),(0,2,0),(0,0,2),(2,0,2),(2,2,2),(0,2,2))
    shifted=lambda dx:tuple((x+dx,y,z) for x,y,z in unit)
    if not separated(unit,shifted(3)) or separated(unit,unit) or separated(unit,shifted(2)):
        raise ValueError('separation fixtures failed')
    raw=CASE.read_bytes();case=json.loads(raw);nodes=case['mesh']['nodes_m'];cells=case['mesh']['cells']
    points=np.asarray(nodes,dtype=np.float64)
    if points.ndim!=2 or points.shape[1]!=3 or not np.isfinite(points).all(): raise ValueError('invalid coordinates')
    if any(len(c)!=8 or len(set(c))!=8 or any(n<0 or n>=len(nodes) for n in c) for c in cells): raise ValueError('invalid connectivity')
    ratios=[[float(x).as_integer_ratio() for x in p] for p in nodes]
    den=max(d for point in ratios for _,d in point)
    integer=[tuple(n*(den//d) for n,d in point) for point in ratios]
    q=np.asarray(cells,dtype=np.int64); vertices=points[q];lo=vertices.min(axis=1);hi=vertices.max(axis=1)
    prop=index.Property();prop.dimension=3
    tree=index.Index(((i,tuple(np.r_[lo[i],hi[i]]),None) for i in range(len(cells))),properties=prop)
    for i in np.linspace(0,len(cells)-1,32,dtype=int):
        direct=set(np.flatnonzero(np.all(lo<=hi[i],axis=1)&np.all(hi>=lo[i],axis=1)).tolist())
        if direct!=set(tree.intersection(tuple(np.r_[lo[i],hi[i]]))): raise ValueError('index disagrees with direct AABB enumeration')
    shared=nonshared=resolved=0;examples=[]
    for i in range(len(cells)):
        for j in tree.intersection(tuple(np.r_[lo[i],hi[i]])):
            if j<=i: continue
            if set(cells[i])&set(cells[j]): shared+=1;continue
            nonshared+=1
            if nonshared>CAP: raise ValueError('candidate pair cap exceeded')
            a=tuple(integer[k] for k in cells[i]);b=tuple(integer[k] for k in cells[j])
            if separated(a,b): resolved+=1
            elif len(examples)<25: examples.append([i,int(j)])
    report={'mesh_case_sha256':hashlib.sha256(raw).hexdigest(),'script_sha256':sha(Path(__file__)), 'cells':len(cells),'nodes':len(nodes),
            'shared_index_aabb_pairs_skipped':shared,'nonshared_aabb_pairs':nonshared,'strict_hull_separation_certified':resolved,
            'unresolved_pairs':nonshared-resolved,'first_unresolved':examples,'direct_aabb_crosschecks':32,'integer_denominator_power_of_two':den.bit_length()-1,
            'disjoint_identical_and_touching_fixtures_passed':True,'pair_cap':CAP,'qualification':'research_only_unqualified',
            'limitations':['candidate directions are sufficient only; unresolved does not prove intersection','shared-index pairs and individual cell injectivity not checked','R-tree completeness sampled, not formally proven','binary64 mesh is not exact CAD and no material calibration']}
    (ROOT/'outputs/stage2-benchmarks/nonshared-hex-hull-separation.json').write_text(json.dumps(report,indent=2)+'\n')
    print(json.dumps(report,indent=2))

if __name__=='__main__':main()
