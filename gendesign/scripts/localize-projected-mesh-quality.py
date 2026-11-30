#!/usr/bin/env python3
"""Compare local and global Hex8 quality for the research projection trial."""
import contextlib,hashlib,io,itertools,json,math,os,runpy
from collections import defaultdict,deque
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
BASE=OUT/os.environ.get('QUALITY_BASE','native-six-nested2-refined-quadrature-case.json');CAND=OUT/os.environ.get('QUALITY_CAND','native-six-projected-blend-2x-half-case.json');PROBE=OUT/os.environ.get('QUALITY_PROBE','blend-projection-half-probe.json')
OUTPUT=OUT/os.environ.get('QUALITY_OUTPUT','blend-projection-quality-localization.json')
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    quality=runpy.run_path(str(ROOT/'scripts/check-refined-hex-jacobians.py'))
    refine=runpy.run_path(str(ROOT/'scripts/refine_hex_uniform.py'))
EDGES=np.asarray([(0,1),(1,2),(2,3),(3,0),(4,5),(5,6),(6,7),(7,4),(0,4),(1,5),(2,6),(3,7)])
def edge_ratio(p):
    lengths=np.linalg.norm(p[:,EDGES[:,0]]-p[:,EDGES[:,1]],axis=2)
    if not np.isfinite(lengths).all() or np.any(lengths<=0):raise ValueError('invalid edge')
    return lengths.max(axis=1)/lengths.min(axis=1)
cube=np.asarray([[[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]]],dtype=float)
if abs(edge_ratio(cube)[0]-1)>1e-12 or abs(edge_ratio(cube*np.array([12,1,1]))[0]-12)>1e-12:raise ValueError('edge fixture failed')
b=json.loads(BASE.read_bytes());c=json.loads(CAND.read_bytes());probe=json.loads(PROBE.read_bytes())
if sha(BASE)!=probe['base_case_sha256'] or sha(CAND)!=probe['candidate_case_sha256'] or b['mesh']['cells']!=c['mesh']['cells']:raise ValueError('identity')
cells=np.asarray(c['mesh']['cells'],dtype=np.int64);p0=np.asarray(b['mesh']['nodes_m'])*1000;p1=np.asarray(c['mesh']['nodes_m'])*1000
moved=np.any(np.asarray(b['mesh']['nodes_m'])!=np.asarray(c['mesh']['nodes_m']),axis=1);changed=np.any(moved[cells],axis=1)
g=1/math.sqrt(3);corners=list(itertools.product((-1.,1.),repeat=3));gauss=list(itertools.product((-g,g),repeat=3));locs=corners+gauss+[(0.,0.,0.)]
def report(points):
    min_norm=np.empty(len(cells));ratios=np.empty(len(cells));volume=0.
    for start in range(0,len(cells),4096):
        pts=points[cells[start:start+4096]];end=start+len(pts)
        min_norm[start:end]=np.min(np.stack([quality['jacobians'](pts,p)[1] for p in locs]),axis=0)
        ratios[start:end]=edge_ratio(pts)
        volume+=sum(float(quality['jacobians'](pts,p)[0].sum()) for p in gauss)
    bad=np.flatnonzero(min_norm<0.5);marked=set(bad.tolist());face_owner={};neighbors=defaultdict(set)
    for i in bad:
        for face in refine['FACES']:
            key=tuple(sorted(int(cells[i,j]) for j in face))
            if key in face_owner:
                other=face_owner[key];neighbors[int(i)].add(other);neighbors[other].add(int(i))
            else:face_owner[key]=int(i)
    components=[]
    while marked:
        seed=marked.pop();queue=deque([seed]);component=[seed]
        while queue:
            for j in neighbors[queue.popleft()]:
                if j in marked:marked.remove(j);queue.append(j);component.append(j)
        components.append(component)
    components.sort(key=len,reverse=True)
    worst=int(np.argmin(min_norm));edgeworst=int(np.argmax(ratios));centroids=points[cells].mean(axis=1)
    largest=components[0] if components else []
    return {'sampled_minimum_normalized_jacobian':float(min_norm[worst]),'worst_jacobian_cell':worst,'worst_jacobian_centroid_mm':centroids[worst].tolist(),
      'cells_below_0_3':int((min_norm<.3).sum()),'cells_below_0_5':len(bad),'changed_cells_below_0_5':int(((min_norm<.5)&changed).sum()),
      'largest_sub_0_5_face_connected_component_cells':len(largest),'sub_0_5_component_count':len(components),
      'largest_component_centroid_bounds_mm':[centroids[largest].min(axis=0).tolist(),centroids[largest].max(axis=0).tolist()] if largest else None,
      'max_edge_ratio':float(ratios[edgeworst]),'worst_edge_cell':edgeworst,'cells_edge_ratio_above_10':int((ratios>10).sum()),
      'changed_cells_edge_ratio_above_10':int(((ratios>10)&changed).sum()),'gauss_integrated_volume_mm3':volume}
a=report(p0);d=report(p1)
result={'baseline_case_sha256':sha(BASE),'candidate_case_sha256':sha(CAND),'projection_receipt_sha256':sha(PROBE),'script_sha256':sha(Path(__file__)),
        'jacobian_script_sha256':sha(ROOT/'scripts/check-refined-hex-jacobians.py'),'changed_cells':int(changed.sum()),'edge_fixtures_passed':True,
        'baseline':a,'candidate':d,'relative_volume_change':(d['gauss_integrated_volume_mm3']-a['gauss_integrated_volume_mm3'])/a['gauss_integrated_volume_mm3'],
        'qualification':'research_only_unqualified','limitations':['sampled Jacobians do not certify element quality throughout',
        'edge ratio is only a length metric','0.5 threshold is diagnostic, not a qualified region of interest',
        'no CAD or physical calibration qualification']}
OUTPUT.write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
