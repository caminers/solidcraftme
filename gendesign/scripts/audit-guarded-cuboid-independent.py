#!/usr/bin/env python3
"""Independent rational audit of one guarded synthetic cuboid and boundary load."""
import argparse
import copy
from decimal import Decimal
from fractions import Fraction
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import xml.etree.ElementTree as ET
import zipfile

ROOT = Path(__file__).resolve().parents[1]
BUNDLE = ROOT / 'outputs/stage2-benchmarks/cuboid-complete-guard-20261027/bundle'
SOURCE_AUDIT = ROOT / 'scripts/audit-cuboid-source-analytic.py'
BOUNDARY_AUDIT = ROOT / 'scripts/audit-cuboid-refinement-boundary.py'
# Declared before execution, for this 10 mm cube and 10 N load only.
FORCE_TOL_N = Fraction(1, 10**11)
MOMENT_TOL_NM = Fraction(1, 10**13)

def sha(data):
    return hashlib.sha256(data).hexdigest()

def load_module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module

def parse(data):
    return json.loads(data, parse_float=Decimal)

def blob(digest):
    raw = (BUNDLE / 'blobs' / digest).read_bytes()
    if sha(raw) != digest:
        raise ValueError('BLOB_HASH')
    return raw

def resultant(case, nodes):
    force = [Fraction(0)] * 3
    moment = [Fraction(0)] * 3
    for item in case['forces']:
        p = [Fraction(x) for x in nodes[item['node']]]
        f = [Fraction(x) for x in item['force_n']]
        force = [force[i] + f[i] for i in range(3)]
        moment[0] += p[1]*f[2] - p[2]*f[1]
        moment[1] += p[2]*f[0] - p[0]*f[2]
        moment[2] += p[0]*f[1] - p[1]*f[0]
    return force, moment

def check_resultant(case, nodes):
    f, m = resultant(case, nodes)
    expected_f = [Fraction(0), Fraction(-10), Fraction(0)]
    expected_m = [Fraction(1,20), Fraction(0), Fraction(-1,20)]
    if max(abs(a-b) for a,b in zip(f,expected_f)) > FORCE_TOL_N:
        raise ValueError('FORCE_MISMATCH')
    if max(abs(a-b) for a,b in zip(m,expected_m)) > MOMENT_TOL_NM:
        raise ValueError('MOMENT_MISMATCH')
    return {'force_n':[float(v) for v in f], 'moment_about_origin_nm':[float(v) for v in m],
            'force_error_max_n':float(max(abs(a-b) for a,b in zip(f,expected_f))),
            'moment_error_max_nm':float(max(abs(a-b) for a,b in zip(m,expected_m)))}

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    if args.output.exists():
        raise ValueError('DESTINATION_EXISTS')
    manifest_raw = (BUNDLE / 'manifest.json').read_bytes()
    manifest = parse(manifest_raw); rev = manifest['revision']
    source_raw = blob(rev['source']['digest']); map_raw = blob(rev['face_map']['digest'])
    surface = blob(rev['surface']['digest']); input_raw = blob(manifest['base_input_sha256'])
    source = parse(source_raw); face_map = parse(map_raw); inp = parse(input_raw)
    guard = inp['captured_cuboid_guard']
    if guard['require_complete_boundary_replay'] is not True or sha(bytes(guard['surface_bytes'])) != rev['surface']['digest']:
        raise ValueError('GUARD_IDENTITY')
    with zipfile.ZipFile(io.BytesIO(surface)) as archive:
        model = ET.fromstring(archive.read('3D/3dmodel.model'))
    source_audit = load_module('source_audit', SOURCE_AUDIT)
    boundary_audit = load_module('boundary_audit', BOUNDARY_AUDIT)
    faces = source_audit.validate(source, face_map, model)
    boundary = boundary_audit.audit(manifest, face_map, inp, surface, 2)
    case = inp['study']['cases'][0]; nodes = inp['study']['mesh']['nodes_m']
    balance = check_resultant(case, nodes)
    broken = copy.deepcopy(case)
    broken['forces'][0]['force_n'][1] += Decimal('0.01')
    try:
        check_resultant(broken, nodes)
    except ValueError:
        pass
    else:
        raise ValueError('FORCE_MUTATION_ACCEPTED')
    torque = copy.deepcopy(case)
    torque['forces'][0]['force_n'][1] += Decimal('0.01')
    torque['forces'][2]['force_n'][1] -= Decimal('0.01')
    try:
        check_resultant(torque, nodes)
    except ValueError as error:
        if str(error) != 'MOMENT_MISMATCH':
            raise
    else:
        raise ValueError('FORCE_PRESERVING_MOMENT_MUTATION_ACCEPTED')
    bad_input = copy.deepcopy(inp)
    bad_input['study']['cases'][0]['constraints'][0]['displacement_m'] = Decimal('0.001')
    try:
        boundary_audit.audit(manifest, face_map, bad_input, surface, 2)
    except ValueError:
        pass
    else:
        raise ValueError('SUPPORT_MUTATION_ACCEPTED')
    report = {'status':'passed_fixture_assumptions_only', 'revision_id':rev['revision_id'],
        'job_id':manifest['result']['job_id'], 'manifest_sha256':sha(manifest_raw),
        'input_sha256':sha(input_raw),'source_sha256':sha(source_raw),'surface_sha256':sha(surface),
        'face_map_sha256':sha(map_raw),'source_faces':len(faces),'boundary':boundary,'resultant':balance,
        'force_tolerance_n':float(FORCE_TOL_N),'moment_tolerance_nm':float(MOMENT_TOL_NM),
        'force_support_and_force_preserving_moment_mutations_refused':True,
        'script_sha256':sha(Path(__file__).read_bytes()),'source_audit_sha256':sha(SOURCE_AUDIT.read_bytes()),
        'boundary_audit_sha256':sha(BOUNDARY_AUDIT.read_bytes()),
        'limitations':['one synthetic axis-aligned cuboid','assumes source feature semantics rather than independently executing CAD',
                       'shared captured tessellation is not exact CAD certification','no physical material or structural qualification']}
    with args.output.open('x') as f:
        json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps({'status':report['status'],'resultant':balance},indent=2))

if __name__ == '__main__':
    main()
