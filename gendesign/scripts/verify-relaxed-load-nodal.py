#!/usr/bin/env python3
"""Independent polygon-grid nodal-load comparison on altered load mesh."""
import contextlib,hashlib,io,json,runpy,zipfile,xml.etree.ElementTree as ET
from pathlib import Path
import numpy as np
import shapely
from shapely.ops import unary_union
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
CASE=OUT/'native-six-relaxed-load-count-2x-case.json';RECEIPT=OUT/'relaxed-load-count-probe.json';COARSE=OUT/'native-six-uniform-overlap-case.json';SOURCE=OUT/'host-tight-welded.3mf'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    native=runpy.run_path(str(ROOT/'scripts/inspect-native-six-boundary.py'))
    ref=runpy.run_path(str(ROOT/'scripts/refine_hex_uniform.py'))
    geometry=runpy.run_path(str(ROOT/'scripts/transfer-uniform-overlap-refined3.py'))
case=json.loads(CASE.read_bytes());receipt=json.loads(RECEIPT.read_bytes());coarse=json.loads(COARSE.read_bytes())
if sha(CASE)!=receipt['candidate_case_sha256'] or not receipt['load_gate_pass']:raise ValueError('case identity')
_,cells,grids=ref['refine'](coarse['mesh']['nodes_m'],coarse['mesh']['cells'],2)
if cells!=case['mesh']['cells']:raise ValueError('connectivity')
faces=[]
by_element={e:i for i,e in enumerate(sorted(native['elements']))}
for (element,side),tags in native['face_tags'].items():
    selected=[t for t in tags if t[0]==1 and t[2]=='F2:side:a']
    if not selected:continue
    if len(selected)!=1 or any(t[0]==1 and t[2]!='F2:side:a' for t in tags):raise ValueError('ambiguous face')
    faces.extend(ref['face_children'](grids[by_element[element]],side-1,2))
if len(faces)!=receipt['load_faces']:raise ValueError('face count')
with zipfile.ZipFile(SOURCE) as z:root=ET.fromstring(z.read('3D/3dmodel.model'))
if root.get('unit')!='millimeter':raise ValueError('source unit')
obj=next(o for o in root.iter() if o.tag.endswith('object') and o.get('id')=='2')
verts=[[float(v.get(k)) for k in ('x','y','z')] for v in obj.iter() if v.tag.endswith('vertex')]
attr='{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face'
source=unary_union([geometry['polygon']([verts[int(t.get(k))] for k in ('v1','v2','v3')]) for t in obj.iter() if t.tag.endswith('triangle') and t.get(attr)=='1'])
if source.is_empty or not source.is_valid:raise ValueError('source invalid')
nodes=np.asarray(case['mesh']['nodes_m'])*1000
signs=np.asarray([[-1,-1],[1,-1],[1,1],[-1,1]],dtype=float)
def weights(quad,points):
    u=np.zeros(len(points));v=np.zeros(len(points))
    for _ in range(30):
        w=(1+u[:,None]*signs[:,0])*(1+v[:,None]*signs[:,1])/4
        du=signs[:,0]*(1+v[:,None]*signs[:,1])/4;dv=signs[:,1]*(1+u[:,None]*signs[:,0])/4
        residual=w@quad-points;a=du@quad;b=dv@quad;det=a[:,0]*b[:,1]-a[:,1]*b[:,0]
        if np.any(np.abs(det)<1e-14):raise ValueError('degenerate inverse')
        su=(residual[:,0]*b[:,1]-residual[:,1]*b[:,0])/det;sv=(a[:,0]*residual[:,1]-a[:,1]*residual[:,0])/det
        u-=su;v-=sv
        if max(np.abs(su).max(),np.abs(sv).max())<1e-12:break
    else:raise ValueError('inverse failed')
    w=(1+u[:,None]*signs[:,0])*(1+v[:,None]*signs[:,1])/4
    error=np.linalg.norm(w@quad-points,axis=1).max()
    if error>1e-8 or np.max(np.abs(u))>1+1e-6 or np.max(np.abs(v))>1+1e-6 or w.min() < -1e-6:raise ValueError('inverse outside face')
    return w,float(error)
