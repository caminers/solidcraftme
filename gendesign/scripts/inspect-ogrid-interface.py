#!/usr/bin/env python3
"""Independently inspect face incidence at the mirrored two-cell interface.

This does not establish geometric fidelity to CAD or check interfaces to other cells.
"""
import argparse
import collections
import hashlib
import importlib.util
import json
import math
import zipfile
from pathlib import Path
spec = importlib.util.spec_from_file_location("fieldcraft_volume", Path(__file__).with_name("inspect-fieldcraft-volume.py"))
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)
Reader, faces = module.Reader, module.faces

ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--model', type=Path, default=ROOT / 'outputs/stage2-benchmarks/fieldcraft-native-ogrid-mirror.fieldcraft')
parser.add_argument('--output', type=Path, default=ROOT / 'outputs/stage2-benchmarks/fieldcraft-native-ogrid-interface.json')
parser.add_argument('--axis', choices=('x','y','z'), default='y')
parser.add_argument('--value', type=float, default=-30.0)
parser.add_argument('--rectangle', type=float, nargs=4, metavar=('UMIN','UMAX','VMIN','VMAX'))
parser.add_argument('--export-plane', type=Path)
args = parser.parse_args()
MODEL, OUT = args.model, args.output
axis = {'x':0, 'y':1, 'z':2}[args.axis]
sha = lambda b: hashlib.sha256(b).hexdigest()
with zipfile.ZipFile(MODEL) as archive:
    manifest = json.loads(archive.read('fieldcraft.json'))
    if manifest['format'] != 'fieldcraft/1': raise ValueError('unsupported model')
    data = archive.read('mesh.bin')
    entry = manifest['parts']['mesh.bin']
    if len(data) != entry['bytes'] or sha(data) != entry['sha256']: raise ValueError('bad mesh hash')
r = Reader(data)
if r.take(8) != b'MCMESH01': raise ValueError('unsupported mesh')
nn, ne, ng, nt, nnt = r.read('5Q')
if nn > 2000000 or ne > 2000000 or nt > ne or nnt > nn: raise ValueError('size limit')
nodes = {}
for _ in range(nn):
    lab, x, y, z = r.read('I3d')
    if lab in nodes or not all(math.isfinite(v) for v in (x, y, z)): raise ValueError('bad node')
    nodes[lab] = (x, y, z)
elements = {}
for _ in range(ne):
    lab, kind = r.read('IB')
    if kind != 10 or lab in elements: raise ValueError('bad element')
    conn = r.read('8I')
    if len(set(conn)) != 8 or not all(n in nodes for n in conn): raise ValueError('bad connectivity')
    elements[lab] = conn
entities = []
for _ in range(ng):
    kind = r.read('B')[0]
    if kind not in (0,1,2,3): raise ValueError('bad entity')
    body = r.name(); name = r.name() if kind else None
    entities.append((kind,body,name))
regions = {}
for _ in range(nt):
    element, region = r.read('II')
    if element not in elements or (region != 0xffffffff and region >= len(entities)): raise ValueError('bad region')
    if region != 0xffffffff: regions[element] = entities[region]
    for typ in ('face','edge'):
        count = r.read('B')[0]
        for __ in range(count):
            number, tag = r.read('BI')
            if tag >= len(entities): raise ValueError('bad tag')
for _ in range(nnt):
    node, tag = r.read('II')
    if node not in nodes or tag >= len(entities): raise ValueError('bad node tag')
if r.i != len(r.b): raise ValueError('trailing data')
incidence = collections.defaultdict(list)
for element, conn in elements.items():
    for f in faces:
        face = tuple(sorted(conn[i] for i in f))
        if all(abs(nodes[n][axis]-args.value) < 1e-8 for n in face): incidence[face].append(element)
counts = collections.Counter(len(v) for v in incidence.values())
region_pairs = collections.Counter()
for els in incidence.values():
    if len(els) == 2:
        region_pairs[tuple(sorted(str(regions.get(e)) for e in els))] += 1
out = {'model_sha256':sha(MODEL.read_bytes()), 'mesh_sha256':sha(data), 'nodes':nn, 'hex8_elements':ne, 'plane':f'{args.axis}={args.value} mm', 'plane_node_tolerance_mm':1e-8, 'face_incidence_counts':dict(counts), 'region_pairs':[{'regions':p,'faces':n} for p,n in region_pairs.items()], 'all_plane_faces_shared_by_exactly_two_elements':bool(incidence) and all(len(v)==2 for v in incidence.values()), 'limitations':['checks incidence only for element faces whose four nodes lie on the declared plane','does not independently prove CAD geometry coverage, mirrored face tags, element quality, or interfaces to the other cells']}
if args.rectangle is not None:
    coverage_spec = importlib.util.spec_from_file_location('rectangle_coverage', Path(__file__).with_name('rectangle-coverage.py'))
    coverage = importlib.util.module_from_spec(coverage_spec)
    coverage_spec.loader.exec_module(coverage)
    uv = [i for i in range(3) if i != axis]
    out['coverage_script_sha256'] = sha(Path(__file__).with_name('rectangle-coverage.py').read_bytes())
    out['rectangular_coverage'] = coverage.inspect_rectangles(
        [[(nodes[n][uv[0]], nodes[n][uv[1]]) for n in face] for face in incidence], args.rectangle)
    out['rectangle_coordinate_axes'] = ['xyz'[i] for i in uv]
    out['rectangle_and_incidence_pass'] = out['rectangular_coverage']['complete_no_overlap'] and out['all_plane_faces_shared_by_exactly_two_elements']
if args.export_plane:
    ordered = []
    for key, incident in incidence.items():
        conn = elements[incident[0]]
        candidates = [[conn[i] for i in f] for f in faces if tuple(sorted(conn[i] for i in f)) == key]
        if len(candidates) != 1: raise ValueError('ambiguous ordered face')
        ordered.append({'element':incident[0], 'incident_count':len(incident), 'points_mm':[nodes[n] for n in candidates[0]]})
    args.export_plane.write_text(json.dumps({'model_sha256':sha(MODEL.read_bytes()),'axis':args.axis,'value_mm':args.value,'faces':ordered},separators=(',',':'))+'\n')
    out['export_plane_sha256'] = sha(args.export_plane.read_bytes())
out['inspection_script_sha256'] = sha(Path(__file__).read_bytes())
OUT.write_text(json.dumps(out,indent=2)+'\n')
print(json.dumps(out,indent=2))
