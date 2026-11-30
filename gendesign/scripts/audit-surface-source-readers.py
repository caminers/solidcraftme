#!/usr/bin/env python3
"""Independent binary/XML readers cross-check exact surface diagnostic inputs."""
import contextlib,hashlib,io,json,runpy,struct,zipfile
from collections import Counter
from pathlib import Path
from xml.dom import minidom
import numpy as np
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';SRC=OUT/'host-tight-welded.3mf';MODEL=OUT/'fieldcraft-native-six-cell-merged.fieldcraft';RECEIPT=OUT/'whole-surface-exact-adaptive-witness.json'
def sha_bytes(b):return hashlib.sha256(b).hexdigest()
def sha(p):return sha_bytes(p.read_bytes())
with contextlib.redirect_stdout(io.StringIO()):base=runpy.run_path(str(ROOT/'scripts/estimate-surface-patch-upper.py'))
receipt=json.loads(RECEIPT.read_bytes())
if receipt['source_sha256']!=sha(SRC) or receipt['mesh_model_sha256']!=sha(MODEL):raise ValueError('receipt input identity')
with zipfile.ZipFile(SRC) as z:document=minidom.parseString(z.read('3D/3dmodel.model'))
if document.documentElement.getAttribute('unit')!='millimeter':raise ValueError('unexpected unit')
objects=[o for o in document.getElementsByTagNameNS('*','object') if o.getAttribute('id')=='2']
if len(objects)!=1:raise ValueError('object count')
obj=objects[0];vs=[tuple(float(node.getAttribute(k)) for k in ('x','y','z')) for node in obj.getElementsByTagNameNS('*','vertex')]
triangles=np.array([[vs[int(el.getAttribute(k))] for k in ('v1','v2','v3')] for el in obj.getElementsByTagNameNS('*','triangle')],dtype='<f8')
expected=np.asarray(base['triangles'],dtype='<f8')
if triangles.shape!=expected.shape or triangles.tobytes()!=expected.tobytes():raise ValueError('captured triangles differ')
with zipfile.ZipFile(MODEL) as z:
    data=z.read('mesh.bin'); manifest=json.loads(z.read('fieldcraft.json'))
if sha_bytes(data)!=manifest['parts']['mesh.bin']['sha256'] or len(data)!=manifest['parts']['mesh.bin']['bytes']:raise ValueError('mesh digest')
if data[:8]!=b'MCMESH01':raise ValueError('magic')
node_count,cell_count,_,_,_=struct.unpack_from('<5Q',data,8); offset=48
nodes={}
for _ in range(node_count):
    label,x,y,z=struct.unpack_from('<I3d',data,offset);offset+=28
    if label in nodes or not np.isfinite([x,y,z]).all():raise ValueError('invalid node')
    nodes[label]=(x,y,z)
cells=[];labels=set()
for _ in range(cell_count):
    row=struct.unpack_from('<IB8I',data,offset);offset+=37;label,kind,*conn=row
    if label in labels or kind!=10 or len(set(conn))!=8 or any(v not in nodes for v in conn):raise ValueError('invalid cell')
    labels.add(label);cells.append(conn)
faces=((0,3,2,1),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7))
incidence=Counter(tuple(sorted(cell[i] for i in f)) for cell in cells for f in faces)
quads=np.asarray([[nodes[cell[i]] for i in f] for cell in cells for f in faces if incidence[tuple(sorted(cell[i] for i in f))]==1],dtype='<f8')
expected_quad=np.asarray(base['quads'],dtype='<f8')
if quads.shape!=expected_quad.shape or quads.tobytes()!=expected_quad.tobytes():raise ValueError('exterior quad coordinates differ')
report={'script_sha256':sha(Path(__file__)),'surface_receipt_sha256':sha(RECEIPT),'source_3mf_sha256':sha(SRC),'model_sha256':sha(MODEL),'model_mesh_bin_sha256':sha_bytes(data),'nodes':node_count,'cells':cell_count,'captured_triangles':len(triangles),'exterior_quads':len(quads),'triangle_binary64_bits_match':True,'quad_binary64_bits_match':True,'qualification':'research_only_unqualified','limitations':['independent binary parser covers node and cell sections, not subsequent entity and tag sections','both parsers follow same assumed file format and Hex8 ordering','identity does not establish CAD correspondence, boundary tags, injectivity or calibration']}
(OUT/'surface-source-reader-audit.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
