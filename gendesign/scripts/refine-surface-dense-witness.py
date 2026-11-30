#!/usr/bin/env python3
"""Denser target witnesses for whole bilinear boundary; not certified."""
import contextlib, hashlib, io, json, runpy
from pathlib import Path
import numpy as np
from scipy.spatial import cKDTree
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()): base=runpy.run_path(str(ROOT/'scripts/estimate-surface-adaptive-witness.py'))
prior=json.loads((OUT/'whole-surface-selective-refinement.json').read_bytes())
if prior['source_sha256']!=sha(base['base']['SOURCE']) or prior['mesh_model_sha256']!=sha(base['base']['mesh']['model']):raise ValueError('identity mismatch')
patches=base['quad_patches']; targets=base['trisplit'](base['triangle_patches'],2).reshape(-1,3)
if len(targets)>5_000_000:raise ValueError('witness cap')
tree=cKDTree(targets);threshold=.75;cap=3_000_000;processed=0;settled_max=0.;rounds=[];checks=0
for depth in range(5):
    processed+=len(patches)
    if processed>cap:raise ValueError('processed patch cap')
    maximum=0.;unsettled=[]
    for start in range(0,len(patches),100_000):
        block=patches[start:start+100_000]; centers=block.mean(axis=1);_,ids=tree.query(centers,workers=1)
        bounds=np.linalg.norm(block-targets[ids,None,:],axis=2).max(axis=1)
        if not np.isfinite(bounds).all():raise ValueError('nonfinite')
        if checks<8:
            for i in range(min(8-checks,len(block))):
                got=np.linalg.norm(centers[i]-targets[ids[i]]);brute=np.linalg.norm(targets-centers[i],axis=1).min()
                if abs(got-brute)>1e-9:raise ValueError('nearest index mismatch')
                checks+=1
        maximum=max(maximum,float(bounds.max(initial=0)));mask=bounds>threshold
        if (~mask).any():settled_max=max(settled_max,float(bounds[~mask].max()))
        if mask.any():unsettled.append(block[mask])
    remain=sum(len(p) for p in unsettled)
    rounds.append({'depth':depth,'patches':len(patches),'maximum_upper_estimate_mm':maximum,'above_exploratory_threshold':remain})
    if not remain or depth==4:break
    patches=base['quadsplit'](np.concatenate(unsettled),2)
final=max(maximum,settled_max)
if final>prior['bilinear_mesh_to_capture']['maximum_upper_estimate_mm']+1e-8:raise ValueError('estimate regressed')
report={'source_sha256':sha(base['base']['SOURCE']),'mesh_model_sha256':sha(base['base']['mesh']['model']),'script_sha256':sha(Path(__file__)),'prior_receipt_sha256':sha(OUT/'whole-surface-selective-refinement.json'),'dependency_script_sha256':{name:sha(ROOT/'scripts'/name) for name in ['estimate-surface-adaptive-witness.py','estimate-surface-patch-upper.py','inspect-native-six-boundary.py','inspect-fieldcraft-volume.py']},'witness_points':len(targets),'nearest_witness_bruteforce_checks':checks,'exploratory_threshold_mm':threshold,'threshold_is_acceptance':False,'processed_patch_cap':cap,'processed_patches':processed,'rounds':rounds,'remaining_above_exploratory_threshold':remain,'maximum_upper_estimate_mm':final,'qualification':'research_only_unqualified','limitations':['ordinary floating point, no directed-rounding certification','captured tessellation differs from exact CAD','no engineering tolerance, boundary correspondence, injectivity, or physical calibration established']}
if __name__ == "__main__":
    (OUT/'whole-surface-dense-witness.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
