#!/usr/bin/env python3
"""Adaptive triangle subdivision and on-target patch witnesses; non-certified floats."""
import contextlib, hashlib, io, json, runpy
from pathlib import Path
import numpy as np
from scipy.spatial import cKDTree
ROOT=Path(__file__).resolve().parents[1]; OUT=ROOT/'outputs/stage2-benchmarks'
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()): base=runpy.run_path(str(ROOT/'scripts/estimate-surface-patch-upper.py'))
triangles=base['triangles'];quads=base['quads'];trisplit=base['trisplit'];quadsplit=base['quadsplit']
length=np.max(np.linalg.norm(triangles[:,[1,2,0]]-triangles[:,[0,1,2]],axis=2),axis=1)
steps=np.maximum(1,np.ceil(length/2).astype(int))
if np.any(steps>64):raise ValueError('subdivision cap exceeded')
count=int(np.sum(steps.astype(np.int64)**2))
if count>3_000_000:raise ValueError('patch cap exceeded')
triangle_patches=np.concatenate([trisplit(triangles[steps==n],int(n)) for n in np.unique(steps)])
if len(triangle_patches)!=count:raise ValueError('subpatch count mismatch')
quad_patches=quadsplit(quads,4)
triangle_witnesses=triangle_patches.reshape(-1,3)
quad_witnesses=quad_patches.reshape(-1,3)
def measure(patches,targets):
    tree=cKDTree(targets); maxvalue=-1.;maxpatch=None;witness=None;checks=0
    for start in range(0,len(patches),100_000):
        block=patches[start:start+100_000];centers=block.mean(axis=1);_,ids=tree.query(centers,workers=1)
        bound=np.linalg.norm(block-targets[ids,None,:],axis=2).max(axis=1)
        if not np.isfinite(bound).all():raise ValueError('nonfinite')
        j=int(np.argmax(bound))
        if float(bound[j])>maxvalue:maxvalue=float(bound[j]);maxpatch=start+j;witness=targets[ids[j]].tolist()
        if checks<8:
            for i in range(min(8-checks,len(block))):
                got=np.linalg.norm(centers[i]-targets[ids[i]]);brute=np.linalg.norm(targets-centers[i],axis=1).min()
                if abs(got-brute)>1e-9:raise ValueError('query mismatch')
                checks+=1
    return {'patches':len(patches),'witness_points':len(targets),'maximum_upper_estimate_mm':maxvalue,'max_patch_index':maxpatch,'witness_mm':witness,'control_points_mm':patches[maxpatch].tolist(),'witness_query_brute_checks':checks}
a=measure(triangle_patches,quad_witnesses);b=measure(quad_patches,triangle_witnesses)
previous=base['result']
if a['maximum_upper_estimate_mm']>previous['capture_to_bilinear_mesh']['maximum_upper_estimate_mm']+1e-8 or b['maximum_upper_estimate_mm']>previous['bilinear_mesh_to_capture']['maximum_upper_estimate_mm']+1e-8:raise ValueError('regressed prior coarse witness estimate')
report={'source_sha256':sha(base['SOURCE']),'mesh_model_sha256':sha(base['mesh']['model']),'script_sha256':sha(Path(__file__)),'base_script_sha256':sha(ROOT/'scripts/estimate-surface-patch-upper.py'),'source_triangles':len(triangles),'mesh_bilinear_quads':len(quads),'max_triangle_subdivisions':int(steps.max()),'triangle_patch_cap':3_000_000,'quad_subdivisions':4,'capture_to_bilinear_mesh':a,'bilinear_mesh_to_capture':b,'qualification':'research_only_unqualified','limitations':['ordinary floating-point witness upper estimates, not rigorous directed-rounding certificates','captured triangulation is not exact CAD','not an engineering tolerance or CAD correspondence, injectivity, or physical calibration qualification']}
if __name__ == "__main__":
    (OUT/'whole-surface-adaptive-witness-estimate.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
