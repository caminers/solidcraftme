#!/usr/bin/env python3
"""Exact dyadic original-vertex witness bound, not CAD qualification."""
import contextlib,hashlib,io,json,math,runpy
from pathlib import Path
import numpy as np
from scipy.spatial import cKDTree
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    base=runpy.run_path(str(ROOT/'scripts/estimate-surface-patch-upper.py'))
    helper=runpy.run_path(str(ROOT/'scripts/check-all-shared-exact.py'))
triangles=base['triangles'];quads=base['quads'];capture=np.unique(triangles.reshape(-1,3),axis=0);mesh=np.unique(quads.reshape(-1,3),axis=0)
all_coords=np.concatenate([triangles.reshape(-1,3),quads.reshape(-1,3),capture,mesh]); points,den=helper['integer_points'](all_coords.tolist())
ni=len(triangles)*3;nq=len(quads)*4;nc=len(capture)
tri_int=np.asarray(points[:ni],dtype=object).reshape(-1,3,3);quad_int=np.asarray(points[ni:ni+nq],dtype=object).reshape(-1,4,3);cap_int=points[ni+nq:ni+nq+nc];mesh_int=points[ni+nq+nc:]
def upper(patches, exact_patches, targets, exact_targets):
    centers=patches.mean(axis=1);tree=cKDTree(targets);_,idx=tree.query(centers,workers=1)
    best=-1;position=None
    for i,(patch,j) in enumerate(zip(exact_patches,idx,strict=True)):
        witness=exact_targets[int(j)]
        for vertex in patch:
            squared=sum((int(vertex[k])-witness[k])**2 for k in range(3))
            if squared>best:best=squared;position=i
    for i in np.linspace(0,len(patches)-1,8,dtype=int):
        actual=np.linalg.norm(centers[i]-targets[idx[i]]);brute=np.linalg.norm(targets-centers[i],axis=1).min()
        if abs(actual-brute)>1e-9:raise ValueError('nearest index mismatch')
    root=math.isqrt(best);upper=root if root*root==best else root+1
    return {'patches':len(patches),'witness_vertices':len(targets),'maximum_squared_numerator':str(best),'squared_denominator':str(den*den),'upward_distance_numerator':str(upper),'distance_denominator':str(den),'approximate_upward_mm':float(upper/den),'max_patch_index':position,'below_100mm_coarse_diagnostic':best <= (100*den)**2,'witness_index_bruteforce_checks':8}
# A unit right triangle and a target vertex translated by one millimetre.
fixture,fixture_den=helper['integer_points']([[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]])
witness=fixture[3]
assert max(sum((p[k]-witness[k])**2 for k in range(3)) for p in fixture[:3]) == 2*fixture_den**2
report={'source_sha256':sha(base['SOURCE']),'mesh_model_sha256':sha(base['mesh']['model']),'script_sha256':sha(Path(__file__)),'integer_helper_sha256':sha(ROOT/'scripts/check-all-shared-exact.py'),'source_script_sha256':sha(ROOT/'scripts/estimate-surface-patch-upper.py'),'source_triangles':len(triangles),'mesh_quads':len(quads),'grid_denominator_power_of_two':den.bit_length()-1,'coarse_diagnostic_limit_mm':100,'limit_is_acceptance':False,'capture_to_mesh':upper(triangles,tri_int,mesh,mesh_int),'mesh_to_capture':upper(quads,quad_int,capture,cap_int),'exact_integer_fixture_passed':True,'qualification':'research_only_unqualified','limitations':['conservative bounds on parsed binary64 captured triangles and mesh quads only, conditional on implementation','100 mm is a coarse diagnostic, not an engineering tolerance','captured tessellation is not exact CAD; no region correspondence, injectivity or physical material qualification']}
(OUT/'whole-surface-exact-coarse-witness.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
