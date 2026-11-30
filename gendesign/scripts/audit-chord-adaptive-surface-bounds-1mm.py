#!/usr/bin/env python3
"""Verify adaptive surface certificate using independently reconstructed leaves."""
import argparse
import hashlib
import json
from collections import Counter
from pathlib import Path
import numpy as np

ROOT=Path(__file__).resolve().parents[1]; BASE=ROOT/'outputs/stage2-benchmarks'
SURFACE=BASE/'spatial-surface-pair-bracket-hashchecked-20261027/surface.json'; MESH=BASE/'bracket-chord-expanded-trial-fixed-20261027/mesh.json'
FACES=((0,3,2,1),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7))
def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def midpoint(p,q):
    sums=[a+b for a,b in zip(p,q,strict=True)]
    if any(x%2 for x in sums):raise ValueError('NONINTEGER_MIDPOINT')
    return tuple(x//2 for x in sums)
def dist2(p,q):return sum((a-b)**2 for a,b in zip(p,q,strict=True))
def split_tri(root,scale):
    stack=[(root,0)]
    while stack:
        q,depth=stack.pop(); edges=((0,1),(1,2),(2,0)); lengths=[dist2(q[a],q[b]) for a,b in edges]; k=lengths.index(max(lengths))
        if lengths[k]*1000000 <= scale**2:
            yield q;continue
        if depth>=24:raise ValueError('TRIANGLE_DEPTH')
        a,b=edges[k]; c=3-a-b; m=midpoint(q[a],q[b])
        stack.extend([((m,q[b],q[c]),depth+1),((q[a],m,q[c]),depth+1)])
def split_quad(root,scale):
    stack=[(root,0)]
    while stack:
        q,depth=stack.pop()
        if max(dist2(q[i],q[j]) for i in range(4) for j in range(i))*1000000<=scale**2:
            yield q;continue
        if depth>=12:raise ValueError('PATCH_DEPTH')
        a,b,c,d=q; ab=midpoint(a,b);bc=midpoint(b,c);cd=midpoint(c,d);da=midpoint(d,a);x=midpoint(ab,cd)
        children=((a,ab,x,da),(ab,b,bc,x),(x,bc,c,cd),(da,x,cd,d))
        stack.extend((child,depth+1) for child in reversed(children))
def check(q,w,limit):return all(dist2(p,w)<=limit*limit for p in q)
def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ('report','proof','output'):parser.add_argument('--'+name,type=Path,required=True)
    args=parser.parse_args()
    if args.output.exists():raise ValueError('OUTPUT_EXISTS')
    r=json.loads(args.report.read_bytes())
    if sha(args.proof)!=r['proof_sha256'] or sha(SURFACE)!=r['source_sha256'] or sha(MESH)!=r['mesh_sha256']:raise ValueError('HASH_MISMATCH')
    s,m=json.loads(SURFACE.read_bytes()),json.loads(MESH.read_bytes());scale=int(r['scale_denominator_per_m'])
    def conv(points):
        result=[]
        for p in points:
            q=[]
            for v in p:
                n,d=float(v).as_integer_ratio()
                if scale%d:raise ValueError('SCALE')
                q.append(n*(scale//d))
            result.append(tuple(q))
        return result
    src,nodes=conv(s['points_m']),conv(m['nodes_m'])
    ordered=[tuple(cell[i] for i in face) for cell in m['cells'] for face in FACES]
    counts=Counter(tuple(sorted(f)) for f in ordered)
    if max(counts.values())>2:raise ValueError('NONMANIFOLD')
    faces=[f for f in ordered if counts[tuple(sorted(f))]==1]
    tris=[]
    for t in s['triangles']:
        ids=t['vertices']
        if len(ids)!=3 or len(set(ids))!=3 or any(i<0 or i>=len(src) for i in ids):raise ValueError('INVALID_TRIANGLE')
        tris.extend(split_tri(tuple(src[i] for i in ids),scale))
    quads=[]
    for face in faces:quads.extend(split_quad(tuple(nodes[i] for i in face),scale))
    sw=[p for q in tris for p in q]; mw=[p for q in quads for p in q]
    with np.load(args.proof,allow_pickle=False) as data:lw=data['leaf_witnesses'];pw=data['patch_witnesses']
    if (len(tris)!=r['capture_to_mesh']['leaves'] or len(quads)!=r['mesh_to_capture']['patches'] or len(faces)!=r['exterior_bilinear_faces'] or len(lw)!=len(tris) or len(pw)!=len(quads)):raise ValueError('COUNT')
    for group,indices,witnesses,limit in ((tris,lw,mw,int(r['capture_to_mesh']['upper_numerator'])),(quads,pw,sw,int(r['mesh_to_capture']['upper_numerator']))):
        for q,i in zip(group,indices,strict=True):
            i=int(i)
            if i<0 or i>=len(witnesses) or not check(q,witnesses[i],limit):raise ValueError('INVALID_BOUND')
    result={'status':'all_adaptive_control_point_inequalities_verified','report_sha256':sha(args.report),'proof_sha256':sha(args.proof),'auditor_sha256':sha(Path(__file__)),'source_triangle_leaves_checked':len(tris),'mesh_bilinear_patches_checked':len(quads),'limitations':['same face conventions and subdivision policy as generator','parsed surfaces only; native CAD and injectivity not qualified']}
    with args.output.open('x') as f:json.dump(result,f,indent=2);f.write('\n')
    print(json.dumps(result,indent=2))
if __name__=='__main__':main()
