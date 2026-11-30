#!/usr/bin/env python3
"""Compare tagged host export qualities against a fixture analytic load face."""
import hashlib,importlib.util,json,math,zipfile,xml.etree.ElementTree as ET
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks'
spec=importlib.util.spec_from_file_location('face_compare',root/'scripts/compare-fieldcraft-faces.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
analytic=json.loads((out/'analytic-load-face-comparison.json').read_bytes());target=analytic['analytic_centroid_mm'];moment=analytic['analytic_moment_nm'];area=analytic['analytic_area_mm2'];reports=[]
for name in ('standard','fine','finest'):
    path=out/f'host-quality-{name}.3mf'
    with zipfile.ZipFile(path) as z:xml=ET.fromstring(z.read('3D/3dmodel.model'))
    if xml.get('unit')!='millimeter':raise ValueError('unexpected units')
    objects=[o for o in xml.iter() if o.tag.endswith('object') and o.get('id')=='2']
    if len(objects)!=1:raise ValueError('object identity')
    obj=objects[0];verts=[tuple(float(v.get(k)) for k in ('x','y','z')) for v in obj.iter() if v.tag.endswith('vertex')];tris=[];tags=set()
    for t in obj.iter():
        if not t.tag.endswith('triangle'):continue
        tag=t.get('{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face')
        if tag is None:raise ValueError('untagged triangle')
        tags.add(int(tag))
        if int(tag)==1:tris.append([verts[int(t.get(k))] for k in ('v1','v2','v3')])
    if tags!=set(range(13)):raise ValueError('unexpected tag set')
    properties=m.properties(tris);centroid=properties['centroid_mm'];torque=m.cross([x/1000 for x in centroid],[0,-10,0]);err=m.norm(m.sub(torque,moment))/m.norm(moment)
    reports.append({'quality':name,'sha256':sha(path),'bytes':path.stat().st_size,'all_tags':sorted(tags),'load_triangles':len(tris),'area_mm2':properties['area_mm2'],'area_relative_error':abs(properties['area_mm2']-area)/area,'centroid_mm':centroid,'centroid_distance_mm':m.norm(m.sub(centroid,target)),'moment_relative_error':err,'moment_gate_pass':err<=1e-6})
result={'source_sha256':sha(root/'outputs/stage1-acceptance-host/exact-export/source.solidcraft'),'analytic_reference_sha256':sha(out/'analytic-load-face-comparison.json'),'probe_source_sha256':sha(root/'integrations/fieldcraft/examples/host_export_qualities.rs'),'script_sha256':sha(Path(__file__)),'relative_moment_tolerance':1e-6,'exports':reports,'qualification':'research_only_unqualified','limitations':['analytic reference assumes the recorded native feature sequence','host exported from same CAD kernel; no independent B-rep validation','face-map accuracy, manifoldness, geometry quality and load transfer not qualified','no host integration changes or physical calibration']}
(out/'host-export-quality-comparison.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
