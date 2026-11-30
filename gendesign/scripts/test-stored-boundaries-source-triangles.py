#!/usr/bin/env python3
"""Run a stored-study planar load and support through the supervised worker."""
import contextlib
import hashlib
import io
import json
import math
import os
import runpy
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / 'outputs/stage2-benchmarks'
HOST = ROOT / '.work/solidcraft/target/ci/examples/experimental_capture'
BUILD = Path(os.environ.get('GENDESIGN_TEST_BUILD', ROOT / 'target/release'))
SERVICE = BUILD / 'examples/research_boundaries_worker'
WORKER = BUILD / 'examples/experimental_multicase_direct'
REPLAY = BUILD / 'examples/verify_research_boundary_replay'
CLI = BUILD / 'gendesign'
CASE = OUT / 'native-six-uniform-overlap-case.json'
REFERENCE = OUT / 'uniform-source-overlap-nodal-refined3.json'

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def main():
    with contextlib.redirect_stdout(io.StringIO()):
        native = runpy.run_path(str(ROOT / 'scripts/inspect-native-six-boundary.py'))
    indices = {n: i for i, n in enumerate(sorted(native['nodes']))}
    case = json.loads(CASE.read_bytes())
    faces = {'F2:bottom': [], 'F2:side:a': []}
    for (element, side), tags in native['face_tags'].items():
        for name in faces:
            matches = [t for t in tags if t[0] == 1 and t[2] == name]
            if not matches:
                continue
            if len(matches) != 1 or any(t[0] == 1 and t[2] != name for t in tags):
                raise ValueError('ambiguous face')
            ids = [native['elements'][element][i] for i in native['v'].faces[side - 1]]
            if native['inc'][tuple(sorted(ids))] != 1:
                raise ValueError('nonexterior face')
            faces[name].append([indices[n] for n in ids])
    common = {'schema_version': 1, 'mesh': case['mesh'], 'surface_weld_tolerance_m': 1e-9, 'plane_tolerance_m': 1e-9}
    load = dict(common, mesh_faces=faces['F2:side:a'], load_case_name='service', plane_origin_m=[0, 0, 0], plane_u=[1, 0, 0], plane_v=[0, 1, 0], moment_origin_m=[0, 0, 0])
    load['transfer_policy'] = {'max_force_mismatch_n': 10.0, 'max_moment_mismatch_nm': 10.0, 'max_uncovered_source_fraction': 1.0, 'max_excess_mesh_fraction': 1.0, 'max_uncovered_face_fraction': 1.0, 'max_uncovered_source_triangle_fraction': 1.0}
    support = dict(common, mesh_faces=faces['F2:bottom'], support_case_name='mount', plane_origin_m=[0, -0.06, 0], plane_u=[1, 0, 0], plane_v=[0, 0, 1], coverage_policy={'max_uncovered_source_fraction': 0.001, 'max_excess_mesh_fraction': 1e-8, 'max_uncovered_face_fraction': 1e-7, 'max_node_distance_m': 1e-6, 'max_uncovered_source_triangle_fraction': 1.0})
    with tempfile.TemporaryDirectory(prefix='gendesign-boundaries-worker-') as td:
        temp = Path(td)
        capture = temp / 'capture'
        subprocess.run([str(HOST), str(capture)], check=True, capture_output=True, text=True, timeout=90)
        fixture = temp / 'fixture.json'
        fixture.write_text(json.dumps({'load': load, 'support': support, 'material': case['material']}, separators=(',', ':'), allow_nan=False))
        run = subprocess.run([str(SERVICE), str(capture / 'request.json'), str(fixture), str(WORKER), str(REPLAY), str(CLI)], capture_output=True, text=True, timeout=300)
        if run.returncode:
            raise RuntimeError(f'boundary worker failed: {run.stderr}')
        result = json.loads(run.stdout)
    expected = {indices[int(k)]: v for k, v in json.loads(REFERENCE.read_bytes()).items()}
    actual = {f['node']: f['force_n'][1] for f in result['load_forces']}
    keys = set(expected) | set(actual)
    error = math.sqrt(sum((actual.get(k, 0) - expected.get(k, 0)) ** 2 for k in keys) / sum(v*v for v in expected.values()))
    constraints = {(c['node'], c['axis'], c['displacement_m']) for c in result['constraints']}
    expected_constraints = {(c['node'], c['axis'], c['displacement_m']) for c in case['constraints']}
    receipt = result['result']['receipt']
    passed = (error <= 1e-6 and len(actual) == len(result['load_forces'])
              and constraints == expected_constraints and len(constraints) == len(result['constraints'])
              and result['nonblocking_stderr_flood_drained'] and result['escaped_descendant_stderr_bounded'] and result['linux_descendant_exit_timeout_and_cancel_cleanup'] and result['legacy_boundary_shape_accepted'] and result['source_triangle_limit_replay_refused'] and result['changed_triangle_evidence_refused']
              and result['corrupt_bundle_refused'] and result['cli_jacobian']['analysis_admitted'] is False
              and result['cli_jacobian']['result']['inconclusive_cells'] == 0
              and result['stored_exact_jacobian'] is not None and result['stored_exact_jacobian']['analysis_admitted'] is False
              and result['stored_exact_jacobian']['result']['inconclusive_cells'] == 0
              and result['node_limit_replay_refused'] and result['load_limit_replay_refused'] and result['load_face_limit_replay_refused'] and result['load_policy_status'] == 'caller_limits_met_unqualified' and result['export_verified'] and result['portable_replay']['replay_status'] == 'all_cases_replayed' and result['portable_replay']['replayed_cases'] == ['service']
              and result['portable_replay']['cases_without_requests'] == [] and result['boundary_evidence_retained']
              and result['changed_force_and_wrong_face_map_refused'] and result['rehashed_force_and_constraint_refused'] and result['mutated_request_refused'] and result['null_evidence_refused'] and result['qualification'] == 'research_only_unqualified'
              and len(receipt['cases']) == 1 and receipt['cases'][0]['case_id'] == 'service'
              and result['displacement_record_count'] == len(case['mesh']['nodes_m']))
    report = {k: v for k, v in result.items() if k not in ('load_forces', 'constraints', 'result')}
    report.update({'reference_nodal_sha256': sha(REFERENCE), 'script_sha256': sha(Path(__file__)),
                   'case_sha256': sha(CASE), 'force_vector_relative_l2': error,
                   'constraint_set_matches_reference': constraints == expected_constraints,
                   'constraints': len(constraints), 'load_nodes': len(actual),
                   'result_receipt': receipt, 'passed': passed,
                   'limitations': ['supplied mesh faces and CAD correspondence unqualified', 'synthetic material, no physical calibration',
                                   'research-only in-process service, no desktop or socket test', 'caller-supplied illustrative load, node and area limits are not engineering tolerances; replay does not authenticate provenance', 'no engineering admission']})
    output = Path(os.environ.get('GENDESIGN_TEST_RECEIPT', OUT / 'stored-boundaries-source-triangles-worker.json'))
    output.write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps({k: v for k, v in report.items() if k != 'result_receipt'}, indent=2))
    if not passed:
        raise SystemExit(1)

if __name__ == '__main__':
    main()
