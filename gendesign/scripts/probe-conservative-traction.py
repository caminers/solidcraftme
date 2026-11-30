#!/usr/bin/env python3
"""Research-only bounded linear-traction transfer on an exported planar STL patch.

The correction changes a uniform traction; it must never be silently substituted.
It does not establish the STL-to-volume-node map or geometry qualification.
"""
import importlib.util,json,math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
spec=importlib.util.spec_from_file_location('face_compare',ROOT/'scripts/compare-fieldcraft-faces.py');face=importlib.util.module_from_spec(spec);spec.loader.exec_module(face)
def project(tris, desired_x, max_relative_adjustment):
 if not tris or not math.isfinite(desired_x) or not 0<=max_relative_adjustment<1:raise ValueError('invalid projection inputs')
 area=0.;first=0.;second=0.
 for tri in tris:
  a,b,c=tri; A=face.norm(face.cross(face.sub(b,a),face.sub(c,a)))/2
  if not math.isfinite(A) or A<=0:raise ValueError('degenerate triangle')
  x=[p[0] for p in tri];area+=A;first+=A*sum(x)/3;second+=A*(sum(v*v for v in x)+x[0]*x[1]+x[1]*x[2]+x[2]*x[0])/6
 mean=first/area;variance=second/area-mean*mean
 if not math.isfinite(variance) or variance<=1e-12:raise ValueError('patch cannot span requested centroid')
 alpha=(desired_x-mean)/variance
 nodal={};minimum=math.inf;maximum=-math.inf
 for tri in tris:
  A=face.norm(face.cross(face.sub(tri[1],tri[0]),face.sub(tri[2],tri[0])))/2
  w=[1+alpha*(p[0]-mean) for p in tri];minimum=min(minimum,*w);maximum=max(maximum,*w)
  if min(w)<1-max_relative_adjustment or max(w)>1+max_relative_adjustment:raise ValueError('correction exceeds allowed traction distortion')
  # Consistent P1 surface integral of shape function times linear traction.
  for i,p in enumerate(tri):nodal[p]=nodal.get(p,0.)+A*(sum(w)+w[i])/12
 total=sum(nodal.values()); centroid=sum(p[0]*v for p,v in nodal.items())/total
 if abs(total-area)>1e-10*area or abs(centroid-desired_x)>1e-10*max(1,abs(desired_x)):raise ValueError('projection equilibrium failed')
 return {'source_centroid_x_mm':desired_x,'original_centroid_x_mm':mean,'corrected_centroid_x_mm':centroid,'triangle_area_mm2':area,'minimum_traction_ratio':minimum,'maximum_traction_ratio':maximum,'nodal_count':len(nodal),'relative_force_error':abs(total-area)/area,'moment_relative_error':abs(centroid-desired_x)/abs(desired_x)}
def main():
 # Analytic unit triangle: the uniform x centroid is 1/3; linear projection reaches 0.34.
 triangle=[[(0.,0.,0.),(1.,0.,0.),(0.,1.,0.)]];t=project(triangle,0.34,0.1);assert abs(t['corrected_centroid_x_mm']-0.34)<1e-12
 try:project(triangle,0.7,0.01)
 except ValueError:pass
 else:raise AssertionError('excess distortion accepted')
 receipt=json.loads((OUT/'fieldcraft-face-transfer-comparison.json').read_text()); target=OUT/'fieldcraft-load-face.stl';assert face.sha(target)==receipt['regions']['load']['stl_sha256'];source=receipt['regions']['load']['source']['centroid_mm'];source_x=source[0];triangles=face.stl(target);assert abs(source[2])<1e-9 and all(abs(p[2])<1e-9 for t in triangles for p in t);r=project(triangles,source_x,0.01)
 r.update({'load_force_n':[0,-10,0],'moment_origin_m':[0,0,0],'stl_sha256':face.sha(target),'max_allowed_relative_traction_adjustment':0.01,'status':'experimental_not_admitted','limitations':['surface triangles only; no volume-node identity','assumes planar patch and force direction shown','changes prescribed uniform traction; must be explicitly selected and disclosed','does not validate patch coverage, geometry or material']})
 (OUT/'fieldcraft-traction-projection.json').write_text(json.dumps(r,indent=2)+'\n');print(json.dumps(r,indent=2))
if __name__=='__main__':main()
