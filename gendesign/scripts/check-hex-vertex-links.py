#!/usr/bin/env python3
"""Check indexed triangular vertex links of a Hex8 complex."""
import contextlib, hashlib, io, itertools, json, runpy
from collections import Counter, defaultdict
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / 'outputs/stage2-benchmarks'
CASE = OUT / 'native-six-relaxed-load-count-2x-case.json'
with contextlib.redirect_stdout(io.StringIO()):
    FACES = runpy.run_path(str(ROOT / 'scripts/refine_hex_uniform.py'))['FACES']
EDGES = sorted({tuple(sorted((f[i], f[(i+1)%4]))) for f in FACES for i in range(4)})
NEIGHBORS = {i: sorted(b if a == i else a for a,b in EDGES if i in (a,b)) for i in range(8)}
assert all(len(v) == 3 for v in NEIGHBORS.values())
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def connected(graph):
    if not graph: return False
    seen = set(); todo = [next(iter(graph))]
    while todo:
        v = todo.pop()
        if v not in seen: seen.add(v); todo.extend(graph[v])
    return len(seen) == len(graph)
def classify(triangles):
    if len(set(triangles)) != len(triangles): return 'duplicate_triangle'
    edges = defaultdict(list); vertices = defaultdict(list)
    for i, tri in enumerate(triangles):
        for e in itertools.combinations(tri,2): edges[e].append(i)
        for v in tri: vertices[v].append(tuple(x for x in tri if x != v))
    if any(len(v) not in (1,2) for v in edges.values()): return 'edge_incidence'
    adjacency = {i:set() for i in range(len(triangles))}
    boundary = defaultdict(set)
    for (a,b), uses in edges.items():
        if len(uses)==2: adjacency[uses[0]].add(uses[1]); adjacency[uses[1]].add(uses[0])
        else: boundary[a].add(b); boundary[b].add(a)
    if not connected(adjacency): return 'disconnected_triangles'
    for incident in vertices.values():
        graph = defaultdict(list)
        for a,b in incident: graph[a].append(b); graph[b].append(a)
        degrees = [len(x) for x in graph.values()]
        if not connected(graph) or any(d not in (1,2) for d in degrees) or sum(d==1 for d in degrees) not in (0,2): return 'nonmanifold_link_vertex'
    chi = len(vertices)-len(edges)+len(triangles)
    if not boundary: return 'sphere' if chi == 2 else 'closed_wrong_euler'
    if any(len(v)!=2 for v in boundary.values()) or not connected(boundary): return 'invalid_boundary'
    return 'disk' if chi == 1 else 'boundary_wrong_euler'
def inspect(cells):
    faces = Counter(); links = defaultdict(list)
    for cell in cells:
        if len(cell)!=8 or len(set(cell))!=8: raise ValueError('invalid cell')
        for f in FACES: faces[tuple(sorted(cell[i] for i in f))] += 1
        for i, v in enumerate(cell): links[v].append(tuple(sorted(cell[j] for j in NEIGHBORS[i])))
    if any(n not in (1,2) for n in faces.values()): raise ValueError('face incidence')
    boundary_nodes = {node for face,n in faces.items() if n == 1 for node in face}
    counts = Counter(); examples = []
    for node, triangles in links.items():
        cls = classify(triangles); counts[cls] += 1
        expected = 'disk' if node in boundary_nodes else 'sphere'
        if cls != expected and len(examples)<25: examples.append({'node':node,'expected':expected,'actual':cls})
        if cls != expected: counts['classification_mismatch'] += 1
    return {'used_nodes':len(links),'boundary_nodes':len(boundary_nodes),'counts':dict(counts),'first_mismatches':examples}
def grid(n):
    def v(x,y,z): return x+(n+1)*y+(n+1)**2*z
    return [[v(x,y,z),v(x+1,y,z),v(x+1,y+1,z),v(x,y+1,z),v(x,y,z+1),v(x+1,y,z+1),v(x+1,y+1,z+1),v(x,y+1,z+1)] for z in range(n) for y in range(n) for x in range(n)]
assert inspect(grid(1))['counts'] == {'disk':8}
assert inspect(grid(2))['counts'] == {'disk':26,'sphere':1}
assert inspect([[0,1,2,3,4,5,6,7],[6,8,9,10,11,12,13,14]])['counts']['classification_mismatch'] > 0
assert inspect([[0,1,2,3,4,5,6,7],[0,1,8,9,10,11,12,13]])['counts']['classification_mismatch'] > 0
case = json.loads(CASE.read_bytes()); result = inspect(case['mesh']['cells'])
result.update({'case_sha256':sha(CASE),'script_sha256':sha(Path(__file__)),'reference_face_order_script_sha256':sha(ROOT/'scripts/refine_hex_uniform.py'),'single_cube_grid_2x_grid_vertex_touch_edge_touch_fixtures_passed':True,'qualification':'research_only_unqualified','limitations':['indexed link test only; does not check geometric hanging or overlap','conditional on implementation and assumed Hex8 topology','does not establish global trilinear injectivity, CAD correspondence or physical calibration']})
(OUT/'relaxed-load-count-vertex-links.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps(result,indent=2))
