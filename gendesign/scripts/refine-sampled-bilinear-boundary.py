#!/usr/bin/env python3
"""Repeat fixed captured samples on finer faceting of bilinear Hex8 boundaries."""
import contextlib
import hashlib
import io
import json
import runpy
import zipfile
import xml.etree.ElementTree as ET
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
SOURCE=OUT/'host-tight-welded.3mf';PREVIOUS=OUT/'whole-surface-sampled-distance.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    mesh=runpy.run_path(str(ROOT/'scripts/inspect-native-six-boundary.py'))
    method=runpy.run_path(str(ROOT/'scripts/compare-whole-captured-surface.py'))
previous=json.loads(PREVIOUS.read_bytes())
if sha(SOURCE)!=previous['source_sha256'] or sha(mesh['model'])!=previous['mesh_model_sha256']:raise ValueError('identity mismatch')
quads=[]
for conn in mesh['elements'].values():
    for face in mesh['v'].faces:
        ids=[conn[i] for i in face]
        if mesh['inc'][tuple(sorted(ids))]==1:quads.append([mesh['nodes'][n] for n in ids])
quads=np.asarray(quads)
warp=np.linalg.norm(quads[:,0]-quads[:,1]+quads[:,2]-quads[:,3],axis=1)
with zipfile.ZipFile(SOURCE) as z:root=ET.fromstring(z.read('3D/3dmodel.model'))
objs=[o for o in root.iter() if o.tag.endswith('object') and o.get('id')=='2']
if len(objs)!=1 or root.get('unit')!='millimeter':raise ValueError('source identity')
obj=objs[0];verts=[tuple(float(v.get(k)) for k in ('x','y','z')) for v in obj.iter() if v.tag.endswith('vertex')]
tri=np.asarray([[verts[int(t.get(k))] for k in ('v1','v2','v3')] for t in obj.iter() if t.tag.endswith('triangle')])
points,_=method['samples'](tri,previous['seed_source'])
def surface(u,v):
    return ((1-u)*(1-v)*quads[:,0]+u*(1-v)*quads[:,1]+u*v*quads[:,2]+(1-u)*v*quads[:,3])
def facets(n):
    tris=[]
    for i in range(n):
        for j in range(n):
            p00=surface(i/n,j/n);p10=surface((i+1)/n,j/n);p11=surface((i+1)/n,(j+1)/n);p01=surface(i/n,(j+1)/n)
            tris.append(np.stack((p00,p10,p11),axis=1));tris.append(np.stack((p00,p11,p01),axis=1))
    return np.concatenate(tris)
levels=[]
for n in (2,4,8):
    t=facets(n);result=method['measure'](points,t)
    levels.append({'subdivisions_per_quad_axis':n,'facet_count':len(t),
                   'parameterwise_facet_bilinear_bound_mm':float(warp.max()/(4*n*n)), 'sampled':result})
report={'source_sha256':sha(SOURCE),'mesh_model_sha256':sha(mesh['model']),'previous_receipt_sha256':sha(PREVIOUS),
        'script_sha256':sha(Path(__file__)),'distance_script_sha256':sha(ROOT/'scripts/compare-whole-captured-surface.py'),
        'source_samples':len(points),'exterior_quads':len(quads),'original_max_quad_warp_bound_mm':float(warp.max()/4),
        'original_sampled_max_mm':previous['captured_to_faceted_mesh']['max_mm'],'levels':levels,
        'qualification':'research_only_unqualified','limitations':['fixed captured samples do not bound continuous captured surface',
        'bilinear faceting bound is parameterwise in exact arithmetic, not a floating-point certificate',
        'captured source approximates CAD; no mesh intersection or material qualification']}
(OUT/'refined-bilinear-boundary-samples.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
