#!/usr/bin/env python3
"""Independent seven-point integration of distorted bracket load-face forces."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import numpy as np
import shapely
from shapely.geometry import Polygon

ROOT=Path(__file__).resolve().parents[1]
RUN=ROOT/'outputs/stage2-benchmarks/bracket-chord-expanded-trial-fixed-20261027'
# Fixed exploratory numerical comparison, not a physical acceptance tolerance.
RELATIVE_L2_LIMIT=1e-5
FORCE_LIMIT_N=1e-8
MOMENT_LIMIT_NM=1e-10
BARY=[(1/3,1/3,1/3,.225)]
for a,b,w in [(0.059715871789770,0.470142064105115,0.132394152788506),(0.797426985353087,0.101286507323456,0.125939180544827)]:
    BARY.extend([(a,b,b,w),(b,a,b,w),(b,b,a,w)])
S=np.array([[-1.,-1.],[1.,-1.],[1.,1.],[-1.,1.]])

def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def shape(quad, point):
    # Independent Newton inverse from global triangle quadrature points.
    uv=np.zeros(2)
    for _ in range(40):
        n=(1+S[:,0]*uv[0])*(1+S[:,1]*uv[1])/4
        du=S[:,0]*(1+S[:,1]*uv[1])/4; dv=S[:,1]*(1+S[:,0]*uv[0])/4
        residual=n@quad-point; jac=np.column_stack((du@quad,dv@quad))
        if not np.isfinite(jac).all() or abs(np.linalg.det(jac))<=1e-24:raise ValueError('INVERSE_DEGENERATE')
        step=np.linalg.solve(jac,residual);uv-=step
        if np.max(np.abs(step))<1e-12:
            n=(1+S[:,0]*uv[0])*(1+S[:,1]*uv[1])/4
            if np.max(np.abs(uv))>1+1e-6 or np.linalg.norm(n@quad-point)>1e-11:raise ValueError('INVERSE_OUTSIDE')
            return n
    raise ValueError('INVERSE_DID_NOT_CONVERGE')

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--subdivisions',type=int,choices=range(3),default=0);a=p.parse_args()
    if a.output.exists():raise ValueError('DESTINATION_EXISTS')
    receipt=json.loads((RUN/'receipt.json').read_bytes());row=next(x for x in receipt['results'] if x['name']=='load')
    inp=RUN/'load-input.json';out=RUN/'load-result.json'
    if row['status']!='computed' or sha(inp)!=row['input_sha256'] or sha(out)!=row['result_sha256']:raise ValueError('INPUT_IDENTITY')
    data=json.loads(inp.read_bytes());result=json.loads(out.read_bytes());load=data['load'];nodes=np.asarray(data['mesh']['nodes_m']);o=np.asarray(load['plane_origin_m']);u=np.asarray(load['plane_u']);v=np.asarray(load['plane_v'])
    project=lambda q:np.array([np.dot(np.asarray(q)-o,u),np.dot(np.asarray(q)-o,v)])
    source=[Polygon([project(p) for p in tri]) for tri in load['source_triangles_m']]
    if any(not p.is_valid or p.area<=0 for p in source):raise ValueError('SOURCE_INVALID')
    union=shapely.union_all(source)
    if union.area<=0 or abs(sum(p.area for p in source)-union.area)>1e-12:raise ValueError('SOURCE_OVERLAP')
    force=np.asarray(load['resultant_n']);density=force/union.area;assembled={};quad_calls=0
    for face in load['faces']:
        quad=np.asarray([project(nodes[i]) for i in face]);polygon=Polygon(quad)
        if not polygon.is_valid or polygon.area<=0:raise ValueError('FACE_INVALID')
        intersection=polygon.intersection(union)
        if intersection.is_empty or intersection.area<=0:continue
        triangles=list(shapely.constrained_delaunay_triangles(intersection).geoms)
        if abs(sum(t.area for t in triangles)-intersection.area)>1e-12:raise ValueError('TRIANGULATION_AREA')
        for tri in triangles:
            vertices=np.asarray(tri.exterior.coords[:3]);pieces=[vertices]
            for _ in range(a.subdivisions):
                refined=[]
                for t in pieces:
                    ab=(t[0]+t[1])/2;bc=(t[1]+t[2])/2;ca=(t[2]+t[0])/2
                    refined.extend([np.array([t[0],ab,ca]),np.array([ab,t[1],bc]),np.array([ca,bc,t[2]]),np.array([ab,bc,ca])])
                pieces=refined
            area=tri.area/len(pieces)
            for vertices in pieces:
                for b0,b1,b2,weight in BARY:
                    point=vertices[0]*b0+vertices[1]*b1+vertices[2]*b2
                    weights=shape(quad,point);quad_calls+=1
                    for node,w in zip(face,weights):assembled[node]=assembled.get(node,np.zeros(3))+density*(area*weight*w)
    actual={}
    for item in result['forces']:
        if item['node'] in actual:raise ValueError('DUPLICATE_FORCE_NODE')
        actual[item['node']]=np.asarray(item['force_n'])
    keys=sorted(set(assembled)|set(actual));reference=math.sqrt(sum(float(actual.get(i,np.zeros(3))@actual.get(i,np.zeros(3))) for i in keys))
    error=math.sqrt(sum(float((assembled.get(i,np.zeros(3))-actual.get(i,np.zeros(3)))@(assembled.get(i,np.zeros(3))-actual.get(i,np.zeros(3)))) for i in keys))
    if reference<=0:raise ValueError('ZERO_REFERENCE')
    total=sum(assembled.values(),np.zeros(3));origin=np.asarray(load['moment_origin_m']);moment=sum((np.cross(nodes[i]-origin,f) for i,f in assembled.items()),np.zeros(3))
    force_error=float(np.linalg.norm(total-np.asarray(result['transferred_force_n'])));moment_error=float(np.linalg.norm(moment-np.asarray(result['transferred_moment_nm'])));relative=error/reference
    passed=math.isfinite(relative) and relative<=RELATIVE_L2_LIMIT and force_error<=FORCE_LIMIT_N and moment_error<=MOMENT_LIMIT_NM
    report={'status':'passed' if passed else 'failed','relative_nodal_l2':relative,'force_difference_n':force_error,'moment_difference_nm':moment_error,'quadrature_points':quad_calls,'triangle_subdivisions':a.subdivisions,
        'limits':{'nodal_relative_l2':RELATIVE_L2_LIMIT,'force_n':FORCE_LIMIT_N,'moment_nm':MOMENT_LIMIT_NM},'input_sha256':sha(inp),'result_sha256':sha(out),'receipt_sha256':sha(RUN/'receipt.json'),'script_sha256':sha(Path(__file__)),
        'numpy_version':np.__version__,'shapely_version':shapely.__version__,'limitations':['independent floating quadrature uses the same captured triangulation and mesh','no proven quadrature error bound or exact CAD certification','no global mesh injectivity, support or physical validation']}
    with a.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
    print(json.dumps(report,indent=2))
    if not passed:raise SystemExit(1)

if __name__=='__main__':main()
