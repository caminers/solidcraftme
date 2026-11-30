#!/usr/bin/env python3
"""Independent research reader for FieldCraft v1 Hex8 tagged model and load transfer.
Rejects unrecognized element types and corrupt package parts. Not a CAD qualifier.
"""
import argparse,collections,hashlib,json,math,struct,zipfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';MODEL=OUT/'fieldcraft-bracket-octree.fieldcraft'
faces=[[0,3,2,1],[4,5,6,7],[0,1,5,4],[1,2,6,5],[2,3,7,6],[3,0,4,7]]
def sha(b):return hashlib.sha256(b).hexdigest()
def norm(a):return math.sqrt(sum(x*x for x in a))
def cross(a,b):return [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]
class Reader:
 def __init__(self,b):self.b=b;self.i=0
 def take(self,n):
  if n<0 or self.i+n>len(self.b):raise ValueError('truncated mesh')
  s=self.b[self.i:self.i+n];self.i+=n;return s
 def read(self,fmt):return struct.unpack('<'+fmt,self.take(struct.calcsize('<'+fmt)))
 def name(self):return self.take(self.read('H')[0]).decode('utf-8')
def gauss(quad):
 signs=[(-1,-1),(1,-1),(1,1),(-1,1)];g=1/math.sqrt(3)
 for a in [-g,g]:
  for b in [-g,g]:
   N=[(1+x*a)*(1+y*b)/4 for x,y in signs];da=[x*(1+y*b)/4 for x,y in signs];db=[y*(1+x*a)/4 for x,y in signs]
   point=[sum(N[i]*quad[i][j] for i in range(4)) for j in range(3)];ta=[sum(da[i]*quad[i][j] for i in range(4)) for j in range(3)];tb=[sum(db[i]*quad[i][j] for i in range(4)) for j in range(3)];area=norm(cross(ta,tb))
   if not math.isfinite(area) or area<=0:raise ValueError('invalid face')
   yield N,point,area
def locate_quad(flist,nodes,target):
 signs=[(-1,-1),(1,-1),(1,1),(-1,1)]
 for ids in flist:
  xy=[nodes[n][:2] for n in ids];a=b=0.
  for _ in range(12):
   N=[(1+x*a)*(1+y*b)/4 for x,y in signs];da=[x*(1+y*b)/4 for x,y in signs];db=[y*(1+x*a)/4 for x,y in signs]
   q=[sum(N[i]*xy[i][j] for i in range(4))-target[j] for j in range(2)];u=[sum(da[i]*xy[i][j] for i in range(4)) for j in range(2)];v=[sum(db[i]*xy[i][j] for i in range(4)) for j in range(2)];det=u[0]*v[1]-u[1]*v[0]
   if abs(det)<1e-14:break
   step_a=(q[0]*v[1]-q[1]*v[0])/det;step_b=(u[0]*q[1]-u[1]*q[0])/det;a-=step_a;b-=step_b
   if max(abs(step_a),abs(step_b))<1e-12:break
  else:continue
  N=[(1+x*a)*(1+y*b)/4 for x,y in signs];q=[sum(N[i]*xy[i][j] for i in range(4))-target[j] for j in range(2)]
  if abs(a)<=1+1e-9 and abs(b)<=1+1e-9 and math.hypot(*q)<1e-8:return ids,N
 raise ValueError('probe point not covered by load patch')
