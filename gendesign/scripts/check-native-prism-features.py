#!/usr/bin/env python3
"""Independently compare a bounded native rectangle extrusion to tagged capture/mesh."""
import argparse
from decimal import Decimal
from fractions import Fraction as F
import hashlib
import importlib.util
import itertools
import json
import math
from pathlib import Path
import re
import xml.etree.ElementTree as ET
import zipfile

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('parsed_prism', ROOT/'scripts/check-prism-surface-equivalence.py')
parsed_prism = importlib.util.module_from_spec(spec)
spec.loader.exec_module(parsed_prism)
NS = '{http://schemas.microsoft.com/3dmanufacturing/core/2015/02}'
FT = '{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}'


def require(ok, message):
    if not ok:
        raise ValueError(message)


def unique(pairs):
    result = {}
    for k, v in pairs:
        require(k not in result, 'duplicate JSON key')
        result[k] = v
    return result


def load_json(raw):
    def bad_constant(value):
        raise ValueError('nonfinite JSON constant: ' + value)
    return json.loads(raw, object_pairs_hook=unique, parse_float=Decimal, parse_constant=bad_constant)


def rational(value, native=False):
    require(isinstance(value, (int, float, Decimal)) and not isinstance(value, bool), 'numeric literal required')
    number = Decimal(str(value))
    require(number.is_finite() and abs(number) <= 1_000_000 and abs(number.as_tuple().exponent) <= 18,
            'unsupported numeric range/precision')
    result = F(number)
    if native:
        require(result == F.from_float(float(number)), 'native literal is not exactly binary64 representable')
    return result


def fields(value, allowed, required):
    require(isinstance(value, dict) and set(required) <= set(value) <= set(allowed), 'unsupported/missing native fields')


