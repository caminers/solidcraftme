#!/usr/bin/env python3
"""Selective floating-point patch refinement; research estimates, not certification."""
import contextlib, hashlib, io, json, runpy
from pathlib import Path
import numpy as np
from scipy.spatial import cKDTree
ROOT=Path(__file__).resolve().parents[1]; OUT=ROOT/'outputs/stage2-benchmarks'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()): base=runpy.run_path(str(ROOT/'scripts/estimate-surface-adaptive-witness.py'))
threshold=.75; maximum_rounds=4; cap=3_000_000
def refine(initial, targets, split):
    tree=cKDTree(targets); patches=initial; processed=0; settled_max=0.; rounds=[]; remaining=0; final_max=0.
    for depth in range(maximum_rounds+1):
        processed+=len(patches)
        if processed>cap:raise ValueError('patch processing cap exceeded')
        maximum=0.;unsettled=[];settled=0
        for start in range(0,len(patches),100_000):
            block=patches[start:start+100_000]; _,ids=tree.query(block.mean(axis=1),workers=1)
            values=np.linalg.norm(block-targets[ids,None,:],axis=2).max(axis=1)
            if not np.isfinite(values).all():raise ValueError('nonfinite')
            maximum=max(maximum,float(values.max(initial=0)))
            mask=values>threshold;settled+=int((~mask).sum())
            if (~mask).any():settled_max=max(settled_max,float(values[~mask].max()))
            if mask.any():unsettled.append(block[mask])
        remaining=sum(len(p) for p in unsettled)
        rounds.append({'depth':depth,'patches':len(patches),'above_exploratory_threshold':remaining,'maximum_upper_estimate_mm':maximum})
        if depth==maximum_rounds or not remaining:
            final_max=max(settled_max,maximum);break
        patches=split(np.concatenate(unsettled),2)
    return {'processed_patches':processed,'rounds':rounds,'remaining_above_exploratory_threshold':remaining,'maximum_upper_estimate_mm':final_max}
a=refine(base['triangle_patches'],base['quad_witnesses'],base['trisplit'])
b=refine(base['quad_patches'],base['triangle_witnesses'],base['quadsplit'])
if a['maximum_upper_estimate_mm']>base['a']['maximum_upper_estimate_mm']+1e-8 or b['maximum_upper_estimate_mm']>base['b']['maximum_upper_estimate_mm']+1e-8: raise ValueError('refinement estimate regressed')
report={'source_sha256':sha(base['base']['SOURCE']),'mesh_model_sha256':sha(base['base']['mesh']['model']),'script_sha256':sha(Path(__file__)),'adaptive_source_sha256':sha(ROOT/'scripts/estimate-surface-adaptive-witness.py'),'exploratory_threshold_mm':threshold,'threshold_is_acceptance':False,'maximum_refinement_rounds':maximum_rounds,'processed_patch_cap_per_direction':cap,'capture_to_bilinear_mesh':a,'bilinear_mesh_to_capture':b,'qualification':'research_only_unqualified','limitations':['not a directed-rounding certificate','target surface is a captured tessellation, not exact CAD','no engineering threshold, boundary correspondence, injectivity or physical calibration qualified']}
if __name__ == "__main__":
    (OUT/'whole-surface-selective-refinement.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
