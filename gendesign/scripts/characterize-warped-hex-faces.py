#!/usr/bin/env python3
"""Describe face warp and implicit-surface coordinate ranges, not mesh validity."""
from collections import Counter,defaultdict
import hashlib,importlib.util,json,math
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1]
CASE=ROOT/'outputs/stage2-benchmarks/native-six-uniform-overlap-case.json'
SOURCE=ROOT/'scripts/check-warped-shared-hex-interiors.py'
PRIOR=ROOT/'outputs/stage2-benchmarks/warped-shared-hex-subdivision.json'
spec=importlib.util.spec_from_file_location('warped',SOURCE);old=importlib.util.module_from_spec(spec);spec.loader.exec_module(old);base=old.base

def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def warp(face):
    a,b,c,d=map(lambda x:np.asarray(x,dtype=float),face)
    normal=np.cross(b-a,d-a);length=np.linalg.norm(normal)
    scale=max(np.linalg.norm(face[(i+1)%4]-face[i]) for i in range(4))
    if length==0 or scale==0:return None
    value=abs(float(np.dot(c-a,normal)))/(length*scale)
    return value if math.isfinite(value) else None

def center(form,cell):
    a,b,c,d,D=form
    q=tuple(sum(p[k] for p in cell)-8*a[k] for k in range(3))
    alpha=old.det(q,c,d);beta=old.det(b,q,d);gamma=old.det(b,c,q)
    # 64 * F(center); alpha and beta are eight times their center values.
    f=8*D*gamma-alpha*beta
    s=1 if D>0 else -1;limit=8*abs(D)
    in_range=0<=s*alpha<=limit and 0<=s*beta<=limit
    return f,in_range

def main():
    square=np.array([[0,0,0],[1,0,0],[1,1,0],[0,1,0]],float)
    bent=np.array([[0,0,0],[1,0,0],[1,1,0.1],[0,1,0]],float)
    if warp(square)!=0 or not 0<warp(bent)<0.11:raise ValueError('fixture failure')
    prior=json.loads(PRIOR.read_bytes());
    if prior['mesh_case_sha256']!=sha(CASE) or prior['prior_source_sha256']!=sha(SOURCE):raise ValueError('identity mismatch')
    data=json.loads(CASE.read_bytes());nodes=data['mesh']['nodes_m'];cells=data['mesh']['cells']
    ratios=[[float(x).as_integer_ratio() for x in p] for p in nodes];den=max(d for p in ratios for _,d in p)
    points=[tuple(n*(den//d) for n,d in p) for p in ratios];float_points=np.asarray(nodes,dtype=float)
    owners=defaultdict(list)
    for i,cell in enumerate(cells):
        for fi,local in enumerate(base.FACES):
            face=tuple(cell[k] for k in local);owners[frozenset(face)].append((i,fi,face))
    counts=Counter();groups=defaultdict(list);examples=[]
    for shared,occ in owners.items():
        if len(occ)!=2:continue
        (i,_,ordered),(j,_,_)=occ;a=[points[k] for k in cells[i]];b=[points[k] for k in cells[j]]
        if base.certify(a,b,[points[k] for k in sorted(shared)]):continue
        form=old.surface([points[k] for k in ordered]);result=old.trial(a,b,[points[k] for k in ordered])
        if result=='opposite_interior_signs':continue
        if form[-1]==0:counts['degenerate']+=1;continue
        fa,ina=center(form,a);fb,inb=center(form,b)
        kind='same_center_sign' if fa*fb>0 else 'opposite_center_sign' if fa*fb<0 else 'zero_center_sign'
        counts[kind]+=1;counts[kind+'_both_basis_coordinates_in_unit_square' if ina and inb else kind+'_at_least_one_outside']+=1
        value=warp(float_points[list(ordered)])
        if value is None:counts[kind+'_warp_unavailable']+=1
        else:groups[kind].append(value)
        if len(examples)<12:examples.append({'cells':[i,j],'kind':kind,'normalized_corner_warp':value,'first_center_inside_basis_square':ina,'second_center_inside_basis_square':inb})
    if counts['same_center_sign']!=prior['counts']['same_midpoint_sign'] or counts['opposite_center_sign']!=prior['counts']['subdivision_inconclusive']:raise ValueError('prior counts mismatch')
    stats={name:{'count':len(vals),'min':float(np.min(vals)),'median':float(np.median(vals)),'p95':float(np.quantile(vals,0.95)),'max':float(np.max(vals)),'at_most_1e-12':int(sum(v<=1e-12 for v in vals)),'over_1e-4':int(sum(v>1e-4 for v in vals))} for name,vals in groups.items()}
    report={'mesh_case_sha256':sha(CASE),'prior_sha256':sha(PRIOR),'source_sha256':sha(SOURCE),'script_sha256':sha(Path(__file__)),
            'counts':dict(counts),'normalized_face_warp':stats,'examples':examples,'fixtures_passed':True,'qualification':'research_only_unqualified',
            'limitations':['warp ratios use floating arithmetic and are descriptive, not a geometric tolerance','basis-coordinate check at cell centers only; not a certificate for whole cells','no cell nonintersection, CAD fidelity or physical calibration']}
    (ROOT/'outputs/stage2-benchmarks/unresolved-warped-face-characterization.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if __name__=='__main__':main()
