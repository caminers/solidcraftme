#!/usr/bin/env python3
"""Check a research VTK export against a retained synthetic bundle."""
import hashlib
import json
import shutil
import struct
import subprocess
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
BUNDLE=ROOT/'outputs/stage2-benchmarks/cuboid-single-revision-refinement-final-20261027/bundle-8'
CLI=ROOT/'target/debug/gendesign'
OUT=ROOT/'outputs/stage2-benchmarks/cuboid-displacement-vtu-20261027.vtu'
RECEIPT=ROOT/'outputs/stage2-benchmarks/cuboid-displacement-vtu-check-20261027.json'
sha=lambda b:hashlib.sha256(b).hexdigest()
if OUT.exists() or RECEIPT.exists():raise ValueError('DESTINATION_EXISTS')
def run(bundle,path):return subprocess.run([str(CLI),'export-research-displacement-vtu',str(bundle),'service',str(path)],capture_output=True,text=True,timeout=120)
p=run(BUNDLE,OUT)
if p.returncode:raise ValueError(p.stderr)
report=json.loads(p.stdout);xml=ET.parse(OUT);piece=xml.find('./UnstructuredGrid/Piece')
if piece is None or report['analysis_admitted'] is not False:raise ValueError('VTK_SCOPE')
worker=BUNDLE/'worker/case-000';mesh=json.loads((worker/'mesh.json').read_bytes());field=json.loads((worker/'displacement.manifest.json').read_bytes());u=[]
for i,c in enumerate(field['chunks']):
    raw=(worker/f'displacement-{i:06}.bin').read_bytes()
    if sha(raw)!=c['sha256'] or len(raw)!=c['bytes']:raise ValueError('CHUNK')
    u.extend(x[0] for x in struct.iter_unpack('<d',raw))
def values(path,typ):
    node=piece.find(path)
    if node is None or node.text is None:raise ValueError('MISSING_ARRAY')
    return [typ(x) for x in node.text.split()]
assert int(piece.attrib['NumberOfPoints'])==len(mesh['nodes_m']) and int(piece.attrib['NumberOfCells'])==len(mesh['cells'])
assert values('./Points/DataArray',float)==[v for p in mesh['nodes_m'] for v in p]
assert values('./Cells/DataArray[@Name="connectivity"]',int)==[v for cell in mesh['cells'] for v in cell]
assert values('./Cells/DataArray[@Name="offsets"]',int)==list(range(8,8*(len(mesh['cells'])+1),8))
assert values('./Cells/DataArray[@Name="types"]',int)==[12]*len(mesh['cells'])
assert values('./PointData/DataArray[@Name="displacement_m"]',float)==u
assert report['output_sha256']==sha(OUT.read_bytes())
before=sha(OUT.read_bytes());assert run(BUNDLE,OUT).returncode!=0 and sha(OUT.read_bytes())==before
with tempfile.TemporaryDirectory(prefix='vtu-corruption-',dir=ROOT/'.work') as td:
    copy=Path(td)/'bundle';shutil.copytree(BUNDLE,copy);chunk=copy/'worker/case-000/displacement-000000.bin';data=bytearray(chunk.read_bytes());data[0]^=1;chunk.write_bytes(data)
    dest=Path(td)/'bad.vtu';bad=run(copy,dest);assert bad.returncode!=0 and not dest.exists()
receipt={'status':'passed','visualization_sha256':before,'bundle_manifest_sha256':sha((BUNDLE/'manifest.json').read_bytes()),'cli_sha256':sha(CLI.read_bytes()),'test_sha256':sha(Path(__file__).read_bytes()),'spec_sha256':sha((ROOT/'docs/benchmarks/stage-2-numerics.md').read_bytes()),'points':len(mesh['nodes_m']),'cells':len(mesh['cells']),'exact_binary64_roundtrip':True,'existing_destination_refused':True,'corrupt_bundle_refused':True,'limitations':['synthetic Hex8 bundle only; no external viewer or tetrahedral lifecycle checked','stored displacements on original mesh; not a qualified physical prediction']}
with RECEIPT.open('x') as f:json.dump(receipt,f,indent=2);f.write('\n')
print(json.dumps(receipt,indent=2))
