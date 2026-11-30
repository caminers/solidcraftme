#!/usr/bin/env python3
"""Indexed Hex8 boundary-manifold diagnostic; no geometric qualification."""
import contextlib, hashlib, io, json, runpy
from collections import Counter, defaultdict
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / 'outputs/stage2-benchmarks'
CASE = OUT / 'native-six-relaxed-load-count-2x-case.json'
with contextlib.redirect_stdout(io.StringIO()):
    FACES = runpy.run_path(str(ROOT / 'scripts/refine_hex_uniform.py'))['FACES']
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def reversed_cyclic(a, b):
    reverse = tuple(reversed(b))
    return any(a == reverse[k:] + reverse[:k] for k in range(4))
def inspect(cells):
    incidence = defaultdict(list)
    for cell in cells:
        if len(cell) != 8 or len(set(cell)) != 8: raise ValueError('invalid cell')
        for indices in FACES:
            face = tuple(cell[i] for i in indices)
            incidence[tuple(sorted(face))].append(face)
    bad_incidence = sum(len(v) not in (1, 2) for v in incidence.values())
    bad_gluing = sum(not reversed_cyclic(v[0], v[1]) for v in incidence.values() if len(v) == 2)
    faces = [v[0] for v in incidence.values() if len(v) == 1]
    edges = defaultdict(list); links = defaultdict(list)
    for i, face in enumerate(faces):
        for k, vertex in enumerate(face):
            nxt, prev = face[(k+1)%4], face[(k-1)%4]
            edges[tuple(sorted((vertex, nxt)))].append((vertex, nxt, i))
            links[vertex].append((prev, nxt))
    bad_edges = sum(len(v) != 2 for v in edges.values())
    bad_orientation = sum(v[0][:2] != v[1][1::-1] for v in edges.values() if len(v) == 2)
    bad_links = 0
    for link in links.values():
        graph = defaultdict(list)
        for a, b in link: graph[a].append(b); graph[b].append(a)
        seen = set(); stack = [next(iter(graph))]
        while stack:
            v = stack.pop()
            if v not in seen: seen.add(v); stack.extend(graph[v])
        if any(len(n) != 2 or len(set(n)) != 2 for n in graph.values()) or len(seen) != len(graph): bad_links += 1
    graph = defaultdict(set)
    for uses in edges.values():
        for a, b in __import__('itertools').combinations(uses, 2): graph[a[2]].add(b[2]); graph[b[2]].add(a[2])
    unseen = set(range(len(faces))); components = []
    while unseen:
        todo = [unseen.pop()]; comp = set(todo)
        while todo:
            i = todo.pop()
            for j in graph[i] & unseen: unseen.remove(j); comp.add(j); todo.append(j)
        vertices = {v for i in comp for v in faces[i]}
        component_edges = {tuple(sorted((faces[i][k], faces[i][(k+1)%4]))) for i in comp for k in range(4)}
        components.append({'vertices':len(vertices),'edges':len(component_edges),'faces':len(comp),'euler_characteristic':len(vertices)-len(component_edges)+len(comp)})
    return {'hexes':len(cells),'exterior_faces':len(faces),'exterior_edges':len(edges),'exterior_vertices':len(links),'bad_face_incidence':bad_incidence,'bad_interior_face_orientation':bad_gluing,'bad_boundary_edge_incidence':bad_edges,'bad_boundary_edge_orientation':bad_orientation,'bad_boundary_vertex_links':bad_links,'boundary_components':components}
cube = [0,1,2,3,4,5,6,7]
assert inspect([cube])['bad_boundary_vertex_links'] == 0
assert inspect([cube])['boundary_components'][0]['euler_characteristic'] == 2
assert inspect([cube,[6,8,9,10,11,12,13,14]])['bad_boundary_vertex_links'] == 1
case = json.loads(CASE.read_bytes())
result = inspect(case['mesh']['cells'])
result.update({'case_sha256':sha(CASE),'script_sha256':sha(Path(__file__)),'reference_face_order_script_sha256':sha(ROOT/'scripts/refine_hex_uniform.py'),'cube_and_vertex_touch_fixtures_passed':True,'qualification':'research_only_unqualified','limitations':['indexed boundary topology only; no geometric intersection or clearance checks','interior edge and vertex links, hanging interfaces and global volume injectivity not established','CAD correspondence and material calibration not established']})
(OUT/'relaxed-load-count-boundary-manifold.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps(result,indent=2))
