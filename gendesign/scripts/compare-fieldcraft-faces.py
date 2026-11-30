#!/usr/bin/env python3
"""Diagnostic face-area and load-moment comparison; not a geometry qualification."""
import hashlib,json,math,struct,zipfile,xml.etree.ElementTree as ET
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]; OUT=ROOT/'outputs/stage2-benchmarks'; SOURCE=ROOT/'outputs/stage1-acceptance-host/exact-export/engineering-surface.3mf'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def sub(a,b):return [x-y for x,y in zip(a,b)]
def cross(a,b):return [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]
def norm(a):return math.sqrt(sum(x*x for x in a))
def properties(tris):
 area=0.;weighted=[0.,0.,0.];normal=[0.,0.,0.]
 for a,b,c in tris:
  av=[v/2 for v in cross(sub(b,a),sub(c,a))];ar=norm(av)
  if not math.isfinite(ar) or ar<=0:raise ValueError('invalid triangle')
  area+=ar
  for i in range(3):weighted[i]+=ar*(a[i]+b[i]+c[i])/3;normal[i]+=av[i]
 if area<=0:raise ValueError('empty patch')
 return {'triangles':len(tris),'area_mm2':area,'centroid_mm':[x/area for x in weighted],'area_vector_mm2':normal}
def stl(path):
 b=path.read_bytes(); n=struct.unpack_from('<I',b,80)[0]
 if len(b)!=84+n*50:raise ValueError('invalid STL length')
 return [[struct.unpack_from('<3f',b,84+i*50+12+j*12) for j in range(3)] for i in range(n)]
def main():
 with zipfile.ZipFile(SOURCE) as z:root=ET.fromstring(z.read('3D/3dmodel.model'))
 if root.get('unit')!='millimeter':raise ValueError('unexpected units')
 obj=next(x for x in root.iter() if x.tag.endswith('object') and x.get('id')=='2');vertices=[tuple(float(x.get(k)) for k in ('x','y','z')) for x in obj.iter() if x.tag.endswith('vertex')];faces={0:[],1:[]}
 for e in obj.iter():
  if not e.tag.endswith('triangle'):continue
  tag=e.get('{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face')
  if tag is not None and int(tag) in faces:faces[int(tag)].append([vertices[int(e.get(k))] for k in ('v1','v2','v3')])
 result={'source_sha256':sha(SOURCE),'origin_mm':[0,0,0],'force_n':[0,-10,0],'method':'area-weighted triangle centroid, binary STL f32; diagnostic only','regions':{}}
 for tag,name in [(0,'support'),(1,'load')]:
  file=OUT/f'fieldcraft-{name}-face.stl';source=properties(faces[tag]);target=properties(stl(file));adiff=abs(target['area_mm2']-source['area_mm2'])/source['area_mm2'];delta=norm(sub(target['centroid_mm'],source['centroid_mm']));force=[0,-10,0];sm=cross([x/1000 for x in source['centroid_mm']],force);tm=cross([x/1000 for x in target['centroid_mm']],force);moment_error=norm(sub(tm,sm))/norm(sm) if norm(sm)>1e-12 else None
  result['regions'][name]={'source_face_tag':tag,'stl_sha256':sha(file),'source':source,'target':target,'area_relative_difference':adiff,'centroid_difference_mm':delta,'source_force_moment_nm':sm,'target_force_moment_nm':tm,'moment_relative_difference':moment_error}
 result['analysis_ready']=False;result['limitations']=['surface sampling and STL f32','area and centroid do not establish complete boundary identity, distance or hole preservation','load transfer to volume element nodes not tested','surface and volume mesh not independently qualified']
 (OUT/'fieldcraft-face-transfer-comparison.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
if __name__=='__main__':main()
