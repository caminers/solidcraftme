#!/usr/bin/env python3
"""Adaptive exact witness bounds on retained triangulated and bilinear surfaces."""
import argparse
import hashlib
import importlib.util
import json
import math
from pathlib import Path
import numpy as np
from scipy.spatial import cKDTree

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('prior_bound', HERE / 'bound-chord-bracket-surface-witnesses.py')
base = importlib.util.module_from_spec(spec)
spec.loader.exec_module(base)

def mid(a,b):
    s = tuple(x+y for x,y in zip(a,b,strict=True))
    if any(x % 2 for x in s): raise ValueError('INSUFFICIENT_DYADIC_SCALE')
    return tuple(x//2 for x in s)

def sq(a,b): return sum((x-y)**2 for x,y in zip(a,b,strict=True))

def triangles(q, scale, depth=0):
    pairs=((0,1),(1,2),(2,0))
    k=max(range(3), key=lambda k:sq(q[pairs[k][0]],q[pairs[k][1]]))
    a,b=pairs[k]; c=3-a-b
    if 1000000*sq(q[a],q[b]) <= scale*scale:
        yield q; return
    if depth >= 24: raise ValueError('TRIANGLE_DEPTH')
    m=mid(q[a],q[b])
    yield from triangles((q[a],m,q[c]),scale,depth+1)
    yield from triangles((m,q[b],q[c]),scale,depth+1)

def patches(q, scale, depth=0):
    if all(1000000*sq(q[i],q[j]) <= scale*scale for i in range(4) for j in range(i)):
        yield q; return
    if depth >= 12: raise ValueError('PATCH_DEPTH')
    a,b,c,d=q; ab,bc,cd,da=mid(a,b),mid(b,c),mid(c,d),mid(d,a); center=mid(ab,cd)
    for child in ((a,ab,center,da),(ab,b,bc,center),(center,bc,c,cd),(da,center,cd,d)):
        yield from patches(child,scale,depth+1)

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--proof',type=Path,required=True);args=p.parse_args()
    if args.output.exists() or args.proof.exists(): raise ValueError('OUTPUT_EXISTS')
    provenance=json.dumps(json.loads(base.PROVENANCE.read_bytes()));trial=json.loads(base.TRIAL.read_bytes())
    if base.sha(base.CAPTURE) not in provenance or base.sha(base.SURFACE) not in provenance or base.sha(base.MESH)!=trial['mesh_sha256']:raise ValueError('INPUT_IDENTITY')
    surface=json.loads(base.SURFACE.read_bytes());mesh=json.loads(base.MESH.read_bytes())
    groups=(surface['points_m'],mesh['nodes_m'])
    ratios=[[[float(x).as_integer_ratio() for x in p] for p in group] for group in groups]
    scale=max(d for group in ratios for p in group for _,d in p)*2**32
    source,nodes=([tuple(n*(scale//d) for n,d in p) for p in group] for group in ratios)
    owners=base.defaultdict(list)
    for cell in mesh['cells']:
        for face in base.FACES:
            f=tuple(cell[i] for i in face);owners[tuple(sorted(f))].append(f)
    if any(len(v)>2 for v in owners.values()): raise ValueError('NONMANIFOLD')
    faces=[v[0] for v in owners.values() if len(v)==1]
    tris=[]
    for tri in surface['triangles']:
        ids=tri['vertices']
        if len(ids)!=3 or len(set(ids))!=3 or any(i<0 or i>=len(source) for i in ids): raise ValueError('INVALID_TRIANGLE')
        tris.extend(triangles(tuple(source[i] for i in ids),scale))
    quads=[]
    for face in faces:quads.extend(patches(tuple(nodes[i] for i in face),scale))
    # Leaf vertices are exact points on their respective original surfaces.
    source_w=[p for q in tris for p in q];mesh_w=[p for q in quads for p in q]
    def choose(items, witnesses):
        tree=cKDTree(np.asarray([[x/scale for x in p] for p in witnesses]))
        centers=np.asarray([base.mean_float(q,scale) for q in items])
        _,indices=tree.query(centers)
        bounds=[base.point_bound(q,witnesses[int(i)]) for q,i in zip(items,indices,strict=True)]
        worst=max(range(len(bounds)),key=bounds.__getitem__)
        return np.asarray(indices,dtype='<u4'),bounds[worst],worst
    leaf_w,a,ia=choose(tris,mesh_w);patch_w,b,ib=choose(quads,source_w)
    with args.proof.open('xb') as f:np.savez_compressed(f,leaf_witnesses=leaf_w,patch_witnesses=patch_w)
    report={'status':'adaptive_exact_dyadic_witness_upper_bounds_not_cad_qualification','scale_denominator_per_m':str(scale),'max_leaf_diameter_mm':1,
        'capture_to_mesh':{'leaves':len(tris),'upper_numerator':str(a),'upper_mm':1000*a/scale,'worst_leaf':ia},
        'mesh_to_capture':{'patches':len(quads),'upper_numerator':str(b),'upper_mm':1000*b/scale,'worst_patch':ib},
        'source_triangles':len(surface['triangles']),'exterior_bilinear_faces':len(faces),'mesh_surface_witnesses':len(mesh_w),'source_surface_witnesses':len(source_w),
        'source_sha256':base.sha(base.SURFACE),'mesh_sha256':base.sha(base.MESH),'captured_3mf_sha256':base.sha(base.CAPTURE),'proof_sha256':base.sha(args.proof),'script_sha256':base.sha(Path(__file__)),
        'limitations':['binary64 tessellation and bilinear mesh only, not native CAD','witnesses need not be nearest','subdivision, face extraction and bound require independent audit','no geometry acceptance tolerance or injectivity proof']}
    with args.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps({k:report[k] for k in ('capture_to_mesh','mesh_to_capture')},indent=2))
if __name__=='__main__':main()
