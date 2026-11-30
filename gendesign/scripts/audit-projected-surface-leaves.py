#!/usr/bin/env python3
"""Independently audit dyadic leaf coverage and exact bounds for indexed witness trial."""
import contextlib, gzip, hashlib, io, json, runpy
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';RECEIPT=OUT/'whole-surface-exact-projected-leaves.json';LIMIT=1_000_000;FACTOR=2**24
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    base=runpy.run_path(str(ROOT/'scripts/estimate-surface-patch-upper.py'));helper=runpy.run_path(str(ROOT/'scripts/check-all-shared-exact.py'))
tri=base['triangles'];quad=base['quads'];record=json.loads(RECEIPT.read_bytes())
if record['source_sha256']!=sha(base['SOURCE']) or record['mesh_model_sha256']!=sha(base['mesh']['model']) or record['script_sha256']!=sha(ROOT/'scripts/exact-projected-surface-leaves.py'):raise ValueError('input identities differ')
coords,den=helper['integer_points'](np.concatenate([tri.reshape(-1,3),quad.reshape(-1,3)]).tolist());ti=[coords[3*i:3*i+3] for i in range(len(tri))];offset=3*len(tri);qi=[coords[offset+4*i:offset+4*i+4] for i in range(len(quad))];scale=den*FACTOR