quad=np.array([[0.,0.],[1,0],[1,1],[0,1]])
w,_=weights(quad,np.array([[.25,.75]]))
if np.max(np.abs(w[0]-np.array([.1875,.0625,.1875,.5625])))>1e-12:raise ValueError('analytic inverse failed')
loads={2:np.zeros((len(nodes),3)),3:np.zeros((len(nodes),3))};max_error=0.;pieces_count=0
for face in faces:
    xyz=nodes[face];poly=geometry['polygon'](xyz.tolist());clipped=poly.intersection(source);quad=xyz[:,:2]
    for part in geometry['parts'](clipped):
        if part.area<=0:continue
        pieces=[p for p in shapely.constrained_delaunay_triangles(part).geoms if p.geom_type=='Polygon' and p.area>0]
        if abs(sum(p.area for p in pieces)-part.area)>1e-8*max(1.,part.area):raise ValueError('triangulation mismatch')
        for piece in pieces:
            pieces_count+=1;tri=np.asarray(piece.exterior.coords)[:3,:2]
            for depth in (2,3):
                subs=np.asarray(list(geometry['subdivide'](tri,depth)))
                quadrature=np.concatenate([(subs.sum(axis=1)+3*subs[:,k,:])/6 for k in range(3)])
                w,error=weights(quad,quadrature);max_error=max(max_error,error)
                fy=-10/source.area*piece.area*w.sum(axis=0)/(len(subs)*3)
                loads[depth][face,1]+=fy
rust=np.zeros((len(nodes),3));seen=set()
for f in case['forces']:
    n=f['node']
    if n in seen:raise ValueError('duplicate load')
    seen.add(n);rust[n]=f['force_n']
scale=np.linalg.norm(loads[3]);err=float(np.linalg.norm(rust-loads[3])/scale);convergence=float(np.linalg.norm(loads[3]-loads[2])/scale)
force=float(loads[3][:,1].sum());moment=float(np.dot(nodes[:,0]/1000,loads[3][:,1]));expected=-10*source.centroid.x/1000
analytic=json.loads((OUT/'analytic-load-face-comparison.json').read_bytes())['analytic_moment_nm'][2]
passed=err<=1e-6 and abs(force+10)/10<=1e-6 and abs(moment-expected)/abs(expected)<=1e-6 and abs(moment-analytic)/abs(analytic)<=1e-6
report={'case_sha256':sha(CASE),'source_sha256':sha(SOURCE),'receipt_sha256':sha(RECEIPT),'script_sha256':sha(Path(__file__)),
        'polygon_method_sha256':sha(ROOT/'scripts/transfer-uniform-overlap-refined3.py'),'numpy':np.__version__,'shapely':shapely.__version__,
        'face_count':len(faces),'clipped_triangles':pieces_count,'loaded_nodes':len(seen),'max_inverse_error_mm':max_error,
        'rust_to_polygon_nodal_relative_l2':err,'polygon_depth2_to_depth3_relative_l2':convergence,
        'force_n':force,'moment_nm':moment,'source_moment_nm':expected,'analytic_moment_nm':analytic,
        'force_relative_error':abs(force+10)/10,'source_moment_relative_error':abs(moment-expected)/abs(expected),
        'analytic_moment_relative_error':abs(moment-analytic)/abs(analytic),'analytic_inverse_test_passed':True,'passed':passed,
        'qualification':'research_only_unqualified','limitations':['same captured triangulation, polygon precision grid','not CAD identity or physical calibration',
        'one fixture does not establish general quadrature convergence']}
(OUT/'relaxed-load-count-independent-transfer.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if not passed:raise SystemExit(1)