def main():
 parser=argparse.ArgumentParser();parser.add_argument('case',nargs='?');parser.add_argument('--model',type=Path,default=MODEL);parser.add_argument('--output',type=Path,default=OUT/'fieldcraft-volume-transfer.json');a=parser.parse_args();model=a.model
 with zipfile.ZipFile(model) as z:
  manifest=json.loads(z.read('fieldcraft.json'));assert manifest['format']=='fieldcraft/1'; data={}
  for name in ['model.json','mesh.bin','journal.json']:
   data[name]=z.read(name);p=manifest['parts'][name];assert len(data[name])==p['bytes'] and sha(data[name])==p['sha256']
 r=Reader(data['mesh.bin']);assert r.take(8)==b'MCMESH01';nn,ne,ng,nt,nnt=r.read('5Q');assert nn<=2000000 and ne<=2000000 and ng<=100000 and nt<=ne and nnt<=nn
 nodes={};elements={}
 for _ in range(nn):
  lab,x,y,z=r.read('I3d');assert lab not in nodes and all(math.isfinite(v) for v in (x,y,z));nodes[lab]=(x,y,z)
 for _ in range(ne):
  lab,kind=r.read('IB');assert kind==10 and lab not in elements;conn=r.read('8I');assert len(set(conn))==8 and all(n in nodes for n in conn);elements[lab]=conn
 entities=[]
 for _ in range(ng):
  kind=r.read('B')[0];assert kind in (0,1,2,3);body=r.name();name=r.name() if kind else None;entities.append((kind,body,name))
 patches={'support':[],'load':[]};seen=set()
 for _ in range(nt):
  element,region=r.read('II');assert element in elements and (region==0xffffffff or region<len(entities))
  for typ in ('face','edge'):
   count=r.read('B')[0]
   for __ in range(count):
    number,tag=r.read('BI');assert tag<len(entities)
    if typ=='face' and entities[tag] in [(1,'Bracket','0'),(1,'Bracket','1')]:
     assert 1<=number<=6 and (element,number) not in seen;seen.add((element,number));key='support' if entities[tag][2]=='0' else 'load';patches[key].append(tuple(elements[element][i] for i in faces[number-1]))
 for _ in range(nnt):
  node,tag=r.read('II');assert node in nodes and tag<len(entities)
 assert r.i==len(r.b) and all(patches.values())
 wanted={tuple(sorted(f)) for fs in patches.values() for f in fs};assert len(wanted)==sum(map(len,patches.values()));incidence=collections.Counter()
 for conn in elements.values():
  for f in faces:
   k=tuple(sorted(conn[i] for i in f))
   if k in wanted:incidence[k]+=1
 assert all(incidence[k]==1 for k in wanted)
 source=json.loads((OUT/'fieldcraft-face-transfer-comparison.json').read_text());assert sha((ROOT/'outputs/stage1-acceptance-host/exact-export/engineering-surface.3mf').read_bytes())==source['source_sha256'];result={'model_sha256':sha(model.read_bytes()),'mesh_sha256':sha(data['mesh.bin']),'nodes':nn,'hex8_elements':ne,'entities':ng,'source_surface_sha256':source['source_sha256'],'method':'2x2 Gauss on tagged Hex8 exterior faces; model coordinates mm, force N','regions':{},'analysis_ready':False}
 for name,flist in patches.items():
  points=[];area=0.;first=[0.,0.,0.];second_x=0.
  for ids in flist:
   for N,p,w in gauss([nodes[i] for i in ids]):
    points.append((ids,N,p,w));area+=w;second_x+=w*p[0]**2
    for d in range(3):first[d]+=w*p[d]
  centroid=[v/area for v in first];src=source['regions'][name]['source'];region={'face_count':len(flist),'area_mm2':area,'centroid_mm':centroid,'relative_area_difference':abs(area-src['area_mm2'])/src['area_mm2'],'exterior_face_check':True}
  if name=='load':
   assert abs(src['centroid_mm'][2])<1e-9 and all(abs(p[2])<1e-9 for _,_,p,_ in points)
   var=second_x/area-centroid[0]**2;assert var>1e-12;alpha=(src['centroid_mm'][0]-centroid[0])/var;loads=collections.defaultdict(float);uniform_loads=collections.defaultdict(float);minimum=math.inf;maximum=-math.inf
   for ids,N,p,w in points:
    density=1+alpha*(p[0]-centroid[0]);minimum=min(minimum,density);maximum=max(maximum,density)
    for i,n in enumerate(ids):
     loads[n]+=N[i]*w*density/area*(-10);uniform_loads[n]+=N[i]*w/area*(-10)
   # A bilinear shape function is nonnegative and sums to one; its loads are distributed.
   fsum=sum(loads.values());mom=[0.,0.,0.];uniform_moment=[0.,0.,0.]
   for n,v in loads.items():
    torque=cross([x/1000 for x in nodes[n]],[0.,v,0.]);mom=[a+b for a,b in zip(mom,torque)]
   for n,v in uniform_loads.items():
    torque=cross([x/1000 for x in nodes[n]],[0.,v,0.]);uniform_moment=[a+b for a,b in zip(uniform_moment,torque)]
   node_density=[1+alpha*(nodes[n][0]-centroid[0]) for n in loads];assert min(node_density)>0
   expected=source['regions']['load']['source_force_moment_nm'];source_norm=norm(expected);uniform=uniform_moment;region.update({'uniform_moment_nm':uniform,'uniform_moment_relative_error':norm([a-b for a,b in zip(uniform,expected)])/source_norm,'corrected_moment_nm':mom,'corrected_moment_relative_error':norm([a-b for a,b in zip(mom,expected)])/source_norm,'corrected_total_force_n':[0,fsum,0],'corrected_force_relative_error':abs(fsum+10)/10,'traction_ratio_gauss_range':[minimum,maximum],'traction_ratio_nodal_range':[min(node_density),max(node_density)],'uniform_total_force_n':[0,sum(uniform_loads.values()),0],'loaded_node_count':len(loads),'correction_is_explicitly_different_from_uniform':True})
  if a.case and name=='load':
   labels=sorted(nodes); index={lab:i for i,lab in enumerate(labels)};probe_ids,probe_weights=locate_quad(flist,nodes,[20.,-30.]);region['probe']={'point_mm':[20.,-30.,0.],'node_indices':[index[n] for n in probe_ids],'shape_weights':probe_weights};fixed=sorted({n for f in patches['support'] for n in f});case={'mesh':{'nodes_m':[[v*0.001 for v in nodes[n]] for n in labels],'cells':[[index[n] for n in elements[e]] for e in sorted(elements)]},'material':{'young_moduli_pa':[3e9,2.7e9,1.8e9],'shear_moduli_pa':[1e9,0.7e9,0.7e9],'poisson_ratios':[0.2,0.15,0.1],'material_to_part':[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]},'constraints':[{'node':index[n],'axis':axis,'displacement_m':0.} for n in fixed for axis in range(3)],'forces':[{'node':index[n],'force_n':[0.,v,0.]} for n,v in sorted(uniform_loads.items())]};Path(a.case).write_text(json.dumps(case,separators=(',',':')))
  result['regions'][name]=region
 result['limitations']=['research parser and 2x2 quadrature; no production adapter','corrected traction is not uniform and needs a separately declared tolerance','geometry fidelity, section views, mesh refinement and calibration not qualified']
 a.output.write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
if __name__=='__main__':main()