def native_faces(document):
    fields(document, ('gendesign_study','format','format_pending','name','units','params','features','next_id','next_component_color_index'),
           ('gendesign_study','format','units','params','features'))
    require(document['format'] == 'solidcraft/42' and document['units'] == 'mm' and document['params'] == [], 'unsupported native version/units/parameters')
    pending = document.get('format_pending', [])
    require(isinstance(pending, list) and all(isinstance(x,str) for x in pending) and len(pending) == len(set(pending)) and set(pending) <= {'generative-study','linked-body-properties'}, 'unsupported pending format')
    features = document['features']
    require(isinstance(features, list) and len(features) == 2, 'one sketch and one extrusion required')
    sketch, extrude = features
    fields(sketch, ('id','name','suppressed','type','plane','sketch'), ('id','suppressed','type','plane','sketch'))
    fields(extrude, ('id','name','suppressed','body_names','param_names','type','sketch','profiles','extent','operation'),
           ('id','suppressed','body_names','type','sketch','profiles','extent','operation'))
    require(all(isinstance(f['id'], int) and not isinstance(f['id'], bool) and 0 < f['id'] < 2**53 and f['suppressed'] is False for f in features), 'invalid/suppressed feature')
    require(type(extrude['sketch']) is int and sketch['id'] != extrude['id'] and sketch['type'] == 'sketch' and extrude['type'] == 'extrude' and extrude['sketch'] == sketch['id'], 'wrong feature types/reference')
    require(sketch['plane'] == {'type':'origin','name':'XY'} and extrude['profiles'] == {'type':'all'} and extrude['operation'] == 'new_body', 'unsupported plane/profile/operation')
    names = extrude['body_names']
    require(isinstance(names,list) and len(names)==1 and isinstance(names[0],str) and 0 < len(names[0]) <= 128, 'one named body required')
    extent = extrude['extent']
    fields(extent, ('distance','convention','direction'), ('distance','convention','direction'))
    require(extent['convention'] == 'total_distance' and extent['direction'] == 'positive' and isinstance(extent['distance'],str), 'unsupported extrusion extent')
    match = re.fullmatch(r'([+]?(?:\d+(?:\.\d*)?|\.\d+)) mm', extent['distance'])
    require(match is not None, 'explicit positive millimetre distance required')
    height = rational(Decimal(match.group(1)), native=True)
    require(height > 0, 'positive distance required')
    data = sketch['sketch']
    fields(data, ('points','curves','constraints','counters'), ('points','curves','constraints'))
    require(isinstance(data['points'],list) and 4 <= len(data['points']) <= 8 and isinstance(data['curves'],list) and len(data['curves']) == 4, 'bounded four-edge profile required')
    points, ids = [], set()
    for p in data['points']:
        fields(p, ('id','pos','fixed'), ('id','pos','fixed'))
        require(isinstance(p['id'],str) and p['id'] not in ids and isinstance(p['fixed'],bool) and isinstance(p['pos'],list) and len(p['pos'])==2, 'invalid native point')
        ids.add(p['id']);points.append(tuple(rational(x,native=True) for x in p['pos']))
    used, edges, curve_ids = set(), [], set()
    for c in data['curves']:
        fields(c, ('id','type','a','b','construction'), ('id','type','a','b','construction'))
        require(c['type']=='line' and c['construction'] is False and isinstance(c['id'],str) and re.fullmatch(r'[A-Za-z][A-Za-z0-9_.-]{0,31}',c['id']) and c['id'] not in curve_ids, 'unsupported/ambiguous curve')
        require(all(isinstance(c[k],int) and not isinstance(c[k],bool) and 0 <= c[k] < len(points) for k in ('a','b')) and c['a']!=c['b'], 'invalid point reference')
        used.update((c['a'],c['b']));edges.append((c['id'],c['a'],c['b']));curve_ids.add(c['id'])
    require(len(used)==4 and len({points[i] for i in used})==4, 'four distinct profile corners required')
    bounds = [(min(points[i][a] for i in used), max(points[i][a] for i in used)) for a in range(2)]
    require(all(lo < hi for lo,hi in bounds) and {points[i] for i in used}==set(itertools.product(*bounds)), 'profile is not a rectangle')
    degree = {i:0 for i in used};edge_sets=set()
    for _,a,b in edges:
        require(sum(points[a][k] != points[b][k] for k in (0,1))==1, 'diagonal/nonrectangular edge')
        key=frozenset((a,b));require(key not in edge_sets,'duplicate profile edge');edge_sets.add(key);degree[a]+=1;degree[b]+=1
    require(all(n==2 for n in degree.values()), 'profile perimeter is not complete')
    constraints=data['constraints'];require(isinstance(constraints,list) and len(constraints)<=8,'constraint limit')
    constraint_ids=set();coincident=set()
    for c in constraints:
        fields(c, ('id','type','p','q'), ('id','type','p','q'))
        require(c['type']=='coincident' and isinstance(c['id'],str) and c['id'] not in constraint_ids,'unsupported constraint')
        require(all(isinstance(c[k],int) and not isinstance(c[k],bool) and 0 <= c[k] < len(points) for k in ('p','q')),'invalid constraint index')
        require(c['p']!=c['q'] and points[c['p']]==points[c['q']], 'constraint is not exactly satisfied by stored coordinates')
        constraint_ids.add(c['id']);coincident.add(frozenset((c['p'],c['q'])))
    for i,p in enumerate(data['points']):
        if i not in used:
            require(p['id']=='origin' and p['fixed'] is True and points[i]==(0,0) and any(frozenset((i,j)) in coincident for j in used), 'unsupported unused sketch point')
    prefix=f"F{extrude['id']}:";corners=set(itertools.product(*bounds));faces={}
    faces[prefix+'start']={(*p,F(0)) for p in corners};faces[prefix+'top']={(*p,height) for p in corners}
    for curve,a,b in edges:faces[prefix+'side:'+curve]={(*points[i],z) for i in (a,b) for z in (F(0),height)}
    return names[0], {name:{tuple(v/1000 for v in p) for p in corners} for name,corners in faces.items()}


