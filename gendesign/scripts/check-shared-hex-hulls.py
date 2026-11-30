#!/usr/bin/env python3
"""Sufficient plane certificates for indexed contacts between Hex8 cells."""
from collections import Counter,defaultdict
import hashlib,itertools,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
CASE=ROOT/'outputs/stage2-benchmarks/native-six-uniform-overlap-case.json'
AUDIT=ROOT/'outputs/stage2-benchmarks/nonshared-hex-index-audit.json'
FACES=((0,1,2,3),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7))
EDGES=sorted({tuple(sorted((f[i],f[(i+1)%4]))) for f in FACES for i in range(4)})
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def sub(a,b):return tuple(x-y for x,y in zip(a,b))
def cross(a,b):return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def dot(a,b):return sum(x*y for x,y in zip(a,b))
def total(vecs):return tuple(sum(v[i] for v in vecs) for i in range(3))
def features(cell,parts):return {frozenset(cell[i] for i in part) for part in parts}
def certify(a,b,shared):
    if len(set(a)) != len(a) or len(set(b)) != len(b) or not set(shared).issubset(a) or not set(shared).issubset(b):
        return False
    origin=shared[0]
    a_non=[sub(p,origin) for p in a if p not in shared];b_non=[sub(p,origin) for p in b if p not in shared]
    if not a_non or not b_non:return False
    sa,sb=total(a_non),total(b_non)
    candidates=[sub(sa,sb),sa,sb,*a_non,*b_non]
    if len(shared)==2:
        edge=sub(shared[1],origin)
        candidates=[cross(edge,cross(edge,c)) for c in candidates]+[cross(edge,c) for c in candidates]
    elif len(shared)==4:
        candidates=[cross(sub(shared[1],origin),sub(shared[2],origin))]
    for n in candidates:
        if not any(n) or any(dot(n,sub(p,origin))!=0 for p in shared):continue
        aa=[dot(n,v) for v in a_non];bb=[dot(n,v) for v in b_non]
        if (all(x>0 for x in aa) and all(x<0 for x in bb)) or (all(x<0 for x in aa) and all(x>0 for x in bb)):return True
    return False

def main():
    cube=[(0,0,0),(2,0,0),(2,2,0),(0,2,0),(0,0,2),(2,0,2),(2,2,2),(0,2,2)]
    for shift in [(2,0,0),(2,2,0),(2,2,2)]:
        other=[tuple(p[i]+shift[i] for i in range(3)) for p in cube];shared=sorted(set(cube)&set(other))
        if not certify(cube,other,shared):raise ValueError('valid contact fixture refused')
    overlap=[(x+1,y,z) for x,y,z in cube]
    if certify(cube,overlap,[(2,0,0)]):raise ValueError('overlap falsely certified')
    data=json.loads(CASE.read_bytes());nodes=data['mesh']['nodes_m'];cells=data['mesh']['cells']
    ratios=[[float(v).as_integer_ratio() for v in p] for p in nodes];den=max(d for point in ratios for _,d in point)
    points=[tuple(n*(den//d) for n,d in point) for point in ratios]
    by_node=defaultdict(list)
    for i,cell in enumerate(cells):
        if len(cell)!=8 or len(set(cell))!=8:raise ValueError('invalid cell')
        for n in cell:by_node[n].append(i)
    pairs=set()
    for incident in by_node.values():
        pairs.update(itertools.combinations(incident,2))
        if len(pairs)>500000:raise ValueError('pair cap')
    counts=Counter();examples=[]
    for i,j in sorted(pairs):
        ca,cb=cells[i],cells[j];common=frozenset(ca)&frozenset(cb)
        if len(common)==1:kind='vertex'
        elif len(common)==2 and common in features(ca,EDGES) and common in features(cb,EDGES):kind='edge'
        elif len(common)==4 and common in features(ca,FACES) and common in features(cb,FACES):kind='face'
        else:kind='unsupported'
        counts[kind+'_pairs']+=1
        ok=False if kind=='unsupported' else certify([points[k] for k in ca],[points[k] for k in cb],[points[k] for k in sorted(common)])
        counts[kind+('_certified' if ok else '_inconclusive')]+=1
        if not ok and len(examples)<30:examples.append({'cells':[i,j],'kind':kind,'shared_nodes':sorted(common)})
    audit=json.loads(AUDIT.read_bytes())
    if not audit['passed'] or audit['mesh_case_sha256']!=sha(CASE) or audit['shared_aabb_pairs']!=len(pairs):raise ValueError('pair count mismatch with full index audit')
    report={'mesh_case_sha256':sha(CASE),'index_audit_sha256':sha(AUDIT),'script_sha256':sha(Path(__file__)),'shared_pairs':len(pairs),'counts':dict(counts),'first_inconclusive':examples,'fixtures_passed':True,'integer_denominator_power_of_two':den.bit_length()-1,'qualification':'research_only_unqualified','limitations':['candidate planes are sufficient only; inconclusive is not proof of intersection','convex hull contact does not establish bilinear face injectivity or exact contact set','shared features and parsed Hex8 ordering assumed','no exact CAD, near-clearance, or physical calibration qualification']}
    (ROOT/'outputs/stage2-benchmarks/shared-hex-hull-screen.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if __name__=='__main__':main()
