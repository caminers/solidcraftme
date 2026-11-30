#!/usr/bin/env python3
"""Exact sufficient convex-hull separation on the chord-adjusted bracket mesh."""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import numpy as np
from rtree import index

ROOT=Path(__file__).resolve().parents[1]
MESH=ROOT/'outputs/stage2-benchmarks/bracket-chord-expanded-trial-fixed-20261027/mesh.json'
TRIAL=ROOT/'outputs/stage2-benchmarks/bracket-chord-expanded-trial-fixed-20261027/receipt.json'
HELPER=ROOT/'scripts/check-nonshared-hex-hulls.py'
CAP=500_000

def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--output',type=Path,required=True);args=parser.parse_args()
    if args.output.exists():raise ValueError('OUTPUT_EXISTS')
    receipt=json.loads(TRIAL.read_bytes())
    if sha(MESH)!=receipt['mesh_sha256']:raise ValueError('MESH_IDENTITY')
    mesh=json.loads(MESH.read_bytes());nodes=mesh['nodes_m'];cells=mesh['cells'];points=np.asarray(nodes,dtype=np.float64)
    if points.ndim!=2 or points.shape[1]!=3 or not np.isfinite(points).all() or any(len(c)!=8 or len(set(c))!=8 or min(c)<0 or max(c)>=len(nodes) for c in cells):raise ValueError('MESH_INVALID')
    spec=importlib.util.spec_from_file_location('hull_helper',HELPER);helper=importlib.util.module_from_spec(spec);spec.loader.exec_module(helper)
    unit=((0,0,0),(2,0,0),(2,2,0),(0,2,0),(0,0,2),(2,0,2),(2,2,2),(0,2,2));shift=lambda x:tuple((a+x,b,c) for a,b,c in unit)
    if not helper.separated(unit,shift(3)) or helper.separated(unit,unit) or helper.separated(unit,shift(2)):raise ValueError('CONTROL_FAILED')
    ratios=[[float(x).as_integer_ratio() for x in p] for p in nodes];den=max(d for point in ratios for _,d in point)
    exact=[tuple(n*(den//d) for n,d in point) for point in ratios]
    cells_np=np.asarray(cells,dtype=np.int64);vertices=points[cells_np];lo=vertices.min(axis=1);hi=vertices.max(axis=1)
    prop=index.Property();prop.dimension=3;tree=index.Index(((i,tuple(np.r_[lo[i],hi[i]]),None) for i in range(len(cells))),properties=prop)
    shared=nonshared=resolved=0;unresolved=[]
    for i in range(len(cells)):
        direct=set(np.flatnonzero(np.all(lo<=hi[i],axis=1)&np.all(hi>=lo[i],axis=1)).tolist())
        indexed=set(tree.intersection(tuple(np.r_[lo[i],hi[i]])))
        if direct!=indexed:raise ValueError(f'INDEX_MISMATCH_{i}')
        for j in indexed:
            if j<=i:continue
            if set(cells[i])&set(cells[j]):shared+=1;continue
            nonshared+=1
            if nonshared>CAP:raise ValueError('PAIR_LIMIT')
            left=tuple(exact[k] for k in cells[i]);right=tuple(exact[k] for k in cells[j])
            if helper.separated(left,right):resolved+=1
            elif len(unresolved)<50:unresolved.append([i,int(j)])
    report={'status':'completed_nonadmitting_screen','nodes':len(nodes),'cells':len(cells),'shared_index_pairs_skipped':shared,
            'nonshared_aabb_pairs':nonshared,'strict_hull_separation_certified':resolved,'unresolved_pairs':nonshared-resolved,
            'first_unresolved':unresolved,'full_direct_aabb_queries_checked':len(cells),'pair_cap':CAP,
            'mesh_sha256':sha(MESH),'trial_receipt_sha256':sha(TRIAL),'helper_sha256':sha(HELPER),'script_sha256':sha(Path(__file__)),
            'qualification':'research_only_unqualified','limitations':['unresolved pairs are not proof of intersection','shared-node contacts and cell injectivity are not checked','broad-phase completeness is cross-checked in floating arithmetic','parsed mesh is not exact CAD and no physical calibration']}
    with args.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps(report,indent=2))

if __name__=='__main__':main()
