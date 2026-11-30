#!/usr/bin/env python3
"""Cross-check boundary vertex manifold screening using face adjacency."""
import argparse
import hashlib
import json
import subprocess
import tempfile
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CASE = ROOT / 'outputs/stage2-benchmarks/native-six-relaxed-load-count-2x-case.json'
BINARY = None
OUT = ROOT / 'outputs/stage2-benchmarks/boundary-vertex-link-comparison.json'
FACES = ((0,3,2,1), (4,5,6,7), (0,1,5,4), (1,2,6,5), (2,3,7,6), (3,0,4,7))

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def independent(mesh):
    owners = defaultdict(list)
    for cell in mesh['cells']:
        for local in FACES:
            face = tuple(cell[i] for i in local)
            owners[tuple(sorted(face))].append(face)
    incident = defaultdict(list)
    for faces in owners.values():
        if len(faces) == 1:
            face = faces[0]
            for i, vertex in enumerate(face):
                incident[vertex].append((face[(i-1)%4], face[(i+1)%4]))
    invalid = 0
    for faces in incident.values():
        at_edge = defaultdict(list)
        for index, pair in enumerate(faces):
            for neighbor in pair:
                at_edge[neighbor].append(index)
        if any(len(indices) != 2 for indices in at_edge.values()):
            invalid += 1
            continue
        adjacency = defaultdict(set)
        for a, b in at_edge.values():
            adjacency[a].add(b)
            adjacency[b].add(a)
        seen = set()
        todo = [0]
        while todo:
            node = todo.pop()
            if node not in seen:
                seen.add(node)
                todo.extend(adjacency[node] - seen)
        invalid += len(seen) != len(faces)
    return {'boundary_vertices': len(incident), 'nonmanifold_vertex_links': invalid}

def probe(path):
    return json.loads(subprocess.run([str(BINARY), str(path)], check=True, text=True, capture_output=True, timeout=120).stdout)

def main():
    global BINARY
    parser = argparse.ArgumentParser()
    parser.add_argument('--binary', required=True, type=Path, help='built mesh_topology_probe executable')
    BINARY = parser.parse_args().binary.resolve()
    case = json.loads(CASE.read_bytes())
    reference = independent(case['mesh'])
    actual = probe(CASE)
    assert reference['nonmanifold_vertex_links'] == actual['exterior_vertices_with_nonmanifold_link']
    mesh = {'nodes_m': [[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1],
                         [2,1,1],[2,2,1],[1,2,1],[1,1,2],[2,1,2],[2,2,2],[1,2,2]],
            'cells': [[0,1,2,3,4,5,6,7],[6,8,9,10,11,12,13,14]]}
    expected_pinched = independent(mesh)
    case['mesh'] = mesh
    with tempfile.TemporaryDirectory() as temp:
        path = Path(temp) / 'case.json'
        path.write_text(json.dumps(case))
        pinched = probe(path)
    assert expected_pinched['nonmanifold_vertex_links'] == 1
    assert pinched['exterior_vertices_with_nonmanifold_link'] == 1
    assert pinched['exterior_edges_with_incidence_not_two'] == 0
    assert pinched['combinatorial_checks_passed'] is False
    receipt = {'case_sha256':sha(CASE), 'binary_sha256':sha(BINARY),
               'rust_source_sha256':sha(ROOT/'crates/analysis/src/mesh_topology.rs'),
               'script_sha256':sha(Path(__file__)), 'reference_method':'boundary face adjacency around each vertex',
               'captured_case':{'independent':reference,'rust':actual},
               'synthetic_pinched':{'independent':expected_pinched,'rust':pinched},
               'qualification':'research_only_unqualified',
               'limitations':['checks index incidence only','neither comparison proves CAD fidelity or volume injectivity',
                              'synthetic cubes touch at one vertex and are face-disconnected']}
    OUT.write_text(json.dumps(receipt,indent=2)+'\n')
    print(json.dumps({'captured':reference,'pinched':expected_pinched},indent=2))

if __name__ == '__main__':
    main()
