#!/usr/bin/env python3
"""Bounded inward correction of two captured support-boundary vertices."""
import hashlib,json,math,zipfile,xml.etree.ElementTree as ET
from pathlib import Path
from shapely.geometry import Point,Polygon
from shapely.ops import nearest_points,unary_union
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks';half=out/'native-six-support-boundary-projected-half-2x-case.json';base=out/'native-six-nested2-uniform-case.json';source=out/'host-tight-welded.3mf';sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
case=json.loads(half.read_bytes());baseline=json.loads(base.read_bytes());old=case['mesh']['nodes_m'];new=[p.copy() for p in old];loaded={f['node'] for f in case['forces']}
with zipfile.ZipFile(source) as z:xml=ET.fromstring(z.read('3D/3dmodel.model'))
obj=next(o for o in xml.iter() if o.tag.endswith('object') and o.get('id')=='2');v=[tuple(float(x.get(k)) for k in ('x','y','z')) for x in obj.iter() if x.tag.endswith('vertex')];attr='{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face';polygons=[Polygon([(v[int(t.get(k))][0],v[int(t.get(k))][2]) for k in ('v1','v2','v3')]) for t in obj.iter() if t.tag.endswith('triangle') and t.get(attr)=='0'];s=unary_union(polygons);inner=s.buffer(-1e-5,join_style='mitre')
if inner.is_empty or not inner.is_valid:raise ValueError('invalid erosion')
moves={}
for i in (203,204):
 if i in loaded:raise ValueError('loaded node would move')
 p=Point(old[i][0]*1000,old[i][2]*1000);target=nearest_points(p,inner)[1];distance=p.distance(target)
 if distance>0.001:raise ValueError('move limit exceeded')
 new[i]=[target.x/1000,old[i][1],target.y/1000];moves[str(i)]=distance
if any(new[i]!=old[i] for i in range(len(old)) if i not in (203,204)) or any(new[i]!=baseline['mesh']['nodes_m'][i] for i in loaded):raise ValueError('protected node changed')
case['mesh']['nodes_m']=new;candidate=out/'native-six-support-boundary-inward-2x-case.json';candidate.write_text(json.dumps(case,separators=(',',':'),allow_nan=False)+'\n')
report={'half_sha256':sha(half),'baseline_sha256':sha(base),'candidate_sha256':sha(candidate),'source_sha256':sha(source),'script_sha256':sha(Path(__file__)),'erosion_mm':1e-5,'max_additional_move_mm':0.001,'node_moves_mm':moves,'loaded_nodes_unchanged':True,'qualification':'research_only_unqualified','limitations':['erosion and projection use floating captured tessellation','original boundary nodes and adjacent surfaces move','no global mesh or CAD fidelity or physical material qualification']}
(out/'support-inward-correction-probe.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
