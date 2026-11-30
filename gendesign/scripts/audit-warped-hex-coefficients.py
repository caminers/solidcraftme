#!/usr/bin/env python3
"""Cross-check every warped-face Bernstein coefficient by two exact constructions."""
from collections import Counter,defaultdict
import hashlib,importlib.util,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
CASE=ROOT/'outputs/stage2-benchmarks/native-six-uniform-overlap-case.json'
PRIOR=ROOT/'outputs/stage2-benchmarks/warped-shared-hex-interiors.json'
SOURCE=ROOT/'scripts/refine-warped-hex-interiors.py'
spec=importlib.util.spec_from_file_location('refine',SOURCE);ref=importlib.util.module_from_spec(spec);spec.loader.exec_module(ref)
old=ref.old;base=old.base

def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def product_numerators(cell,form):
    a,b,c,d,D=form;alpha=[];beta=[];gamma=[]
    for point in cell:
        q=base.sub(point,a);alpha.append(old.det(q,c,d));beta.append(old.det(b,q,d));gamma.append(old.det(b,c,q))
    out=[0]*27
    for i,one in enumerate(old.BITS):
        for j,two in enumerate(old.BITS):
            k=tuple(one[z]+two[z] for z in range(3));out[ref.idx(*k)]+=D*gamma[i]-alpha[i]*beta[j]
    return out

def compare(cell,form):
    transformed,_=ref.sample_coefficients(cell,form);numerators=product_numerators(cell,form);errors=[]
    for i in range(3):
        for j in range(3):
            for k in range(3):
                pos=ref.idx(i,j,k);den=(2 if i==1 else 1)*(2 if j==1 else 1)*(2 if k==1 else 1)
                if transformed[pos]*den != 512*numerators[pos]:errors.append(pos)
    return errors,transformed,numerators

def main():
    fixture=[(0,0,0),(10,0,0),(10,10,0),(0,10,0),(0,0,10),(10,0,10),(11,10,10),(0,10,10)]
    form=old.surface([fixture[k] for k in (1,2,6,5)]);errors,values,nums=compare(fixture,form)
    if errors or not form[-1]:raise ValueError('fixture coefficient mismatch')
    altered=values.copy();altered[13]+=1
    if altered[13]*8==512*nums[13]:raise ValueError('alteration not detected')
    receipt=json.loads(PRIOR.read_bytes())
    if receipt['mesh_case_sha256']!=sha(CASE) or receipt['script_sha256']!=sha(ROOT/'scripts/check-warped-shared-hex-interiors.py'):raise ValueError('prior identity mismatch')
    data=json.loads(CASE.read_bytes());nodes=data['mesh']['nodes_m'];cells=data['mesh']['cells']
    ratios=[[float(x).as_integer_ratio() for x in p] for p in nodes];den=max(d for p in ratios for _,d in p)
    points=[tuple(n*(den//d) for n,d in p) for p in ratios];owners=defaultdict(list)
    for i,cell in enumerate(cells):
        for local in base.FACES:
            face=tuple(cell[k] for k in local);owners[frozenset(face)].append((i,face))
    counts=Counter();examples=[]
    for shared,occ in owners.items():
        if len(occ)!=2:continue
        (i,ordered),(j,_)=occ;a=[points[k] for k in cells[i]];b=[points[k] for k in cells[j]]
        if base.certify(a,b,[points[k] for k in sorted(shared)]):counts['baseline_certified']+=1;continue
        counts['revisited']+=1;form=old.surface([points[k] for k in ordered])
        if form[-1]==0:counts['degenerate_surface']+=1;continue
        result=old.trial(a,b,[points[k] for k in ordered]);counts[result]+=1
        for index,cell in [(i,a),(j,b)]:
            errors,_,_=compare(cell,form);counts['cells_compared']+=1;counts['coefficients_compared']+=27
            if errors:
                counts['cells_with_mismatch']+=1;counts['coefficients_with_mismatch']+=len(errors)
                if len(examples)<20:examples.append({'cell':index,'face_cells':[i,j],'coefficient_indices':errors})
    expected=receipt['counts'];passed=(counts['revisited']==expected['revisited'] and counts['baseline_certified']==expected['baseline_certified'] and counts['opposite_interior_signs']==expected['opposite_interior_signs'] and counts['inconclusive_coefficients']==expected['inconclusive_coefficients'] and counts['cells_compared']==2*expected['revisited'] and not counts['coefficients_with_mismatch'])
    report={'mesh_case_sha256':sha(CASE),'prior_receipt_sha256':sha(PRIOR),'sample_transform_source_sha256':sha(SOURCE),'script_sha256':sha(Path(__file__)),'counts':dict(counts),'first_mismatches':examples,'synthetic_and_mutation_fixtures_passed':True,'passed':passed,
            'limitations':['independent coefficient constructions share the mesh, coordinate conversion, face ordering and implicit surface equation','does not establish surface/CAD correspondence or all cell contacts','no individual injectivity or physical calibration']}
    (ROOT/'outputs/stage2-benchmarks/warped-hex-full-coefficient-audit.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
    if not passed:raise SystemExit(1)
if __name__=='__main__':main()
