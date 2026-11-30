#!/usr/bin/env python3
"""Sample bidirectional distance between captured triangles and faceted Hex8 exterior."""
import contextlib
import hashlib
import io
import json
import platform
import runpy
import zipfile
import xml.etree.ElementTree as ET
from pathlib import Path

import numpy as np
import rtree
import scipy
from rtree import index
from scipy.spatial import cKDTree

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / 'outputs/stage2-benchmarks'
SOURCE = OUT / 'host-tight-welded.3mf'

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def triangle_area(t):
    return np.linalg.norm(np.cross(t[:, 1] - t[:, 0], t[:, 2] - t[:, 0]), axis=1) / 2

def closest_distances(point, triangles):
    """Distance to each triangle: perpendicular interior projection or closest edge."""
    a, b, c = triangles[:, 0], triangles[:, 1], triangles[:, 2]
    ab, ac, ap = b-a, c-a, point-a
    aa = np.einsum('ij,ij->i', ab, ab)
    bb = np.einsum('ij,ij->i', ab, ac)
    cc = np.einsum('ij,ij->i', ac, ac)
    pa = np.einsum('ij,ij->i', ap, ab)
    pc = np.einsum('ij,ij->i', ap, ac)
    den = aa*cc-bb*bb
    if np.any(den <= 0) or not np.isfinite(den).all():
        raise ValueError('degenerate triangle')
    u, v = (pa*cc-pc*bb)/den, (pc*aa-pa*bb)/den
    projected = a + u[:, None]*ab + v[:, None]*ac
    d2 = np.einsum('ij,ij->i', projected-point, projected-point)
    d2[(u < 0) | (v < 0) | (u+v > 1)] = np.inf
    for x, y in ((a,b), (b,c), (c,a)):
        direction = y-x
        scale = np.clip(np.einsum('ij,ij->i', point-x, direction) / np.einsum('ij,ij->i', direction, direction), 0, 1)
        delta = x + scale[:, None]*direction - point
        d2 = np.minimum(d2, np.einsum('ij,ij->i', delta, delta))
    return np.sqrt(np.maximum(d2, 0))

def samples(tris, seed):
    rng = np.random.default_rng(seed)
    areas = triangle_area(tris)
    if np.any(areas <= 0) or not np.isfinite(areas).all():
        raise ValueError('degenerate surface triangle')
    chosen = rng.choice(len(tris), size=5000, p=areas/areas.sum())
    uv = rng.random((5000,2))
    flip = uv.sum(axis=1)>1
    uv[flip] = 1-uv[flip]
    t = tris[chosen]
    interior = t[:,0] + uv[:,0,None]*(t[:,1]-t[:,0]) + uv[:,1,None]*(t[:,2]-t[:,0])
    vertices = np.unique(tris.reshape(-1,3), axis=0)
    vertex_idx = rng.choice(len(vertices), size=min(1000,len(vertices)), replace=False)
    return np.concatenate((interior, vertices[vertex_idx])), float(areas.sum())

def measure(points, target):
    # Nearest target vertex supplies an upper bound; a closest triangle must
    # have an AABB intersecting the axis-aligned box of that radius.
    tree = cKDTree(np.unique(target.reshape(-1,3), axis=0))
    properties = index.Property(); properties.dimension = 3
    boxes = index.Index(((i, tuple(np.r_[tri.min(axis=0), tri.max(axis=0)]), None) for i,tri in enumerate(target)), properties=properties)
    bounds = tree.query(points)[0]
    values=[]; candidates=[]
    for point, bound in zip(points, bounds, strict=True):
        pad = max(1e-10, bound*1e-12)
        ids = list(boxes.intersection(tuple(np.r_[point-bound-pad,point+bound+pad])))
        if not ids:
            raise ValueError('no closest-triangle candidates')
        candidates.append(len(ids)); values.append(float(closest_distances(point,target[ids]).min()))
    values = np.asarray(values)
    brute_errors = [abs(values[i] - float(closest_distances(points[i], target).min())) for i in range(min(8, len(points)))]
    if max(brute_errors) > 1e-10:
        raise ValueError('spatial index disagrees with exhaustive search')
    return {'samples': len(values), 'max_mm': float(values.max()), 'median_mm': float(np.quantile(values,.5)),
            'p95_mm': float(np.quantile(values,.95)), 'p99_mm': float(np.quantile(values,.99)),
            'max_sample_point_mm': points[int(values.argmax())].tolist(),
            'max_candidates': max(candidates), 'exhaustive_cross_checks':len(brute_errors), 'max_index_vs_bruteforce_mm':max(brute_errors)}

def main():
    t=np.array([[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]]])
    for p,expected in [([.25,.25,2],2),([2,0,0],1),([1,1,0],2**-.5)]:
        if abs(closest_distances(np.asarray(p),t)[0]-expected)>1e-12: raise ValueError('analytic distance failed')
    translated=t+np.array([0.,0.,.25])
    if abs(measure(np.array([[.25,.25,0.]]),translated)['max_mm']-.25)>1e-12: raise ValueError('offset fixture failed')
    with contextlib.redirect_stdout(io.StringIO()):
        mesh=runpy.run_path(str(ROOT/'scripts/inspect-native-six-boundary.py'))
    exterior=[]
    for conn in mesh['elements'].values():
        for face in mesh['v'].faces:
            ids=[conn[i] for i in face]
            if mesh['inc'][tuple(sorted(ids))] == 1:
                quad=np.asarray([mesh['nodes'][n] for n in ids])
                exterior.extend((quad[[0,1,2]],quad[[0,2,3]]))
    exterior=np.asarray(exterior)
    with zipfile.ZipFile(SOURCE) as z: xml=ET.fromstring(z.read('3D/3dmodel.model'))
    objs=[o for o in xml.iter() if o.tag.endswith('object') and o.get('id')=='2']
    if len(objs)!=1 or xml.get('unit')!='millimeter': raise ValueError('source identity')
    obj=objs[0]; verts=[tuple(float(v.get(k)) for k in ('x','y','z')) for v in obj.iter() if v.tag.endswith('vertex')]
    captured=np.asarray([[verts[int(t.get(k))] for k in ('v1','v2','v3')] for t in obj.iter() if t.tag.endswith('triangle')])
    source_points, source_area = samples(captured, 20261026)
    mesh_points, mesh_area = samples(exterior, 20261027)
    result={'source_sha256':sha(SOURCE),'mesh_model_sha256':sha(mesh['model']), 'script_sha256':sha(Path(__file__)),
            'numpy':np.__version__, 'scipy':scipy.__version__, 'rtree':rtree.__version__, 'reader_sha256':sha(ROOT/'scripts/inspect-native-six-boundary.py'), 'python':platform.python_version(), 'seed_source':20261026,'seed_mesh':20261027,
            'source_triangles':len(captured),'exterior_triangles':len(exterior),'source_area_mm2':source_area,'mesh_faceted_area_mm2':mesh_area,
            'captured_to_faceted_mesh':measure(source_points,exterior), 'faceted_mesh_to_captured':measure(mesh_points,captured),
            'analytic_tests_passed':True,'qualification':'research_only_unqualified',
            'limitations':['sample maxima are not certified continuous surface distances', 'mesh quads are triangulated; warped bilinear faces differ',
                           'captured triangulation is not exact CAD', 'no mesh intersection or physical calibration qualification']}
    (OUT/'whole-surface-sampled-distance.json').write_text(json.dumps(result,indent=2)+'\n')
    print(json.dumps(result,indent=2))

if __name__=='__main__': main()
