#!/usr/bin/env python3
"""Exhaustive floating point localization of the two reported worst patches."""
import contextlib, hashlib, io, json, runpy
from pathlib import Path
import numpy as np
from scipy.optimize import minimize
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';RECEIPT=OUT/'whole-surface-exact-projected-witness.json'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    base=runpy.run_path(str(ROOT/'scripts/estimate-surface-patch-upper.py'));distance=runpy.run_path(str(ROOT/'scripts/compare-whole-captured-surface.py'))
tri=base['triangles'];quads=base['quads'];record=json.loads(RECEIPT.read_bytes())
if record['source_sha256']!=sha(base['SOURCE']) or record['mesh_model_sha256']!=sha(base['mesh']['model']):raise ValueError('source identity mismatch')
facets=np.stack([quads[:,[0,1,2]],quads[:,[0,2,3]]],axis=1).reshape(-1,3,3)
warp=np.linalg.norm(quads[:,0]-quads[:,1]+quads[:,2]-quads[:,3],axis=1)/4
def tri_point(p,u,v):return p[0]+u*(p[1]-p[0])+v*(p[2]-p[0])
def quad_point(p,u,v):return (1-u)*(1-v)*p[0]+u*(1-v)*p[1]+u*v*p[2]+(1-u)*v*p[3]
def optimize(point,q):
    def f(x):
        delta=quad_point(q,*x)-point;return float(delta@delta)
    results=[minimize(f,[u,v],method='L-BFGS-B',bounds=[(0,1),(0,1)],options={'ftol':1e-15,'maxiter':150}) for u in (0,.5,1) for v in (0,.5,1)]
    valid=[x for x in results if x.success and np.isfinite(x.fun)]
    if not valid:raise ValueError('no converged optimization')
    r=min(valid,key=lambda x:x.fun);return float(np.sqrt(max(0,r.fun))),r.x.tolist(),len(valid)
def points(direction):
    item=record[direction]['worst_patch'];src=item['source_element'];n=item['denominator'];uv=np.array(item['parameter_corners'],dtype=float)/n
    fn=tri_point if direction=='capture_to_mesh' else quad_point;p=tri[src] if direction=='capture_to_mesh' else quads[src]
    return [fn(p,*pair) for pair in uv]+[fn(p,*uv.mean(axis=0))]
results={}
for direction in ('capture_to_mesh','mesh_to_capture'):
    out=[]
    for point in points(direction):
        if direction=='mesh_to_capture':
            distances=distance['closest_distances'](point,tri);index=int(np.argmin(distances));out.append({'point_mm':point.tolist(),'exhaustive_captured_triangle_distance_mm':float(distances[index]),'nearest_triangle':index})
        else:
            d=distance['closest_distances'](point,facets).reshape(-1,2).min(axis=1);lower=float(np.maximum(0.,d-warp).min()); candidates=set(np.argsort(d)[:8].tolist());candidates.add(record[direction]['worst_patch']['target_witness']['element']);trial=[]
            for index in sorted(candidates):
                value,param,ok=optimize(point,quads[index]);trial.append((value,index,param,ok))
            value,index,param,ok=min(trial);out.append({'point_mm':point.tolist(),'nearest_faceted_distance_mm':float(d.min()),'nearest_faceted_quad':int(d.argmin()),'faceted_minus_warp_lower_estimate_mm':lower,'best_bilinear_witness_distance_mm':value,'witness_quad':index,'witness_parameters':param,'successful_starts':ok,'candidate_quads':len(candidates)})
    results[direction]=out
report={'source_sha256':sha(base['SOURCE']),'mesh_model_sha256':sha(base['mesh']['model']),'projected_receipt_sha256':sha(RECEIPT),'script_sha256':sha(Path(__file__)),'results':results,'qualification':'research_only_unqualified','limitations':['point samples only; not a whole-surface upper bound','distance calculations and optimization use ordinary floating point without directed rounding','bilinear witness search is restricted to candidate quads, not guaranteed closest','faceted-minus-warp is an estimate subject to numeric and implementation error','captured surface is a tessellation, not exact CAD']}
(OUT/'projected-worst-patch-localization.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
