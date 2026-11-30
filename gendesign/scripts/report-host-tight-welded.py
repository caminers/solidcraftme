#!/usr/bin/env python3
"""Record tagged raw 3MF load-face comparison and independent surface refusal."""
import hashlib,importlib.util,json,math,zipfile,xml.etree.ElementTree as ET
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks';path=out/'host-tight-welded.3mf';ref=out/'analytic-load-face-comparison.json'
spec=importlib.util.spec_from_file_location('face_compare',root/'scripts/compare-fieldcraft-faces.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
with zipfile.ZipFile(path) as z:xml=ET.fromstring(z.read('3D/3dmodel.model'))
if xml.get('unit')!='millimeter':raise ValueError('wrong units')
objects=[x for x in xml.iter() if x.tag.endswith('object') and x.get('id')=='2']
if len(objects)!=1:raise ValueError('object identity')
obj=objects[0];vertices=[tuple(float(v.get(k)) for k in ('x','y','z')) for v in obj.iter() if v.tag.endswith('vertex')];tris=[];tags=set()
for e in obj.iter():
    if not e.tag.endswith('triangle'):continue
    tag=e.get('{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face')
    if tag is None:raise ValueError('missing triangle tag')
    tag=int(tag);tags.add(tag)
    if tag==1:tris.append([vertices[int(e.get(k))] for k in ('v1','v2','v3')])
if tags!=set(range(13)):raise ValueError('unexpected tag set')
props=m.properties(tris);expected=json.loads(ref.read_bytes());moment=m.cross([x/1000 for x in props['centroid_mm']],[0,-10,0]);err=m.norm(m.sub(moment,expected['analytic_moment_nm']))/m.norm(expected['analytic_moment_nm'])
status=int(Path('/tmp/host-tight-welded-inspection.status').read_text());stderr=Path('/tmp/host-tight-welded-inspection.stderr').read_text()
if status!=0:raise ValueError('surface inspector refused: '+stderr)
inspection=json.loads(Path('/tmp/host-tight-welded-inspection.json').read_text())
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
result={'source_sha256':sha(root/'outputs/stage1-acceptance-host/exact-export/source.solidcraft'),'3mf_sha256':sha(path),'probe_sha256':sha(root/'integrations/fieldcraft/examples/host_tight_welded_3mf.rs'),'host_threemf_sha256':sha(root/'.work/solidcraft/crates/io/src/threemf.rs'),'adapted_threemf_sha256':sha(Path('/tmp/fieldcraft-host-compat-probe/crates/geometry/examples/support/host_threemf.rs')),'inspector_sha256':sha(root/'target/debug/examples/inspect_surface'),'reference_sha256':sha(ref),'script_sha256':sha(Path(__file__)),'quality_mm':0.00025,'tagged_weld':'pinned_host_function_with_quick_xml_alias','load_triangles':len(tris),'face_tags':sorted(tags),'load_area_mm2':props['area_mm2'],'load_centroid_mm':props['centroid_mm'],'moment_relative_error':err,'moment_gate_pass':err<=1e-6,'surface_inspection_status':'passed_incidence_checks','surface_inspection':inspection,'qualification':'research_only_unqualified','limitations':['surface inspector does not check self-intersection or prove geometry fidelity','analytic reference is fixture-specific and assumes recorded feature sequence','no independent CAD face identity or load-transfer qualification']}
(out/'host-tight-welded-comparison.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