def certify(document, face_map, vertices, triangles, tags, object_id, mesh):
    body, faces=native_faces(document)
    geometry=parsed_prism.certify(vertices,triangles,mesh)
    require(set(vertices)==set().union(*faces.values()), 'native feature vertices differ from captured surface')
    require(set(face_map)<={'schema_version','bindings','tessellation'},'unsupported face-map fields')
    require(face_map.get('schema_version')==1 and isinstance(face_map.get('bindings'),list) and len(face_map['bindings'])==6, 'six face-map bindings required')
    bindings={};indices=set()
    for b in face_map['bindings']:
        require(set(b)=={'area_mm2','body','exact','face','face_index','object_id'}, 'unsupported binding fields')
        require(b['body']==body and b['exact'] is True and type(b['object_id']) is int and type(object_id) is int and b['object_id']==object_id and isinstance(b['face_index'],int) and not isinstance(b['face_index'],bool) and 0<=b['face_index']<6, 'wrong body/object/exact face identity')
        require(b['face'] in faces and b['face'] not in bindings and b['face_index'] not in indices,'missing/ambiguous native face')
        bindings[b['face']]=b;indices.add(b['face_index'])
    require(set(bindings)==set(faces) and indices==set(range(6)) and len(tags)==len(triangles), 'incomplete tagged native faces')
    for name,corners in faces.items():
        selected=[{vertices[i] for i in t} for t,tag in zip(triangles,tags) if tag==bindings[name]['face_index']]
        require(len(selected)==2 and selected[0]|selected[1]==corners, 'native face name points to a different surface patch')
        fixed=[a for a in range(3) if len({p[a] for p in corners})==1];require(len(fixed)==1,'invalid native rectangle')
        area=F(1)
        for a in range(3):
            if a!=fixed[0]:area*=max(p[a] for p in corners)-min(p[a] for p in corners)
        require(rational(bindings[name]['area_mm2'])==area*1_000_000,'reported native face area differs')
    study=document['gendesign_study'];require(isinstance(study,dict) and isinstance(study.get('regions'),list),'native study regions required')
    region_names=set()
    for region in study['regions']:
        require(region.get('body')==body and region.get('face') in faces and isinstance(region.get('name'),str) and 0<len(region['name'])<=128 and region['name'] not in region_names,'unresolved/ambiguous selected native face')
        region_names.add(region['name'])
    return {'status':'exact_declared_native_prism_capture_mesh_match','analysis_admitted':False,'body':body,'native_face_names':sorted(faces),'selected_region_names':sorted(region_names),'native_feature_to_surface_upper_m':0,'surface_to_native_feature_upper_m':0,'geometry':geometry,'limitations':['explicit rectangle/extrusion grammar only; arbitrary native geometry remains unqualified','ideal declared feature semantics and exact parsed representations; not formal certification of the CAD kernel','stored coincident constraints already satisfied; general constraint solving and expression evaluation unsupported','local digest integrity is not authenticated authorship, executed host identity or physical applicability','this proof does not admit an engineering job or qualify the complete Stage 2 geometry domain']}


def tagged_surface(path,object_id,body):
    with zipfile.ZipFile(path) as archive:
        require(archive.namelist().count('3D/3dmodel.model')==1,'duplicate/missing model XML')
        entry=archive.getinfo('3D/3dmodel.model');require(entry.file_size<=1024*1024,'XML limit')
        xml=archive.read(entry)
    require(b'<!DOCTYPE' not in xml.upper() and b'<!ENTITY' not in xml.upper(),'DTD/entities unsupported')
    root=ET.fromstring(xml);require(root.tag==NS+'model' and root.get('unit')=='millimeter' and set(root.attrib)<={'unit','{http://www.w3.org/XML/1998/namespace}lang'},'unsupported 3MF root/units')
    require(all(x.tag in (NS+'metadata',NS+'resources',NS+'build') for x in root) and len(root.findall(NS+'resources'))==len(root.findall(NS+'build'))==1,'unsupported/duplicate root sections')
    require(all(x.tag==NS+'object' for x in root.find(NS+'resources')) and all(x.tag==NS+'item' for x in root.find(NS+'build')),'unsupported resource/build contents')
    objects=root.findall(NS+'resources/'+NS+'object');items=root.findall(NS+'build/'+NS+'item')
    require(len(objects)==len(items)==1 and items[0].attrib=={'objectid':str(object_id)},'one untransformed direct build object required')
    obj=objects[0];require(obj.attrib=={'id':str(object_id),'type':'model','name':body,FT+'faces':'6'} and [x.tag for x in obj]==[NS+'mesh'],'wrong native object/unsupported components')
    node=obj.find(NS+'mesh');require(sorted(x.tag for x in node)==sorted([NS+'vertices',NS+'triangles']),'unsupported/duplicate mesh sections')
    require(all(x.tag==NS+'vertex' for x in node.find(NS+'vertices')) and all(x.tag==NS+'triangle' for x in node.find(NS+'triangles')),'unsupported mesh contents')
    vs=node.findall(NS+'vertices/'+NS+'vertex');ts=node.findall(NS+'triangles/'+NS+'triangle');require(len(vs)==8 and len(ts)==12,'eight corners/twelve triangles required')
    require(all(set(v.attrib)=={'x','y','z'} for v in vs) and all(set(t.attrib)=={'v1','v2','v3',FT+'face'} for t in ts),'unsupported vertex/triangle attributes')
    vertices=[tuple(rational(Decimal(v.get(a)))/1000 for a in ('x','y','z')) for v in vs]
    triangles=[tuple(int(t.get(a)) for a in ('v1','v2','v3')) for t in ts];tags=[int(t.get(FT+'face')) for t in ts]
    require(all(0<=t<6 for t in tags),'invalid triangle tag');return vertices,triangles,tags


