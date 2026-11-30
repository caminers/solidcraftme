#!/usr/bin/env python3
"""Exact dyadic vertex-witness upper bounds for captured and Hex8 surfaces."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import numpy as np
from scipy.spatial import cKDTree
from collections import defaultdict

ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks'
SURFACE=BASE/'spatial-surface-pair-bracket-hashchecked-20261027/surface.json'
PROVENANCE=BASE/'spatial-surface-pair-bracket-hashchecked-20261027/receipt.json'
CAPTURE=BASE/'service-surface-pairs-20261027/bracket-surface.3mf'
MESH=BASE/'bracket-chord-expanded-trial-fixed-20261027/mesh.json'
TRIAL=BASE/'bracket-chord-expanded-trial-fixed-20261027/receipt.json'
FACES=((0,3,2,1),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7))

def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def midpoint(a,b):return tuple((x+y)//2 for x,y in zip(a,b))
def mean_float(points,scale):return [sum(p[k] for p in points)/(len(points)*scale) for k in range(3)]
def ceil_root(n):
    r=math.isqrt(n);return r if r*r==n else r+1

def point_bound(points,witness):
    return ceil_root(max(sum((p[k]-witness[k])**2 for k in range(3)) for p in points))

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--output',type=Path,required=True);parser.add_argument('--proof',type=Path,required=True);args=parser.parse_args()
    if args.output.exists() or args.proof.exists():raise ValueError('OUTPUT_EXISTS')
    provenance=json.dumps(json.loads(PROVENANCE.read_bytes()));trial=json.loads(TRIAL.read_bytes())
    if sha(CAPTURE) not in provenance or sha(SURFACE) not in provenance or sha(MESH)!=trial['mesh_sha256']:raise ValueError('INPUT_IDENTITY')
    surface=json.loads(SURFACE.read_bytes());mesh=json.loads(MESH.read_bytes());source_nodes=surface['points_m'];mesh_nodes=mesh['nodes_m'];triangles=[t['vertices'] for t in surface['triangles']];cells=mesh['cells']
    if not source_nodes or not mesh_nodes or any(not math.isfinite(float(x)) for p in source_nodes+mesh_nodes for x in p):raise ValueError('NONFINITE_COORDINATE')
    # All input numbers are interpreted as parsed binary64; scaling by four extra
    # dyadic bits makes every half-grid bilinear interpolation an exact integer.
    ratios=[[[float(x).as_integer_ratio() for x in p] for p in group] for group in (source_nodes,mesh_nodes)]
    max_den=max(d for group in ratios for p in group for _,d in p);scale=max_den*16
    to_int=lambda group:[tuple(n*(scale//d) for n,d in p) for p in group]
    source,mesh_points=map(to_int,ratios)
    owners=defaultdict(list)
    for cell in cells:
        for order in FACES:
            face=tuple(cell[k] for k in order);owners[tuple(sorted(face))].append(face)
    if any(len(v)>2 for v in owners.values()):raise ValueError('NONMANIFOLD_FACE')
    faces=[v[0] for v in owners.values() if len(v)==1]
    mesh_witnesses=[];patches=[]
    for face in faces:
        q=[mesh_points[i] for i in face];grid={}
        for i in range(3):
            for j in range(3):
                weights=((2-i)*(2-j),i*(2-j),i*j,(2-i)*j)
                numer=[sum(weights[k]*q[k][axis] for k in range(4)) for axis in range(3)]
                if any(x%4 for x in numer):raise ValueError('NON_DYADIC_INTERPOLATION')
                grid[i,j]=tuple(x//4 for x in numer);mesh_witnesses.append(grid[i,j])
        for i in range(2):
            for j in range(2):patches.append((grid[i,j],grid[i+1,j],grid[i+1,j+1],grid[i,j+1]))
    if not faces or not triangles:raise ValueError('EMPTY_SURFACE')
    # Dyadic subdivision yields four complete child triangles per source triangle.
    leaves=[]
    for tri in triangles:
        if len(tri)!=3 or min(tri)<0 or max(tri)>=len(source) or len(set(tri))!=3:raise ValueError('TRIANGLE_INVALID')
        x,y,z=(source[i] for i in tri);xy,yz,zx=midpoint(x,y),midpoint(y,z),midpoint(z,x)
        leaves.extend(((x,xy,zx),(xy,y,yz),(zx,yz,z),(xy,yz,zx)))
    # A float nearest-neighbor query selects a witness only. No optimality of that
    # choice is needed: exact distances to the selected on-surface point bound
    # every point in a triangle or bilinear patch by convexity.
    mesh_tree=cKDTree(np.asarray([[x/scale for x in q] for q in mesh_witnesses]))
    source_tree=cKDTree(np.asarray([[x/scale for x in q] for q in source]))
    leaf_centers=np.asarray([mean_float(q,scale) for q in leaves]);patch_centers=np.asarray([mean_float(q,scale) for q in patches])
    _,leaf_w=mesh_tree.query(leaf_centers);_,patch_w=source_tree.query(patch_centers)
    leaf_bounds=[point_bound(q,mesh_witnesses[int(i)]) for q,i in zip(leaves,leaf_w,strict=True)]
    patch_bounds=[point_bound(q,source[int(i)]) for q,i in zip(patches,patch_w,strict=True)]
    ia=max(range(len(leaf_bounds)),key=leaf_bounds.__getitem__);ib=max(range(len(patch_bounds)),key=patch_bounds.__getitem__)
    # An exact integer test verifies every saved upper numerator against all
    # patch control points; no square-root floating rounding is involved.
    for group,indices,witnesses,bounds in ((leaves,leaf_w,mesh_witnesses,leaf_bounds),(patches,patch_w,source,patch_bounds)):
        for patch,i,bound in zip(group,indices,bounds,strict=True):
            witness=witnesses[int(i)]
            if any(sum((p[k]-witness[k])**2 for k in range(3))>bound*bound for p in patch):raise ValueError('BOUND_CHECK_FAILED')
    with args.proof.open('xb') as f:np.savez_compressed(f, leaf_witnesses=np.asarray(leaf_w,dtype='<u4'), patch_witnesses=np.asarray(patch_w,dtype='<u4'))
    report={'proof_sha256':sha(args.proof),'status':'exact_dyadic_witness_upper_bounds_not_cad_qualification','scale_denominator_per_m':str(scale),
            'capture_to_mesh':{'leaves':len(leaves),'upper_numerator':str(leaf_bounds[ia]),'upper_mm':1000*leaf_bounds[ia]/scale,'worst_leaf':ia},
            'mesh_to_capture':{'patches':len(patches),'upper_numerator':str(patch_bounds[ib]),'upper_mm':1000*patch_bounds[ib]/scale,'worst_patch':ib},
            'source_triangles':len(triangles),'exterior_bilinear_faces':len(faces),'mesh_surface_witnesses':len(mesh_witnesses),'source_vertex_witnesses':len(source),
            'method':'exact integer max control-point distance to an on-surface witness; all triangle leaves and bilinear subpatches covered',
            'source_sha256':sha(SURFACE),'captured_3mf_sha256':sha(CAPTURE),'mesh_sha256':sha(MESH),'trial_receipt_sha256':sha(TRIAL),'script_sha256':sha(Path(__file__)),
            'limitations':['bounds refer to parsed binary64 tessellation and bilinear mesh, not exact native CAD','nearest-neighbor float search chooses a witness but does not need to find the nearest','this implementation and domain subdivision require independent audit','bounds are sufficient and may be loose','no engineering tolerance, global injectivity or physical validation']}
    with args.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps({k:report[k] for k in ('status','capture_to_mesh','mesh_to_capture')},indent=2))

if __name__=='__main__':main()
