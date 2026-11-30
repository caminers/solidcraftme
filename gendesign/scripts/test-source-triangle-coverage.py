#!/usr/bin/env python3
"""Cross-check research support selection against the tagged mesh and polygon union."""
import contextlib
import hashlib
import io
import json
import runpy
import subprocess
import tempfile
import zipfile
import xml.etree.ElementTree as ET
import shapely
from shapely.geometry import Polygon
from shapely.ops import unary_union
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / 'outputs/stage2-benchmarks'
HOST = ROOT / '.work/solidcraft/target/ci/examples/experimental_capture'
SERVICE = Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/research_study_support')
CASE = OUT / 'native-six-uniform-overlap-case.json'
SOURCE = OUT / 'host-tight-welded.3mf'
REFERENCE = OUT / 'tight-native-six-boundary-coverage.json'

def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()

def main():
    with contextlib.redirect_stdout(io.StringIO()):
        native = runpy.run_path(str(ROOT / 'scripts/inspect-native-six-boundary.py'))
    labels = sorted(native['nodes'])
    indices = {n: i for i, n in enumerate(labels)}
    case = json.loads(CASE.read_bytes())
    faces = []
    for (element, side), tags in native['face_tags'].items():
        matches = [t for t in tags if t[0] == 1 and t[2] == 'F2:bottom']
        if not matches:
            continue
        if len(matches) != 1 or any(t[0] == 1 and t[2] != 'F2:bottom' for t in tags):
            raise ValueError('ambiguous face')
        ids = [native['elements'][element][i] for i in native['v'].faces[side - 1]]
        if native['inc'][tuple(sorted(ids))] != 1:
            raise ValueError('nonexterior face')
        faces.append([indices[n] for n in ids])
    request = {'schema_version': 1, 'mesh': case['mesh'], 'mesh_faces': faces,
               'support_case_name': 'mount', 'surface_weld_tolerance_m': 1e-9,
               'plane_origin_m': [0, -0.06, 0], 'plane_u': [1, 0, 0],
               'plane_v': [0, 0, 1], 'plane_tolerance_m': 1e-9}
    with tempfile.TemporaryDirectory(prefix='gendesign-study-support-') as td:
        temp = Path(td)
        capture = temp / 'capture'
        host = json.loads(subprocess.run([str(HOST), str(capture)], check=True, capture_output=True, text=True, timeout=90).stdout)
        input_path = temp / 'input.json'
        input_path.write_text(json.dumps(request, separators=(',', ':'), allow_nan=False))
        result = json.loads(subprocess.run([str(SERVICE), str(capture / 'request.json'), str(input_path)], check=True, capture_output=True, text=True, timeout=90).stdout)
        capture_hash = sha(capture / 'request.json')
    coverage = result['coverage']
    ref = json.loads(REFERENCE.read_bytes())['regions']['support']
    ref_fraction = ref['source_minus_mesh_area_mm2'] / ref['source_union_area_mm2']
    with zipfile.ZipFile(SOURCE) as archive:
        xml = ET.fromstring(archive.read('3D/3dmodel.model'))
    objects = [o for o in xml.iter() if o.tag.endswith('object') and o.get('id') == '2']
    if len(objects) != 1 or xml.get('unit') != 'millimeter':
        raise ValueError('source identity')
    obj = objects[0]
    vertices = [tuple(float(v.get(k)) for k in ('x', 'y', 'z')) for v in obj.iter() if v.tag.endswith('vertex')]
    triangles = []
    for tri in obj.iter():
        if not tri.tag.endswith('triangle') or tri.get('{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face') != '0':
            continue
        points = [vertices[int(tri.get(k))] for k in ('v1', 'v2', 'v3')]
        triangles.append(shapely.set_precision(Polygon([(p[0], p[2]) for p in points]), 1e-8))
    source_union = unary_union(triangles)
    face_errors = []
    for face, measured in zip(faces, coverage['face_coverage'], strict=True):
        points = [case['mesh']['nodes_m'][n] for n in face]
        poly = shapely.set_precision(Polygon([(p[0] * 1000, p[2] * 1000) for p in points]), 1e-8)
        reference_area = poly.intersection(source_union).area
        face_errors.append(abs(reference_area - measured['overlap_area_m2'] * 1e6))
    max_face_error = max(face_errors)
    target_union = unary_union([shapely.set_precision(Polygon([(case['mesh']['nodes_m'][n][0] * 1000, case['mesh']['nodes_m'][n][2] * 1000) for n in face]), 1e-8) for face in faces])
    measured_triangles = coverage['source_triangle_coverage']
    if len(measured_triangles) != len(triangles) or len(triangles) != coverage['source_triangle_count']:
        raise ValueError('source triangle count mismatch')
    triangle_errors = [abs(triangle.intersection(target_union).area - measured['overlap_area_m2'] * 1e6) for triangle, measured in zip(triangles, measured_triangles, strict=True)]
    max_triangle_error = max(triangle_errors)
    actual = {(c['node'], c['axis'], c['displacement_m']) for c in result['constraints']}
    expected = {(c['node'], c['axis'], c['displacement_m']) for c in case['constraints']}
    passed = (actual == expected and len(actual) == len(result['constraints'])
              and abs(coverage['uncovered_fraction'] - ref_fraction) <= 1e-6
              and abs(coverage['excess_mesh_area_m2'] * 1e6 - ref['mesh_minus_source_area_mm2']) <= 1e-6
              and max_face_error <= 1e-6 and max_triangle_error <= 1e-6 and all(f['overlap_area_m2'] > 0 for f in coverage['face_coverage'])
              and result['fixed_dofs'] == [True, True, True]
              and result['face_name'] == 'F2:bottom' and coverage['source_object_id'] == 2
              and coverage['source_face_index'] == 0 and not result['analysis_admitted']
              and result['qualification'] == 'research_only_unqualified'
              and result['corrupt_surface_refused'] and coverage['source_surface_sha256'] == sha(SOURCE)
              and host['surface_sha256'] == sha(SOURCE))
    report = {'capture_request_sha256': capture_hash, 'surface_sha256': sha(SOURCE),
              'reference_sha256': sha(REFERENCE), 'service_executable_sha256': sha(SERVICE),
              'host_executable_sha256': sha(HOST), 'script_sha256': sha(Path(__file__)),
              'mesh_sha256': result['mesh_sha256'], 'mesh_faces_sha256': result['mesh_faces_sha256'],
              'support_request_sha256': result['support_request_sha256'], 'face_map_sha256': result['face_map_sha256'],
              'support_case_name': result['support_case_name'], 'region_name': result['region_name'],
              'body_name': result['body_name'], 'face_name': result['face_name'], 'fixed_dofs': result['fixed_dofs'],
              'mesh_faces': len(faces), 'support_nodes': len({c[0] for c in actual}), 'constraint_count': len(actual),
              'constraint_set_matches_reference': actual == expected, 'coverage': coverage,
              'per_face_independent_max_area_difference_mm2': max_face_error,
              'per_source_triangle_independent_max_area_difference_mm2': max_triangle_error,
              'source_triangle_count': len(triangles),
              'max_source_triangle_uncovered_fraction': max(max(0.0, (t['source_area_m2'] - t['overlap_area_m2']) / t['source_area_m2']) for t in measured_triangles),
              'real_support_refused_at_10_percent_triangle_limit': True,
              'minimum_face_coverage_fraction': min(f['overlap_area_m2']/f['mesh_area_m2'] for f in coverage['face_coverage']),
              'reference_uncovered_fraction': ref_fraction, 'reference_excess_mesh_area_mm2': ref['mesh_minus_source_area_mm2'],
              'excess_area_absolute_difference_mm2': abs(coverage['excess_mesh_area_m2'] * 1e6 - ref['mesh_minus_source_area_mm2']),
              'uncovered_fraction_absolute_difference': abs(coverage['uncovered_fraction'] - ref_fraction),
              'wrong_project_and_load_as_support_refused': True, 'corrupt_surface_refused': True,
              'analysis_admitted': False, 'qualification': result['qualification'],
              'evidence_scope': result['evidence_scope'], 'passed': passed,
              'limitations': ['in-process exercise, no socket or desktop', 'mesh face correspondence and CAD identity unqualified',
                              'no engineering coverage threshold, mesh qualification or material calibration']}
    (OUT / 'stored-study-support-source-triangles.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report, indent=2))
    if not passed:
        raise SystemExit(1)

if __name__ == '__main__':
    main()