def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--bundle',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args();require(not a.output.exists(),'output exists')
    require((a.bundle/'manifest.json').stat().st_size<=2*1024*1024,'manifest limit');manifest=load_json((a.bundle/'manifest.json').read_bytes());rev=manifest['revision'];paths={}
    require(rev['source_units']=='millimeter' and rev['source_to_analysis_scale']==Decimal('0.001') and rev['analysis_units']=='m,kg,s,N,Pa,K; right-handed Z-up','unsupported revision units/scale')
    for key,limit in (('source',8*1024*1024),('surface',2*1024*1024),('face_map',1024*1024)):
        item=rev[key];digest=item['digest'];require(isinstance(digest,str) and re.fullmatch('[0-9a-f]{64}',digest),'invalid blob digest');path=a.bundle/'blobs'/digest
        require(not path.is_symlink() and not path.parent.is_symlink() and path.is_file() and path.stat().st_size==item['bytes']<=limit and sha(path)==digest,'blob identity/limit mismatch');paths[key]=path
    document=load_json(paths['source'].read_bytes());require(rev['study']==document['gendesign_study'],'native/revision study mismatch');face_map=load_json(paths['face_map'].read_bytes());body,_=native_faces(document);objects={b['object_id'] for b in face_map['bindings']};require(len(objects)==1,'one bound object required');object_id=next(iter(objects));vertices,triangles,tags=tagged_surface(paths['surface'],object_id,body)
    mesh_path=a.bundle/'worker/case-000/mesh.json';require(mesh_path.is_file() and mesh_path.stat().st_size<=32*1024*1024,'bounded worker mesh required');mesh=json.loads(mesh_path.read_bytes(),object_pairs_hook=unique)
    digest=manifest['base_input_sha256'];require(isinstance(digest,str) and re.fullmatch('[0-9a-f]{64}',digest),'invalid frozen input digest');base_path=a.bundle/'blobs'/digest
    require(not base_path.is_symlink() and base_path.is_file() and base_path.stat().st_size<=32*1024*1024 and sha(base_path)==digest,'frozen input identity/limit mismatch')
    frozen=json.loads(base_path.read_bytes(),object_pairs_hook=unique)
    require(frozen['revision_id']==rev['revision_id'] and frozen['source_surface_sha256']==rev['surface']['digest'],'frozen input capture mismatch')
    require(frozen['study']['mesh']==mesh,'frozen/worker mesh mismatch');paths['base_input']=base_path
    result=certify(document,face_map,vertices,triangles,tags,object_id,mesh);result.update(bundle_manifest_sha256=sha(a.bundle/'manifest.json'),revision_id=rev['revision_id'],host_commit_claim=rev['host_commit'],input_sha256={k:sha(v) for k,v in paths.items()},mesh_sha256=sha(mesh_path),script_sha256=sha(Path(__file__)),parsed_surface_checker_sha256=sha(ROOT/'scripts/check-prism-surface-equivalence.py'),specification_sha256=sha(ROOT/'docs/benchmarks/native-prism-feature-check.md'))
    with a.output.open('x') as stream:stream.write(json.dumps(result,indent=2)+'\n')
    print(json.dumps({'status':result['status'],'faces':len(result['native_face_names']),'cells':result['geometry']['cells']}))


if __name__=='__main__':main()
