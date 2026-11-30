#!/usr/bin/env python3
"""Numerically propose, then exactly verify, shared-vertex/edge hull planes."""
from collections import Counter,defaultdict
import hashlib,importlib.util,itertools,json
from pathlib import Path
import numpy as np
from scipy.optimize import linprog
ROOT=Path(__file__).resolve().parents[1]
SOURCE=ROOT/'scripts/check-shared-hex-hulls.py'
CASE=ROOT/'outputs/stage2-benchmarks/native-six-uniform-overlap-case.json'
PREVIOUS=ROOT/'outputs/stage2-benchmarks/shared-hex-hull-screen.json'
spec=importlib.util.spec_from_file_location('contact_screen',SOURCE);base=importlib.util.module_from_spec(spec);spec.loader.exec_module(base)
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def unit(v):
    a=np.asarray(v,dtype=float);norm=np.linalg.norm(a)
    if not np.isfinite(norm) or norm==0:raise ValueError('zero or nonfinite vector')
    return a/norm

def propose(a,b,shared):
    if len(set(a))!=len(a) or len(set(b))!=len(b) or not set(shared).issubset(a) or not set(shared).issubset(b):return 'invalid_geometry'
    origin=shared[0]
    aa=[base.sub(p,origin) for p in a if p not in shared];bb=[base.sub(p,origin) for p in b if p not in shared]
    edge=base.sub(shared[1],origin) if len(shared)==2 else None
    matrix=np.array([-unit(v) for v in aa]+[unit(v) for v in bb])
    equality=None if edge is None else np.array([unit(edge)])
    result=linprog(np.zeros(3),A_ub=matrix,b_ub=-np.ones(len(matrix)),A_eq=equality,b_eq=None if edge is None else np.zeros(1),bounds=[(None,None)]*3,method='highs')
    if not result.success:return 'lp_no_solution'
    if not np.isfinite(result.x).all():return 'lp_nonfinite'
    ratios=[float(v).as_integer_ratio() for v in result.x];den=max(d for _,d in ratios);normal=tuple(n*(den//d) for n,d in ratios)
    if edge is not None:normal=base.cross(edge,base.cross(edge,normal))
    if not any(normal) or any(base.dot(normal,base.sub(p,origin))!=0 for p in shared):return 'exact_refused'
    av=[base.dot(normal,v) for v in aa];bv=[base.dot(normal,v) for v in bb]
    if (all(x>0 for x in av) and all(x<0 for x in bv)) or (all(x<0 for x in av) and all(x>0 for x in bv)):
        return 'exact_certified'
    return 'exact_refused'

def main():
    cube=[(0,0,0),(2,0,0),(2,2,0),(0,2,0),(0,0,2),(2,0,2),(2,2,2),(0,2,2)]
    for shift in [(2,2,0),(2,2,2)]:
        other=[tuple(p[i]+shift[i] for i in range(3)) for p in cube];shared=sorted(set(cube)&set(other))
        if propose(cube,other,shared)!='exact_certified':raise ValueError('valid contact fixture failed')
    # Same control points on both sides cannot have strict opposite signs.
    if propose(cube,cube,[cube[0]])=='exact_certified':raise ValueError('overlap falsely certified')
    previous=json.loads(PREVIOUS.read_bytes())
    if previous['mesh_case_sha256']!=sha(CASE) or previous['script_sha256']!=sha(SOURCE):raise ValueError('previous source mismatch')
    data=json.loads(CASE.read_bytes());nodes=data['mesh']['nodes_m'];cells=data['mesh']['cells']
    ratios=[[float(v).as_integer_ratio() for v in p] for p in nodes];den=max(d for p in ratios for _,d in p)
    points=[tuple(n*(den//d) for n,d in p) for p in ratios]
    by_node=defaultdict(list)
    for i,cell in enumerate(cells):
        for node in cell:by_node[node].append(i)
    pairs=set()
    for incident in by_node.values():
        pairs.update(itertools.combinations(incident,2))
        if len(pairs)>500000:raise ValueError('pair cap')
    counts=Counter();examples=[];calls=0
    for i,j in sorted(pairs):
        ca,cb=cells[i],cells[j];common=frozenset(ca)&frozenset(cb)
        if len(common)==1:kind='vertex'
        elif len(common)==2 and common in base.features(ca,base.EDGES) and common in base.features(cb,base.EDGES):kind='edge'
        else:continue
        a=[points[k] for k in ca];b=[points[k] for k in cb];shared=[points[k] for k in sorted(common)]
        if base.certify(a,b,shared):continue
        calls+=1
        if calls>788:raise ValueError('LP call cap')
        result=propose(a,b,shared);counts[kind+'_'+result]+=1
        if result!='exact_certified' and len(examples)<25:examples.append({'cells':[i,j],'kind':kind,'reason':result})
    if counts['vertex_exact_certified']+sum(v for k,v in counts.items() if k.startswith('vertex_') and k!='vertex_exact_certified')!=previous['counts']['vertex_inconclusive'] or counts['edge_exact_certified']+sum(v for k,v in counts.items() if k.startswith('edge_') and k!='edge_exact_certified')!=previous['counts']['edge_inconclusive']:raise ValueError('baseline reproduction failed')
    report={'mesh_case_sha256':sha(CASE),'prior_screen_sha256':sha(PREVIOUS),'prior_screen_source_sha256':sha(SOURCE),'script_sha256':sha(Path(__file__)),
            'baseline_shared_pairs':len(pairs),'lp_calls':calls,'lp_call_cap':788,'outcomes':dict(counts),'first_unresolved':examples,'fixtures_passed':True,
            'remaining_face_inconclusive':previous['counts']['face_inconclusive'],'qualification':'research_only_unqualified',
            'limitations':['LP only proposes directions; exact checks are sufficient certificates subject to implementation','unsuccessful candidate search does not prove intersection','face-sharing pairs not refined; individual cell injectivity and CAD/material qualification remain open']}
    (ROOT/'outputs/stage2-benchmarks/shared-hex-contact-lp.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if __name__=='__main__':main()
