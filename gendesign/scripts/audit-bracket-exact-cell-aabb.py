#!/usr/bin/env python3
"""Enumerate nonshared Hex8 AABB contacts on an exact dyadic integer grid."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks'
MESH=BASE/'bracket-chord-expanded-trial-fixed-20261027/mesh.json';PRIOR=BASE/'bracket-chord-nonshared-hulls-20261027.json'
def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def audit(nodes,cells):
    boxes=[]
    for i,cell in enumerate(cells):
        if len(cell)!=8 or len(set(cell))!=8 or any(k<0 or k>=len(nodes) for k in cell):raise ValueError('CELL_INVALID')
        bounds=[(min(nodes[k][j] for k in cell),max(nodes[k][j] for k in cell)) for j in range(3)]
        boxes.append((bounds[0][0],bounds[0][1],bounds[1][0],bounds[1][1],bounds[2][0],bounds[2][1],i,frozenset(cell)))
    boxes.sort(key=lambda x:(x[0],x[6]));counts=Counter();examples=[]
    for k,a in enumerate(boxes):
        for b in boxes[k+1:]:
            if b[0]>a[1]:break
            counts['x_overlap_candidates']+=1
            if b[2]>a[3] or a[2]>b[3] or b[4]>a[5] or a[4]>b[5]:continue
            counts['closed_aabb_overlap_pairs']+=1
            if a[7].isdisjoint(b[7]):
                counts['nonshared_overlap']+=1
                if len(examples)<20:examples.append(sorted((a[6],b[6])))
            else:counts['shared_overlap']+=1
    return counts,examples

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    if a.output.exists():raise ValueError('OUTPUT_EXISTS')
    prior=json.loads(PRIOR.read_bytes())
    if prior['mesh_sha256']!=sha(MESH):raise ValueError('INPUT_IDENTITY')
    # Closed boxes that touch must count; shifted disconnected boxes must not.
    cube=[(0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1)]
    two=cube+[(x+1,y,z) for x,y,z in cube]+[(x+3,y,z) for x,y,z in cube]
    c,_=audit(two,[list(range(8)),list(range(8,16)),list(range(16,24))])
    if c['nonshared_overlap']!=1:raise ValueError('CONTROL_FAILED')
    data=json.loads(MESH.read_bytes());ratios=[[float(v).as_integer_ratio() for v in p] for p in data['nodes_m']];den=max(d for p in ratios for _,d in p);nodes=[tuple(n*(den//d) for n,d in p) for p in ratios]
    counts,examples=audit(nodes,data['cells'])
    if counts['nonshared_overlap']!=prior['nonshared_aabb_pairs']:raise ValueError('PRIOR_DISAGREEMENT')
    report={'status':'exact_dyadic_closed_aabb_enumeration','nodes':len(nodes),'cells':len(data['cells']),'counts':dict(counts),'nonshared_overlap_examples':examples,'scale_denominator_per_m':str(den),'mesh_sha256':sha(MESH),'prior_sha256':sha(PRIOR),'script_sha256':sha(Path(__file__)),
        'limitations':['AABB separation alone applies only to pairs with no common nodes','shared-node contacts and cell self-injectivity require separate checks','same parsed mesh and cell connectivity; no exact CAD or physical validation']}
    with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps(report,indent=2))
if __name__=='__main__':main()
