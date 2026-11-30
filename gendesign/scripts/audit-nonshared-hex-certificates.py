#!/usr/bin/env python3
"""Independent direct-enumeration and exact-dot certificate audit for Hex8 hulls."""
import hashlib,itertools,json,math,struct
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1]
CASE=ROOT/'outputs/stage2-benchmarks/native-six-uniform-overlap-case.json'
INDEX=ROOT/'outputs/stage2-benchmarks/nonshared-hex-index-audit.json'
SCREEN=ROOT/'outputs/stage2-benchmarks/nonshared-hex-hull-separation.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def decode(x):
    bits=struct.unpack('>Q',struct.pack('>d',float(x)))[0]
    sign=-1 if bits>>63 else 1; exp=(bits>>52)&2047; mant=bits&((1<<52)-1)
    if exp==2047:raise ValueError('nonfinite binary64')
    return (sign*(mant if exp==0 else ((1<<52)|mant)), -1074 if exp==0 else exp-1075)
def exact_grid(values):
    decoded=[[decode(v) for v in p] for p in values]
    base=min((e for point in decoded for n,e in point if n),default=0)
    return [tuple(n << (e-base) if n else 0 for n,e in point) for point in decoded],base

def candidate_axes(a,b):
    yield np.array([1.,0.,0.]);yield np.array([0.,1.,0.]);yield np.array([0.,0.,1.])
    yield np.sum(b,axis=0)-np.sum(a,axis=0)
    for q in (a,b):
        for i,j,k in itertools.combinations(range(8),3):
            yield np.cross(q[j]-q[i],q[k]-q[i])

def certificate(a,b,ai,bi):
    for direction in candidate_axes(a,b):
        if not np.isfinite(direction).all() or not np.any(direction):continue
        pa=a@direction;pb=b@direction
        if not (max(pa)<min(pb) or max(pb)<min(pa)):continue
        components=[float(x).as_integer_ratio() for x in direction]
        denominator=max(d for _,d in components)
        normal=tuple(n*(denominator//d) for n,d in components)
        da=[sum(x*y for x,y in zip(normal,p)) for p in ai]
        db=[sum(x*y for x,y in zip(normal,p)) for p in bi]
        if max(da)<min(db) or max(db)<min(da):return True
    return False

def main():
    for x in [0.,-0.,1.,-3.5,2.**-1074,2.**-1022,1e200]:
        n,e=decode(x);p,q=float(x).as_integer_ratio()
        if (n*(1<<e) if e>=0 else n)!=(p if e>=0 else p*((1<<(-e))//q)):raise ValueError('binary64 decoding mismatch')
    cube=np.array([[0,0,0],[2,0,0],[2,2,0],[0,2,0],[0,0,2],[2,0,2],[2,2,2],[0,2,2]],dtype=float)
    for shift,expected in [(3,True),(2,False),(0,False)]:
        other=cube+np.array([shift,0,0]);grid,_=exact_grid(np.concatenate((cube,other)))
        if certificate(cube,other,grid[:8],grid[8:])!=expected:raise ValueError('cube fixture failed')
    case=json.loads(CASE.read_bytes());points=np.asarray(case['mesh']['nodes_m'],dtype=np.float64);cells=np.asarray(case['mesh']['cells'],dtype=np.int64)
    if not np.isfinite(points).all() or np.any(cells<0) or np.any(cells>=len(points)):raise ValueError('invalid mesh')
    integer,base=exact_grid(points);vertices=points[cells];lo=vertices.min(axis=1);hi=vertices.max(axis=1)
    total=shared=certified=0;unresolved=[]
    for i in range(len(cells)):
        candidates=np.flatnonzero(np.all(lo<=hi[i],axis=1)&np.all(hi>=lo[i],axis=1))
        for j in candidates:
            if j<=i:continue
            if set(cells[i]) & set(cells[j]):shared+=1;continue
            total+=1
            if total>500000:raise ValueError('pair limit')
            ai=[integer[k] for k in cells[i]];bi=[integer[k] for k in cells[j]]
            if certificate(vertices[i],vertices[j],ai,bi):certified+=1
            elif len(unresolved)<20:unresolved.append([i,int(j)])
    audit=json.loads(INDEX.read_bytes());screen=json.loads(SCREEN.read_bytes())
    passed=audit['passed'] and audit['mesh_case_sha256']==sha(CASE) and screen['mesh_case_sha256']==sha(CASE) and total==audit['nonshared_aabb_pairs'] and shared==audit['shared_aabb_pairs'] and certified==total
    report={'mesh_case_sha256':sha(CASE),'index_audit_sha256':sha(INDEX),'original_screen_sha256':sha(SCREEN),'script_sha256':sha(Path(__file__)),
            'queries':len(cells),'shared_pairs_skipped':shared,'nonshared_pairs':total,'independently_certified_pairs':certified,
            'unresolved_count':total-certified,'unresolved_examples':unresolved,'binary64_base_exponent':base,'decoding_and_cube_fixtures_passed':True,'passed':passed,
            'limitations':['float candidate directions are only proposals; exact integer dot products certify strict separation','same JSON mesh and Hex8 ordering as original screen','shared-index pairs, individual injectivity, CAD and calibration remain unqualified']}
    (ROOT/'outputs/stage2-benchmarks/nonshared-hex-certificate-audit.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
    if not passed:raise SystemExit(1)
if __name__=='__main__':main()
