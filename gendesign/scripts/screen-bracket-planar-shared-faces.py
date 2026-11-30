#!/usr/bin/env python3
"""Exact planar convexity screen on prior plane-separated shared Hex8 faces."""
import argparse
from collections import Counter,defaultdict
import hashlib
import importlib.util
import json
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks'
MESH=BASE/'bracket-chord-expanded-trial-fixed-20261027/mesh.json';PRIOR=BASE/'bracket-chord-shared-hulls-20261027.json'
HELPER=ROOT/'scripts/check-shared-hex-hulls.py'
spec=importlib.util.spec_from_file_location('hulls',HELPER);h=importlib.util.module_from_spec(spec);spec.loader.exec_module(h)
def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def same_cycle(a,b):
    return any(tuple(b)==tuple((list(a[i:])+list(a[:i]))[::direction]) for i in range(4) for direction in (1,-1))
def convex_planar(quad):
    edges=[h.sub(quad[(i+1)%4],quad[i]) for i in range(4)]
    normals=[h.cross(edges[i],edges[(i+1)%4]) for i in range(4)]
    n=normals[0]
    return any(n) and h.dot(n,h.sub(quad[3],quad[0]))==0 and all(h.dot(n,x)>0 for x in normals)
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--remaining',type=Path,required=True);args=p.parse_args()
    if args.output.exists() or args.remaining.exists():raise ValueError('OUTPUT_EXISTS')
    square=[(0,0,0),(2,0,0),(2,2,0),(0,2,0)]
    concave=[(0,0,0),(2,0,0),(1,1,0),(0,2,0)]
    warped=[(0,0,0),(2,0,0),(2,2,1),(0,2,0)]
    if not convex_planar(square) or convex_planar(concave) or convex_planar(warped) or same_cycle((0,1,2,3),(0,2,1,3)):raise ValueError('CONTROL_FAILED')
    prior=json.loads(PRIOR.read_bytes())
    if prior['mesh_sha256']!=sha(MESH):raise ValueError('INPUT_IDENTITY')
    mesh=json.loads(MESH.read_bytes());r=[[float(x).as_integer_ratio() for x in p] for p in mesh['nodes_m']];den=max(d for p in r for _,d in p);points=[tuple(n*(den//d) for n,d in p) for p in r];cells=mesh['cells'];owners=defaultdict(list)
    for i,cell in enumerate(cells):
        for local in h.FACES:
            face=tuple(cell[k] for k in local);owners[frozenset(face)].append((i,face))
    counts=Counter();remaining=[]
    for shared,owners_pair in owners.items():
        if len(owners_pair)>2:raise ValueError('NONMANIFOLD')
        if len(owners_pair)!=2:continue
        (i,left_face),(j,right_face)=owners_pair
        if frozenset(cells[i])&frozenset(cells[j])!=shared:raise ValueError('SHARED_NODES')
        if not h.certify([points[k] for k in cells[i]],[points[k] for k in cells[j]],[points[k] for k in sorted(shared)]):
            counts['not_plane_certified']+=1;continue
        counts['plane_certified']+=1
        if same_cycle(left_face,right_face) and convex_planar([points[k] for k in left_face]):counts['convex_planar_face']+=1
        else:counts['inconclusive']+=1;remaining.append({'cells':[i,j],'shared_nodes':sorted(shared)})
    if counts['plane_certified']!=prior['counts']['face_certified'] or counts['not_plane_certified']!=prior['counts']['face_inconclusive']:raise ValueError('PRIOR_COUNT_MISMATCH')
    with args.remaining.open('x') as f:json.dump(remaining,f,separators=(',',':'));f.write('\n')
    report={'status':'completed_sufficient_planar_face_screen','counts':dict(counts),'mesh_sha256':sha(MESH),'prior_sha256':sha(PRIOR),'helper_sha256':sha(HELPER),'remaining_sha256':sha(args.remaining),'script_sha256':sha(Path(__file__)),
      'method':'exact coplanarity, strict convex cyclic quad, matching face cycles, and prior strict opposing hull-plane certificate',
      'limitations':['reuses prior hull-plane predicate and input conventions','independent review of bilinear-face coverage and implementation is needed','only prior plane-certified face pairs checked','no native CAD or physical validation']}
    with args.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps(report,indent=2))
if __name__=='__main__':main()
