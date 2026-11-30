#!/usr/bin/env python3
"""Compare every R-tree cell-AABB query to direct closed-box enumeration."""
import hashlib,json
from pathlib import Path
import numpy as np
from rtree import index
ROOT=Path(__file__).resolve().parents[1]
CASE=ROOT/'outputs/stage2-benchmarks/native-six-uniform-overlap-case.json'
RECEIPT=ROOT/'outputs/stage2-benchmarks/nonshared-hex-hull-separation.json'
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def main():
    data=json.loads(CASE.read_bytes()); mesh=data['mesh']; nodes=np.asarray(mesh['nodes_m'],dtype=np.float64);cells=np.asarray(mesh['cells'],dtype=np.int64)
    if not np.isfinite(nodes).all() or cells.ndim!=2 or cells.shape[1]!=8 or np.any(cells<0) or np.any(cells>=len(nodes)): raise ValueError('invalid mesh')
    vertices=nodes[cells];lo=vertices.min(axis=1);hi=vertices.max(axis=1)
    p=index.Property();p.dimension=3;tree=index.Index(((i,tuple(np.r_[lo[i],hi[i]]),None) for i in range(len(cells))),properties=p)
    mismatch=[];shared=nonshared=0
    for i in range(len(cells)):
        direct=set(np.flatnonzero(np.all(lo<=hi[i],axis=1)&np.all(hi>=lo[i],axis=1)).tolist())
        actual=set(tree.intersection(tuple(np.r_[lo[i],hi[i]])))
        if direct!=actual:
            if len(mismatch)<20:mismatch.append({'cell':i,'missing':sorted(direct-actual)[:20],'extra':sorted(actual-direct)[:20]})
            continue
        for j in direct:
            if j<=i:continue
            if set(cells[i])&set(cells[j]):shared+=1
            else:nonshared+=1
    original=json.loads(RECEIPT.read_bytes())
    passed=not mismatch and original['mesh_case_sha256']==sha(CASE) and original['shared_index_aabb_pairs_skipped']==shared and original['nonshared_aabb_pairs']==nonshared
    report={'mesh_case_sha256':sha(CASE),'screen_receipt_sha256':sha(RECEIPT),'script_sha256':sha(Path(__file__)),'queries':len(cells),'shared_aabb_pairs':shared,'nonshared_aabb_pairs':nonshared,'mismatch_examples':mismatch,'passed':passed,
            'limitations':['direct enumeration uses the same parsed binary64 coordinates and closed AABB definition','not an independent audit of hull separation arithmetic','no shared-cell or CAD qualification']}
    (ROOT/'outputs/stage2-benchmarks/nonshared-hex-index-audit.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
    if not passed:raise SystemExit(1)
if __name__=='__main__':main()
