#!/usr/bin/env python3
"""Sufficient exact separating-plane certificates for incident bilinear faces."""
import contextlib, hashlib, io, itertools, json, runpy
from collections import Counter, defaultdict
from pathlib import Path
import numpy as np
from scipy.optimize import linprog
ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / 'outputs/stage2-benchmarks'
CASE = OUT / 'native-six-relaxed-load-count-2x-case.json'
def sha(path): return hashlib.sha256(path.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    ref = runpy.run_path(str(ROOT / 'scripts/refine_hex_uniform.py'))
    helper = runpy.run_path(str(ROOT / 'scripts/check-all-shared-exact.py'))
sub, cross, dot = helper['exact'].sub, helper['exact'].cross, helper['exact'].dot
def total(vectors): return tuple(sum(v[i] for v in vectors) for i in range(3))
def adjacent(face, shared): return any({face[i], face[(i+1)%4]} == shared for i in range(4))
def unit(v):
    a = np.asarray(v, dtype=float); length = np.linalg.norm(a)
    return a / length if length else a
def integer_normal(v):
    if not np.isfinite(v).all(): return (0, 0, 0)
    return helper['integer_points']([v.tolist()])[0][0]
def certify(a, b, edge, allow_lp):
    def verify(n):
        if edge is not None and dot(n, edge) != 0: return False
        av = [dot(n, v) for v in a]; bv = [dot(n, v) for v in b]
        return (all(x > 0 for x in av) and all(x < 0 for x in bv)) or (all(x < 0 for x in av) and all(x > 0 for x in bv))
    sa, sb = total(a), total(b)
    candidates = [sub(sa, sb), sa, sb, *a, *b]
    candidates.append(integer_normal(sum((unit(v) for v in a), np.zeros(3)) - sum((unit(v) for v in b), np.zeros(3))))
    for candidate in candidates:
        normals = [candidate] if edge is None else [cross(edge, candidate), cross(edge, cross(edge, candidate))]
        if any(verify(n) for n in normals): return 'exact_candidate'
    if not allow_lp: return None
    matrix = np.array([-unit(v) for v in a] + [unit(v) for v in b])
    eq = None if edge is None else np.array([unit(edge)])
    result = linprog(np.zeros(3), A_ub=matrix, b_ub=-np.ones(len(matrix)), A_eq=eq, b_eq=None if eq is None else np.zeros(1), bounds=[(None, None)] * 3, method='highs')
    if result.success:
        n = integer_normal(result.x)
        if edge is not None: n = cross(edge, cross(edge, n))
        if verify(n): return 'lp_candidate_exact_verified'
    return None
# Exact fixtures: coplanar quads meeting only at a vertex or edge, and overlapping controls.
assert certify([(2,0,0),(2,2,0),(0,2,0)],[(-2,0,0),(-2,-2,0),(0,-2,0)],None,True)
assert certify([(2,2,0),(0,2,0)],[(0,-2,0),(2,-2,0)],(2,0,0),True)
assert not certify([(2,2,0),(0,2,0)],[(0,2,0),(2,2,0)],(2,0,0),True)
case = json.loads(CASE.read_bytes()); points = np.asarray(case['mesh']['nodes_m']); cells = case['mesh']['cells']
if not np.isfinite(points).all(): raise ValueError('nonfinite coordinates')
inc = Counter(tuple(sorted(cell[i] for i in f)) for cell in cells for f in ref['FACES'])
if any(n not in (1,2) for n in inc.values()): raise ValueError('nonmanifold faces')
faces = [tuple(cell[i] for i in f) for cell in cells for f in ref['FACES'] if inc[tuple(sorted(cell[i] for i in f))] == 1]
by_node = defaultdict(list)
for i, face in enumerate(faces):
    for node in face: by_node[node].append(i)
pairs = set()
for incident in by_node.values():
    pairs.update(itertools.combinations(incident, 2))
    if len(pairs) > 1_000_000: raise ValueError('pair cap exceeded')
integer, den = helper['integer_points'](points.tolist())
counts = Counter(); unresolved = []; lp_calls = 0
for i, j in sorted(pairs):
    fa, fb = faces[i], faces[j]; shared = set(fa) & set(fb)
    if len(shared) not in (1, 2) or (len(shared) == 2 and not (adjacent(fa, shared) and adjacent(fb, shared))):
        counts['unsupported_shared_feature'] += 1; unresolved.append([i,j,sorted(shared)]); continue
    origin = integer[min(shared)]
    a = [sub(integer[k], origin) for k in fa if k not in shared]
    b = [sub(integer[k], origin) for k in fb if k not in shared]
    edge = None if len(shared) == 1 else sub(integer[max(shared)], origin)
    result = certify(a, b, edge, False)
    if result is None and lp_calls < 10000:
        lp_calls += 1; result = certify(a, b, edge, True)
    kind = 'vertex' if len(shared) == 1 else 'edge'
    counts[kind + '_pairs'] += 1
    if result: counts[kind + '_' + result] += 1
    else: counts[kind + '_inconclusive'] += 1; unresolved.append([i,j,sorted(shared)])
report = {'case_sha256':sha(CASE),'script_sha256':sha(Path(__file__)),'integer_helper_sha256':sha(ROOT/'scripts/check-all-shared-exact.py'), 'boundary_quads':len(faces),'shared_node_face_pairs':len(pairs),'counts':dict(counts),'lp_calls':lp_calls,'lp_call_cap':10000,'inconclusive_pairs':len(unresolved),'first_inconclusive':unresolved[:25], 'integer_grid_denominator_power_of_two':den.bit_length()-1,'separated_vertex_edge_and_overlapping_fixtures_passed':True,'qualification':'research_only_unqualified','limitations':['plane separation is sufficient only; inconclusive pairs are not demonstrated intersections','conditional on exact arithmetic implementation and indexed shared features','does not establish volume injectivity, CAD correspondence, near clearance, or physical calibration']}
(OUT/'relaxed-load-count-bilinear-shared-separation.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report,indent=2))