def trival(points,u,v,n):
    if n<1 or n>4096 or n&(n-1) or u<0 or v<0 or u+v>n:raise ValueError('invalid triangle parameters')
    return tuple(sum(points[a][k]*w for a,w in enumerate((n-u-v,u,v)))*(FACTOR//n) for k in range(3))
def quadval(points,u,v,n):
    if n<1 or n>4096 or n&(n-1) or not 0<=u<=n or not 0<=v<=n:raise ValueError('invalid quad parameters')
    weights=((n-u)*(n-v),u*(n-v),u*v,(n-u)*v)
    return tuple(sum(points[a][k]*weights[a] for a in range(4))*(FACTOR//(n*n)) for k in range(3))
def children(kind,p):
    if kind=='triangle':
        a,b,c=p;double=lambda x:(2*x[0],2*x[1]);mid=lambda x,y:(x[0]+y[0],x[1]+y[1]);A,B,C=map(double,(a,b,c));ab,bc,ca=mid(a,b),mid(b,c),mid(c,a)
        return ((A,ab,ca),(ab,B,bc),(ca,bc,C),(ab,bc,ca))
    x,y=p[0];return tuple(((2*x+i,2*y+j),(2*x+i+1,2*y+j),(2*x+i+1,2*y+j+1),(2*x+i,2*y+j+1)) for i in range(2) for j in range(2))
def cross(a,b,p):return (b[0]-a[0])*(p[1]-a[1])-(b[1]-a[1])*(p[0]-a[0])
def contains_triangle(parent,point):
    signs=[cross(parent[i],parent[(i+1)%3],point) for i in range(3)]
    return all(x>=0 for x in signs) or all(x<=0 for x in signs)
def contains(kind,parent,leaf,multiplier):
    scaled=[(x*multiplier,y*multiplier) for x,y in parent]
    if kind=='triangle':return all(contains_triangle(scaled,p) for p in leaf)
    lo,hi=scaled[0],scaled[2];return all(lo[0]<=p[0]<=hi[0] and lo[1]<=p[1]<=hi[1] for p in leaf)
def insert(forest,kind,source,n,param):
    if n<1 or n>4096 or n&(n-1):raise ValueError('invalid leaf level')
    node=forest[source];current=((0,0),(1,0),(0,1)) if kind=='triangle' else ((0,0),(1,0),(1,1),(0,1));level=1
    while level<n:
        if -1 in node:raise ValueError('overlapping ancestor leaf')
        next_level=level*2;pieces=children(kind,current);matches=[i for i,p in enumerate(pieces) if contains(kind,p,param,n//next_level)]
        if len(matches)!=1:raise ValueError('leaf does not belong to exactly one child')
        which=matches[0];node=node.setdefault(which,{});current=pieces[which];level=next_level
    if sorted(current)!=sorted(param) or node:raise ValueError('duplicate or overlapping leaf')
    node[-1]=True

def complete(forest):
    visited=0;stack=list(forest)
    while stack:
        node=stack.pop();visited+=1
        if visited>2*LIMIT+100_000:raise ValueError('tree audit limit')
        if -1 in node:
            if len(node)!=1:raise ValueError('leaf has descendants')
        else:
            if set(node)!={0,1,2,3}:raise ValueError('coverage gap')
            stack.extend(node.values())
    return visited

def test_tree_refusals():
    for kind in ('triangle','quad'):
        root=((0,0),(1,0),(0,1)) if kind=='triangle' else ((0,0),(1,0),(1,1),(0,1))
        pieces=children(kind,root);forest=[{}]
        for piece in pieces:insert(forest,kind,0,2,piece)
        complete(forest)
        try:insert(forest,kind,0,2,pieces[0])
        except ValueError:pass
        else:raise ValueError('duplicate leaf accepted')
        missing=[{}]
        for piece in pieces[:3]:insert(missing,kind,0,2,piece)
        try:complete(missing)
        except ValueError:pass
        else:raise ValueError('missing child accepted')
        overlapping=[{}];insert(overlapping,kind,0,1,root)
        try:insert(overlapping,kind,0,2,pieces[0])
        except ValueError:pass
        else:raise ValueError('overlapping ancestor accepted')
test_tree_refusals()

def audit(kind,key):
    item=record[key];leaf=OUT/item['leaf_file']
    if sha(leaf)!=item['leaf_file_sha256']:raise ValueError('leaf file digest mismatch')
    sources=ti if kind=='triangle' else qi;targets=qi if kind=='triangle' else ti;forest=[{} for _ in sources];maximum=-1;count=0
    with gzip.open(leaf,'rt',encoding='utf-8') as f:
        for line in f:
            count+=1
            if count>LIMIT or len(line)>2048:raise ValueError('leaf input limit')
            source,n,params,w=json.loads(line);params=tuple(tuple(p) for p in params);element,u,v,wn=w
            if not (isinstance(source,int) and 0<=source<len(sources) and isinstance(element,int) and 0<=element<len(targets)):raise ValueError('element index invalid')
            insert(forest,kind,source,n,params)
            target=quadval(targets[element],u,v,wn) if kind=='triangle' else trival(targets[element],u,v,wn)
            control=[trival(sources[source],i,j,n) if kind=='triangle' else quadval(sources[source],i,j,n) for i,j in params]
            maximum=max(maximum,max(sum((x-y)**2 for x,y in zip(p,target)) for p in control))
    if count!=item['leaf_patches'] or maximum!=int(item['maximum_squared_numerator']) or scale*scale!=int(item['squared_denominator']):raise ValueError('leaf count or exact maximum mismatch')
    nodes=complete(forest)
    return {'leaf_count':count,'source_elements':len(sources),'tree_nodes':nodes,'exact_maximum_matches':True,'complete_four_child_subdivision':True,'leaf_file_sha256':sha(leaf)}
result={'trial_receipt_sha256':sha(RECEIPT),'script_sha256':sha(Path(__file__)),'capture_to_mesh':audit('triangle','capture_to_mesh'),'mesh_to_capture':audit('quad','mesh_to_capture'),'synthetic_tree_refusals_passed':True,'qualification':'research_only_unqualified','limitations':['audit shares source readers and exact coordinate conversion with trial','tree and bound verifier remains software requiring independent review','captured tessellation is not exact CAD','does not establish accepted tolerances, mesh injectivity or physical calibration']}
(OUT/'projected-surface-leaf-coverage-audit.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
