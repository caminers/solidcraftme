#!/usr/bin/env python3
"""Compare one explicit extruded rectangle source to tagged 3MF with rational arithmetic."""
import argparse,copy,hashlib,io,json,zipfile,xml.etree.ElementTree as ET
from fractions import Fraction
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];BUNDLE=ROOT/'outputs/stage2-benchmarks/cuboid-boundary-bundle-20261027'
NS={'m':'http://schemas.microsoft.com/3dmanufacturing/core/2015/02','ft':'https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10'}
def sha(data):return hashlib.sha256(data).hexdigest()
def blob(digest):
 data=(BUNDLE/'blobs'/digest).read_bytes()
 if sha(data)!=digest:raise ValueError('BLOB_DIGEST_MISMATCH')
 return data
def rational(v):return Fraction(str(v))
def validate(source,mapping,root):
 if source['units']!='mm' or source['params'] or len(source['features'])!=2:raise ValueError('UNSUPPORTED_SOURCE')
 sk,ext=source['features']
 if sk['type']!='sketch' or sk['suppressed'] or sk['plane']!={'type':'origin','name':'XY'} or ext['type']!='extrude' or ext['suppressed'] or ext['operation']!='new_body' or ext['sketch']!=sk['id'] or ext['profiles']!={'type':'all'} or ext['extent']['direction']!='positive' or ext['extent']['convention']!='total_distance' or ext['body_names']!=['Bracket']:raise ValueError('UNSUPPORTED_FEATURES')
 distance=rational(ext['extent']['distance']);points=sk['sketch']['points'];curves=sk['sketch']['curves']
 if distance<=0 or len(curves)!=4 or any(c['type']!='line' or c['construction'] for c in curves) or [c['id'] for c in curves]!=['a','b','c','d']:raise ValueError('UNSUPPORTED_SKETCH')
 xy=[]
 for i,c in enumerate(curves):
  if c['b']!=curves[(i+1)%4]['a']:raise ValueError('OPEN_SKETCH')
  xy.append(tuple(rational(v) for v in points[c['a']]['pos']))
 xs=sorted(set(p[0] for p in xy));ys=sorted(set(p[1] for p in xy))
 if len(xs)!=2 or len(ys)!=2 or set(xy)!={(x,y) for x in xs for y in ys} or any(xy[i][0]!=xy[(i+1)%4][0] and xy[i][1]!=xy[(i+1)%4][1] for i in range(4)):raise ValueError('NOT_RECTANGULAR')
 if sk['sketch']['constraints']!=[{'id':'k1','type':'coincident','p':0,'q':1}] or points[0]['pos']!=points[1]['pos']:raise ValueError('UNSUPPORTED_CONSTRAINTS')
 z0=Fraction(0); expected={f'F{ext["id"]}:start':{(x,y,z0) for x,y in xy},f'F{ext["id"]}:top':{(x,y,distance) for x,y in xy}}
 for i,c in enumerate(curves):
  a,b=xy[i],xy[(i+1)%4];expected[f'F{ext["id"]}:side:{c["id"]}']={(a[0],a[1],z0),(b[0],b[1],z0),(a[0],a[1],distance),(b[0],b[1],distance)}
 if root.get('unit')!='millimeter':raise ValueError('UNIT_MISMATCH')
 obj=root.find('./m:resources/m:object',NS);build=root.findall('./m:build/m:item',NS)
 if obj is None or len(build)!=1 or obj.get('id')!=build[0].get('objectid') or build[0].get('transform') is not None or obj.get('name')!='Bracket':raise ValueError('OBJECT_INVALID')
 vertices=[tuple(rational(v.get(k)) for k in ('x','y','z')) for v in obj.findall('./m:mesh/m:vertices/m:vertex',NS)];triangles=obj.findall('./m:mesh/m:triangles/m:triangle',NS)
 if len(vertices)!=8 or len(set(vertices))!=8 or len(triangles)!=12:raise ValueError('SURFACE_SIZE_INVALID')
 bindings=mapping['bindings']
 if len(bindings)!=6 or len({b['face'] for b in bindings})!=6 or len({b['face_index'] for b in bindings})!=6:raise ValueError('BINDINGS_INVALID')
 reports=[]
 for binding in bindings:
  name=binding['face'];index=binding['face_index']
  if name not in expected or binding['exact'] is not True or binding['body']!='Bracket' or str(binding['object_id'])!=obj.get('id'):raise ValueError('FACE_IDENTITY_INVALID')
  faces=[t for t in triangles if t.get('{'+NS['ft']+'}face')==str(index)]
  if len(faces)!=2:raise ValueError('TRIANGLE_TAG_INVALID')
  sets=[{vertices[int(t.get(k))] for k in ('v1','v2','v3')} for t in faces]
  if any(len(s)!=3 for s in sets) or sets[0]|sets[1]!=expected[name] or len(sets[0]&sets[1])!=2:raise ValueError('FACE_CORNERS_INVALID')
  shared=list(sets[0]&sets[1]);difference=sum(x!=y for x,y in zip(*shared))
  if difference!=2:raise ValueError('SHARED_EDGE_NOT_DIAGONAL')
  reports.append({'face':name,'face_index':index,'corners_match':True,'two_triangle_diagonal_checked':True})
 return reports

def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 manifest_bytes=(BUNDLE/'manifest.json').read_bytes();revision=json.loads(manifest_bytes)['revision'];source_bytes=blob(revision['source']['digest']);face_bytes=blob(revision['face_map']['digest']);surface_bytes=blob(revision['surface']['digest']);source=json.loads(source_bytes);mapping=json.loads(face_bytes)
 with zipfile.ZipFile(io.BytesIO(surface_bytes)) as z:root=ET.fromstring(z.read('3D/3dmodel.model'))
 result=validate(source,mapping,root);mutations=[]
 for kind in ('sketch_coordinate','extrusion_distance','face_binding','triangle_tag'):
  s=copy.deepcopy(source);m=copy.deepcopy(mapping);r=copy.deepcopy(root)
  if kind=='sketch_coordinate':s['features'][0]['sketch']['points'][2]['pos'][0]+=1
  elif kind=='extrusion_distance':s['features'][1]['extent']['distance']='11'
  elif kind=='face_binding':m['bindings'][0]['face_index'],m['bindings'][1]['face_index']=m['bindings'][1]['face_index'],m['bindings'][0]['face_index']
  else:r.find('.//m:triangle',NS).set('{'+NS['ft']+'}face','5')
  try:validate(s,m,r)
  except (ValueError,KeyError,IndexError,TypeError):mutations.append(kind)
  else:raise ValueError('MUTATION_ACCEPTED_'+kind)
 report={'status':'passed_fixture_assumptions_only','faces':result,'mutation_refusals':mutations,'source_sha256':sha(source_bytes),'face_map_sha256':sha(face_bytes),'surface_sha256':sha(surface_bytes),'bundle_manifest_sha256':sha(manifest_bytes),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['assumes declared source feature semantics and direct stored sketch points','does not independently execute or authenticate CAD solver','single axis-aligned rectangle extrusion; not a general geometry proof','no physical material, production admission or live host integration']}
 with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps({'status':report['status'],'faces':len(result),'mutations_refused':mutations}))
if __name__=='__main__':main()
