#!/usr/bin/env python3
"""Whole-surface witness upper estimates; floating arithmetic is not certified."""
import contextlib, hashlib, io, json, runpy, zipfile
import xml.etree.ElementTree as ET
from pathlib import Path
import numpy as np
from scipy.spatial import cKDTree
ROOT=Path(__file__).resolve().parents[1]; OUT=ROOT/'outputs/stage2-benchmarks'; SOURCE=OUT/'host-tight-welded.3mf'
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def trisplit(tris,n):
    out=[]
    def p(i,j): return tris[:,0]+(tris[:,1]-tris[:,0])*(i/n)+(tris[:,2]-tris[:,0])*(j/n)
    for i in range(n):
        for j in range(n-i):
            out.append(np.stack([p(i,j),p(i+1,j),p(i,j+1)],axis=1))
            if i+j < n-1: out.append(np.stack([p(i+1,j),p(i+1,j+1),p(i,j+1)],axis=1))
    return np.concatenate(out)
def quadsplit(quads,n):
    a,b,c,d=[quads[:,i] for i in range(4)]
    def p(i,j):
        u=i/n;v=j/n
        return (1-u)*(1-v)*a+u*(1-v)*b+u*v*c+(1-u)*v*d
    return np.concatenate([np.stack([p(i,j),p(i+1,j),p(i+1,j+1),p(i,j+1)],axis=1) for i in range(n) for j in range(n)])
def measure(patches,targets):
    tree=cKDTree(targets); centers=patches.mean(axis=1); _,idx=tree.query(centers,workers=1)
    bound=np.linalg.norm(patches-targets[idx,None,:],axis=2).max(axis=1)
    if not np.isfinite(bound).all(): raise ValueError('nonfinite distance')
    for i in np.linspace(0,len(patches)-1,min(8,len(patches)),dtype=int):
        got=np.linalg.norm(centers[i]-targets[idx[i]])
        brute=np.linalg.norm(targets-centers[i],axis=1).min()
        if abs(got-brute)>1e-9: raise ValueError('witness lookup mismatch')
    i=int(np.argmax(bound));return {'patches':len(patches),'maximum_upper_estimate_mm':float(bound[i]),'max_patch_index':i,'witness_mm':targets[idx[i]].tolist(),'control_points_mm':patches[i].tolist(),'witness_query_brute_checks':min(8,len(patches))}
# The witness must lie on the target surface, and bounds all controls.
t=np.array([[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]]]); q=np.array([[[0.,0.,.25],[1.,0.,.25],[1.,1.,.25],[0.,1.,.25]]])
assert len(trisplit(t,4))==16 and len(quadsplit(q,4))==16
assert measure(trisplit(t,4),q.reshape(-1,3))['maximum_upper_estimate_mm'] >= .25
assert measure(quadsplit(q,4),t.reshape(-1,3))['maximum_upper_estimate_mm'] >= .25
with contextlib.redirect_stdout(io.StringIO()): mesh=runpy.run_path(str(ROOT/'scripts/inspect-native-six-boundary.py'))
quads=[]
for conn in mesh['elements'].values():
    for face in mesh['v'].faces:
        ids=[conn[i] for i in face]
        if mesh['inc'][tuple(sorted(ids))]==1: quads.append([mesh['nodes'][i] for i in ids])
quads=np.asarray(quads,dtype=float)
with zipfile.ZipFile(SOURCE) as z: xml=ET.fromstring(z.read('3D/3dmodel.model'))
objs=[o for o in xml.iter() if o.tag.endswith('object') and o.get('id')=='2']
if len(objs)!=1 or xml.get('unit')!='millimeter': raise ValueError('source identity')
obj=objs[0]; vertices=np.asarray([tuple(float(v.get(k)) for k in ('x','y','z')) for v in obj.iter() if v.tag.endswith('vertex')]); triangles=np.asarray([[vertices[int(t.get(k))] for k in ('v1','v2','v3')] for t in obj.iter() if t.tag.endswith('triangle')])
result={'source_sha256':sha(SOURCE),'mesh_model_sha256':sha(mesh['model']),'script_sha256':sha(Path(__file__)),'reader_sha256':sha(ROOT/'scripts/inspect-native-six-boundary.py'),'source_triangles':len(triangles),'mesh_bilinear_quads':len(quads),'subdivision':4,'capture_to_bilinear_mesh':measure(trisplit(triangles,4),np.unique(quads.reshape(-1,3),axis=0)),'bilinear_mesh_to_capture':measure(quadsplit(quads,4),np.unique(triangles.reshape(-1,3),axis=0)),'planar_fixtures_passed':True,'qualification':'research_only_unqualified','limitations':['witness upper bounds are exact only in exact arithmetic; implementation uses non-directed floating point','captured triangles are tessellated source, not exact CAD','no engineering tolerance, boundary identity, injectivity or physical calibration established']}
if __name__ == "__main__":
    (OUT/'whole-surface-patch-upper-estimate.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
