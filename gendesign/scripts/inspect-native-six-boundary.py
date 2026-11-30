#!/usr/bin/env python3
"""Fixture-specific native Hex8 face-tag and uniform-load diagnostic."""
import collections,hashlib,importlib.util,json,math,zipfile
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks'
model=out/'fieldcraft-native-six-cell-merged.fieldcraft'
ref=out/'fieldcraft-face-transfer-comparison.json'
source=root/'outputs/stage1-acceptance-host/exact-export/engineering-surface.3mf'
face_map=root/'outputs/stage1-acceptance-host/exact-export/face-map.json'
spec=importlib.util.spec_from_file_location('volume',root/'scripts/inspect-fieldcraft-volume.py');v=importlib.util.module_from_spec(spec);spec.loader.exec_module(v)
sha=lambda b:hashlib.sha256(b).hexdigest()
with zipfile.ZipFile(model) as z:
    manifest=json.loads(z.read('fieldcraft.json'));data=z.read('mesh.bin');part=manifest['parts']['mesh.bin']
    if manifest['format']!='fieldcraft/1' or len(data)!=part['bytes'] or sha(data)!=part['sha256']:raise ValueError('mesh archive invalid')
r=v.Reader(data)
if r.take(8)!=b'MCMESH01':raise ValueError('unsupported mesh')
nn,ne,ng,nt,nnt=r.read('5Q')
if not 0<nn<=2_000_000 or not 0<ne<=2_000_000 or nt>ne or nnt>nn:raise ValueError('mesh size')
nodes={}
for _ in range(nn):
    lab,x,y,z=r.read('I3d')
    if lab in nodes or not all(math.isfinite(t) for t in (x,y,z)):raise ValueError('invalid node')
    nodes[lab]=(x,y,z)
elements={}
for _ in range(ne):
    lab,kind=r.read('IB');conn=r.read('8I')
    if kind!=10 or lab in elements or len(set(conn))!=8 or any(n not in nodes for n in conn):raise ValueError('invalid element')
    elements[lab]=conn
entities=[]
for _ in range(ng):
    kind=r.read('B')[0]
    if kind not in (0,1,2,3):raise ValueError('invalid entity')
    body=r.name();name=r.name() if kind else None;entities.append((kind,body,name))
face_tags=collections.defaultdict(list)
for _ in range(nt):
    element,region=r.read('II')
    if element not in elements or (region!=0xffffffff and region>=len(entities)):raise ValueError('invalid region')
    for typ in ('face','edge'):
        count=r.read('B')[0]
        for __ in range(count):
            number,tag=r.read('BI')
            if tag>=len(entities):raise ValueError('invalid tag')
            if typ=='face':
                if not 1<=number<=6:raise ValueError('invalid face number')
                face_tags[(element,number)].append(entities[tag])
for _ in range(nnt):
    node,tag=r.read('II')
    if node not in nodes or tag>=len(entities):raise ValueError('invalid node tag')
if r.i!=len(r.b):raise ValueError('trailing mesh bytes')
inc=collections.Counter()
for conn in elements.values():
    for face in v.faces:inc[tuple(sorted(conn[i] for i in face))]+=1
reference=json.loads(ref.read_bytes())
if sha(source.read_bytes())!=reference['source_sha256']:raise ValueError('source identity mismatch')
targets={'support':'F2:bottom','load':'F2:side:a'};regions={}
for key,target in targets.items():
    selected=[];conflicting=0;nonexterior=0;repeated=0
    for (elem,number),tags in face_tags.items():
        matching=[t for t in tags if t[0]==1 and t[2]==target]
        if not matching:continue
        if len(matching)!=1:repeated+=1
        if any(t[0]==1 and t[2]!=target for t in tags):conflicting+=1
        ids=tuple(elements[elem][i] for i in v.faces[number-1]);count=inc[tuple(sorted(ids))]
        if count!=1:nonexterior+=1
        selected.append(ids)
    if not selected:raise ValueError('target has no tagged faces')
    area=0.;first=[0.,0.,0.]
    for ids in selected:
        for _,p,w in v.gauss([nodes[n] for n in ids]):
            area+=w
            for i in range(3):first[i]+=p[i]*w
    centroid=[x/area for x in first];src=reference['regions'][key]['source'];moment=v.cross([x/1000 for x in centroid],[0,-10,0]);expected=reference['regions'][key]['source_force_moment_nm'];moment_error=v.norm([a-b for a,b in zip(moment,expected)])/v.norm(expected)
    regions[key]={'target':target,'tagged_faces':len(selected),'conflicting_face_tags':conflicting,'repeated_target_tags':repeated,'nonexterior_tagged_faces':nonexterior,'mesh_area_mm2':area,'source_area_mm2':src['area_mm2'],'relative_area_difference':abs(area-src['area_mm2'])/src['area_mm2'],'mesh_centroid_mm':centroid,'source_centroid_mm':src['centroid_mm'],'uniform_force_n':[0,-10,0],'uniform_moment_nm':moment,'source_moment_nm':expected,'moment_relative_error':moment_error}
report={'model_sha256':sha(model.read_bytes()),'mesh_sha256':sha(data),'source_sha256':sha(source.read_bytes()),'face_map_sha256':sha(face_map.read_bytes()),'source_reference_sha256':sha(ref.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'regions':regions,'moment_gate_relative_tolerance':1e-6,'load_moment_gate_pass':regions['load']['moment_relative_error']<=1e-6,'qualification':'research_only_unqualified','limitations':['source triangulation is an approximate reference rather than exact CAD truth','area and centroid cannot establish complete region coverage or surface distance','load moment assumes uniform traction; no assembled nodal load or support DOF check','independent element quality, physical material calibration and refinement are not established']}
if __name__ == "__main__":
    (out/'fieldcraft-native-six-boundary.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
