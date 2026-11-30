#!/usr/bin/env python3
"""Audit planar shared quads using exact projected 2D convex hulls."""
import argparse
from collections import Counter,defaultdict
import hashlib,importlib.util,json
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks'
MESH=BASE/'bracket-chord-expanded-trial-fixed-20261027/mesh.json';PRIOR=BASE/'bracket-chord-planar-shared-faces-20261027.json';HELPER=ROOT/'scripts/check-shared-hex-hulls.py'
spec=importlib.util.spec_from_file_location('hulls',HELPER);h=importlib.util.module_from_spec(spec);spec.loader.exec_module(h)
def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def convex_hull(v):
    def turn(o,a,b):return (a[0]-o[0])*(b[1]-o[1])-(a[1]-o[1])*(b[0]-o[0])
    p=sorted(set(v))
    def half(seq):
        result=[]
        for q in seq:
            while len(result)>=2 and turn(result[-2],result[-1],q)<=0:result.pop()
            result.append(q)
        return result
    return half(p)[:-1]+half(reversed(p))[:-1]
def independent_convex(q):
    normal=h.cross(h.sub(q[1],q[0]),h.sub(q[2],q[0]));axis=max(range(3),key=lambda i:abs(normal[i]))
    if normal[axis]==0 or h.dot(normal,h.sub(q[3],q[0]))!=0:return False
    keep=[i for i in range(3) if i!=axis];projected=[(x[keep[0]],x[keep[1]]) for x in q];hull=convex_hull(projected)
    if len(hull)!=4:return False
    return any(projected == hull[i:]+hull[:i] or projected == (hull[i:]+hull[:i])[::-1] for i in range(4))
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    if a.output.exists():raise ValueError('OUTPUT_EXISTS')
    prior=json.loads(PRIOR.read_bytes())
    if prior['mesh_sha256']!=sha(MESH):raise ValueError('INPUT_IDENTITY')
    mesh=json.loads(MESH.read_bytes());r=[[float(x).as_integer_ratio() for x in q] for q in mesh['nodes_m']];den=max(d for q in r for _,d in q);points=[tuple(n*(den//d) for n,d in q) for q in r];cells=mesh['cells'];owners=defaultdict(list)
    for i,cell in enumerate(cells):
        for local in h.FACES:
            ordered=tuple(cell[k] for k in local);owners[frozenset(ordered)].append((i,ordered))
    counts=Counter()
    for shared,pair in owners.items():
        if len(pair)!=2:continue
        (i,face),(j,_)=pair
        if not h.certify([points[k] for k in cells[i]],[points[k] for k in cells[j]],[points[k] for k in sorted(shared)]):continue
        if independent_convex([points[k] for k in face]):counts['planar_convex_hull']+=1
        else:counts['inconclusive']+=1
    if counts['planar_convex_hull']!=prior['counts']['convex_planar_face'] or counts['inconclusive']:raise ValueError('AUDIT_DISAGREEMENT')
    report={'status':'exact_projected_hull_agreement','counts':dict(counts),'mesh_sha256':sha(MESH),'prior_sha256':sha(PRIOR),'helper_sha256':sha(HELPER),'script_sha256':sha(Path(__file__)),
            'limitations':['same plane certificate, parsed mesh and face conventions as original','projected hull check does not independently establish all inter-cell contacts','no CAD fidelity, physical calibration or production qualification']}
    with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps(report,indent=2))
if __name__=='__main__':main()
