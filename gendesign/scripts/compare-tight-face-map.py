#!/usr/bin/env python3
"""Compare captured named face-map areas with tight tagged source-surface areas."""
import hashlib,json,math
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks'
face_map=root/'outputs/stage1-acceptance-host/exact-export/face-map.json'
native=out/'native-tight-face-raw.json';inspection=out/'host-tight-welded-inspection.json';model=out/'host-tight-welded.3mf'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
face=json.loads(face_map.read_bytes());names=json.loads(native.read_bytes())['all_faces'];ins=json.loads(inspection.read_bytes());areas=ins['area_by_face_m2']
if face['schema_version']!=1 or len(face['bindings'])!=len(names) or len(set(names))!=len(names):raise ValueError('invalid face list')
seen=set();rows=[]
for entry in face['bindings']:
    index=entry['face_index'];name=entry['face']
    if not isinstance(index,int) or index in seen or not 0<=index<len(names) or names[index]!=name or entry['body']!='Bracket' or entry['object_id']!=2 or entry['exact'] is not True:raise ValueError('face identity mismatch')
    seen.add(index);capture=entry['area_mm2'];tight=areas.get(str(index));
    if tight is None or not math.isfinite(tight) or tight<=0 or not math.isfinite(capture) or capture<=0:raise ValueError('invalid area')
    tight*=1e6;rows.append({'index':index,'face':name,'captured_face_map_area_mm2':capture,'tight_surface_area_mm2':tight,'relative_area_difference':abs(capture-tight)/tight})
if seen!=set(range(len(names))) or set(areas)!=set(map(str,seen)):raise ValueError('missing or extra faces')
rows.sort(key=lambda row:row['index'])
report={'face_map_sha256':sha(face_map),'native_face_names_sha256':sha(native),'inspector_receipt_sha256':sha(inspection),'3mf_sha256':sha(model),'script_sha256':sha(Path(__file__)),'matched_faces':len(rows),'max_relative_area_difference':max(r['relative_area_difference'] for r in rows),'faces':rows,'qualification':'research_only_unqualified','limitations':['captured and tight areas use the same host geometry kernel','matching names and areas do not prove geometric patch coverage or persistent identity','self-intersection not checked; no analytic or CAD tolerance declared for all faces']}
(out/'tight-face-map-comparison.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
