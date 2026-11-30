#!/usr/bin/env python3
"""Find fixed-edge upper bounds on normalized Hex8 corner Jacobians."""
import contextlib,hashlib,io,itertools,json,runpy
from collections import Counter
from pathlib import Path
import numpy as np
from scipy.spatial import cKDTree
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
CASE=OUT/'native-six-projected-blend-2x-half-case.json';PROBE=OUT/'blend-projection-half-probe.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    ref=runpy.run_path(str(ROOT/'scripts/refine_hex_uniform.py'))
    quality=runpy.run_path(str(ROOT/'scripts/check-refined-hex-jacobians.py'))
case=json.loads(CASE.read_bytes());probe=json.loads(PROBE.read_bytes())
if sha(CASE)!=probe['candidate_case_sha256']:raise ValueError('case identity')
nodes=np.asarray(case['mesh']['nodes_m'])*1000;cells=np.asarray(case['mesh']['cells'],dtype=np.int64)
faces=Counter(tuple(sorted(cell[i] for i in f)) for cell in cells for f in ref['FACES'])
if any(v not in (1,2) for v in faces.values()):raise ValueError('nonmanifold incidence')
exterior={int(n) for f,count in faces.items() if count==1 for n in f}
mask=np.zeros(len(nodes),dtype=bool);mask[list(exterior)]=True
corners=ref['CORNERS'];near={i:[j for j,b in enumerate(corners) if sum(x!=y for x,y in zip(a,b))==1] for i,a in enumerate(corners)}
def sine(a,b):
    den=np.linalg.norm(a)*np.linalg.norm(b)
    if den<=0:raise ValueError('zero edge')
    return float(np.linalg.norm(np.cross(a,b))/den)
if abs(sine(np.array([1.,0,0]),np.array([0.,1,0]))-1)>1e-12 or abs(sine(np.array([1.,0,0]),np.array([1.,1,0]))-2**-.5)>1e-12:raise ValueError('angle fixture')
rows=[];violation=0;eligible=0;minimum=1.;minimum_info=None
for corner,adj in near.items():
    selected=np.flatnonzero(mask[cells[:,corner]])
    for a,b in itertools.combinations(adj,2):
        indexes=selected[mask[cells[selected,a]]&mask[cells[selected,b]]]
        if not len(indexes):continue
        u=nodes[cells[indexes,a]]-nodes[cells[indexes,corner]];v=nodes[cells[indexes,b]]-nodes[cells[indexes,corner]]
        den=np.linalg.norm(u,axis=1)*np.linalg.norm(v,axis=1)
        if np.any(den<=0):raise ValueError('zero edge')
        bounds=np.linalg.norm(np.cross(u,v),axis=1)/den
        at=tuple(-1. if x==0 else 1. for x in corners[corner])
        actual=quality['jacobians'](nodes[cells[indexes]],at)[1]
        violation+=int((np.abs(actual)>bounds+1e-12).sum());eligible+=len(indexes)
        k=int(np.argmin(bounds))
        if bounds[k]<minimum:
            minimum=float(bounds[k]);ci=int(indexes[k]);minimum_info={'cell':ci,'corner':corner,'corner_node':int(cells[ci,corner]),'fixed_neighbor_nodes':[int(cells[ci,a]),int(cells[ci,b])], 'corner_position_mm':nodes[cells[ci,corner]].tolist(),'upper_bound':minimum,'actual_normalized_jacobian':float(actual[k])}
        for pos in np.flatnonzero(bounds<.5-1e-12):
            rows.append((int(indexes[pos]),corner,float(bounds[pos]),float(actual[pos]),int(cells[indexes[pos],corner]),int(cells[indexes[pos],a]),int(cells[indexes[pos],b])))
if violation:raise ValueError('corner bound violated')
fixed_nodes=sorted({x['node'] for x in case['constraints']});loaded_nodes=sorted({x['node'] for x in case['forces']})
positions=np.asarray([nodes[cells[r[0],r[1]]] for r in rows])
if not len(positions) or not fixed_nodes or not loaded_nodes:raise ValueError('missing diagnostic locations')
nearest_support=cKDTree(nodes[fixed_nodes]).query(positions)[0]
nearest_load=cKDTree(nodes[loaded_nodes]).query(positions)[0]
fixed_set=set(fixed_nodes);load_set=set(loaded_nodes);locked=fixed_set|load_set
def classified(group):
    selected=[r for r in rows if {r[4],r[5],r[6]}<=group]
    return {'bounds':len(selected),'distinct_cells':len({r[0] for r in selected}),
            'minimum_bound':min((r[2] for r in selected),default=None)}
worst_cell=80785
result={'case_sha256':sha(CASE),'projection_receipt_sha256':sha(PROBE),'script_sha256':sha(Path(__file__)),
        'eligible_fixed_edge_pairs':eligible,'bound_violations':violation,'corner_upper_bounds_below_0_5':len(rows),
        'cells_with_corner_bound_below_0_5':len({r[0] for r in rows}),
        'worst_recorded_cell_has_bound_below_0_5':any(r[0]==worst_cell for r in rows),
        'min_corner_distance_to_support_nodes_mm':float(nearest_support.min()),
        'min_corner_distance_to_loaded_nodes_mm':float(nearest_load.min()),
        'minimum_bound':minimum_info,'angle_fixtures_passed':True,
        'all_three_support_nodes':classified(fixed_set),'all_three_loaded_nodes':classified(load_set),
        'all_three_support_or_loaded_nodes':classified(locked),
        'qualification':'research_only_unqualified',
        'limitations':['bound applies only while the three identified exterior nodes stay fixed',
                       'floating arithmetic does not constitute an interval certificate',
                       '0.5 is a diagnostic rather than a qualified region of interest',
                       'does not establish CAD fidelity or physical calibration']}
(OUT/'fixed-boundary-quality-limit.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
