#!/usr/bin/env python3
"""Independent FieldCraft entity/tag and captured 3MF tag reader comparison."""
import hashlib,json,struct
from collections import Counter,defaultdict
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';READER=ROOT/'scripts/audit-surface-source-readers.py'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
source=READER.read_text().split("report={'script_sha256'",1)
if len(source)!=2:raise ValueError('reader layout changed')
ns={'__file__':str(READER),'__name__':'reader_audit_import'};exec(compile(source[0],str(READER),'exec'),ns)
data=ns['data'];offset=ns['offset'];base=ns['base'];nn=ns['node_count'];ne=ns['cell_count'];nodes=ns['nodes'];faces=ns['faces'];incidence=ns['incidence']
_,_,entity_count,tag_count,node_tag_count=struct.unpack_from('<5Q',data,8)
if entity_count>100000 or tag_count>ne or node_tag_count>nn:raise ValueError('record cap')
def take(fmt):
    global offset
    obj=struct.unpack_from('<'+fmt,data,offset);offset+=struct.calcsize('<'+fmt);return obj
def name():
    global offset
    length=take('H')[0];b=data[offset:offset+length]
    if len(b)!=length:raise ValueError('truncated name')
    offset+=length;return b.decode('utf8')
entities=[]
for _ in range(entity_count):
    kind=take('B')[0]
    if kind not in (0,1,2,3):raise ValueError('entity kind')
    body=name();label=name() if kind else None;entities.append((kind,body,label))
cell_by_label={}
off=48+nn*28
for _ in range(ne):
    label,kind,*conn=struct.unpack_from('<IB8I',data,off);off+=37;cell_by_label[label]=conn
face_tags=defaultdict(list);edge_records=0
for _ in range(tag_count):
    element,region=take('II')
    if element not in cell_by_label or (region!=0xffffffff and region>=entity_count):raise ValueError('invalid tag element/region')
    for typ in ('face','edge'):
        count=take('B')[0]
        for _ in range(count):
            number,tag=take('BI')
            if tag>=entity_count:raise ValueError('tag index')
            if typ=='face':
                if not 1<=number<=6:raise ValueError('face number')
                face_tags[(element,number)].append(entities[tag])
            else:edge_records+=1
for _ in range(node_tag_count):
    node,tag=take('II')
    if node not in nodes or tag>=entity_count:raise ValueError('node tag')
if offset!=len(data):raise ValueError('trailing mesh data')
original=base['mesh']['face_tags']
if dict(face_tags)!=dict(original):raise ValueError('face tags differ')
namespace='https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10'
captured=Counter()
for t in ns['obj'].getElementsByTagNameNS('*','triangle'):
    tag=t.getAttributeNS(namespace,'face')
    if tag:captured[int(tag)]+=1
reference_path=OUT/'tight-native-six-boundary-coverage.json';reference=json.loads(reference_path.read_bytes())
if reference['source_sha256']!=sha(ns['SRC']) or reference['model_sha256']!=sha(ns['MODEL']):raise ValueError('reference identity')
selected={}
for label,face_name,tag in [('support','F2:bottom',0),('load','F2:side:a',1)]:
    found=[]
    for (element,side),values in face_tags.items():
        if any(v[0]==1 and v[2]==face_name for v in values):
            face=tuple(cell_by_label[element][i] for i in faces[side-1]);
            if incidence[tuple(sorted(face))]!=1:raise ValueError('nonexterior region face')
            found.append((element,side))
    if len(found)!=reference['regions'][label]['mesh_quads'] or captured[tag]!=reference['regions'][label]['source_triangles']:raise ValueError('reference tag count mismatch')
    selected[label]={'source_face_tag':tag,'source_triangles':captured[tag],'mesh_face_name':face_name,'mesh_exterior_faces':len(found)}
report={'script_sha256':sha(Path(__file__)),'independent_reader_sha256':sha(READER),'source_sha256':sha(ns['SRC']),'model_sha256':sha(ns['MODEL']),'coverage_receipt_sha256':sha(reference_path),'entities':entity_count,'tagged_element_records':tag_count,'face_tag_assignments':sum(map(len,face_tags.values())),'edge_tag_assignments':edge_records,'node_tag_records':node_tag_count,'all_face_tags_match':True,'trailing_bytes':0,'selected_regions':selected,'qualification':'research_only_unqualified','limitations':['independent reader shares the assumed FieldCraft format','tag and count agreement does not prove CAD naming, area coverage, region correspondence, load or support accuracy','no physical calibration']}
(OUT/'surface-region-tag-reader-audit.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
