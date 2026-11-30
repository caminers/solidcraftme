#!/usr/bin/env python3
"""Check indexed shared-cell features of a Hex8 complex."""
import contextlib, hashlib, io, itertools, json, runpy
from collections import Counter, defaultdict
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT/'outputs/stage2-benchmarks'
CASE = OUT/'native-six-relaxed-load-count-2x-case.json'
with contextlib.redirect_stdout(io.StringIO()): FACES = runpy.run_path(str(ROOT/'scripts/refine_hex_uniform.py'))['FACES']
EDGES = sorted({tuple(sorted((f[i],f[(i+1)%4]))) for f in FACES for i in range(4)})
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()
def features(cell, definition): return {frozenset(cell[i] for i in indices) for indices in definition}
def inspect(cells, cap=5_000_000):
    by_node = defaultdict(list); face_uses = Counter()
    for i,cell in enumerate(cells):
        if len(cell)!=8 or len(set(cell))!=8: raise ValueError('invalid hex connectivity')
        for n in cell: by_node[n].append(i)
        face_uses.update(features(cell,FACES))
    pairs = set()
    for incident in by_node.values():
        pairs.update(itertools.combinations(incident,2))
        if len(pairs)>cap: raise ValueError('pair cap exceeded')
    counts=Counter(); examples=[]
    for i,j in sorted(pairs):
        a,b=cells[i],cells[j]; shared=frozenset(a)&frozenset(b)
        if len(shared)==1: cls='vertex'
        elif len(shared)==2 and shared in features(a,EDGES) and shared in features(b,EDGES): cls='edge'
        elif len(shared)==4 and shared in features(a,FACES) and shared in features(b,FACES): cls='face'
        else: cls='invalid';
        counts[cls]+=1
        if cls=='invalid' and len(examples)<25: examples.append({'cells':[i,j],'shared_nodes':sorted(shared)})
    return {'cell_count':len(cells),'shared_node_cell_pairs':len(pairs),'counts':dict(counts),'faces_with_more_than_two_cells':sum(v>2 for v in face_uses.values()),'first_invalid_pairs':examples,'pair_cap':cap}
a=[0,1,2,3,4,5,6,7]
assert inspect([a,[1,8,9,2,5,10,11,6]])['counts']['face']==1
assert inspect([a,[6,8,9,10,11,12,13,14]])['counts']['vertex']==1
assert inspect([a,[0,1,8,9,10,11,12,13]])['counts']['edge']==1
assert inspect([a,[0,2,8,9,10,11,12,13]])['counts']['invalid']==1
assert inspect([a,[0,1,2,8,9,10,11,12]])['counts']['invalid']==1
case=json.loads(CASE.read_bytes()); report=inspect(case['mesh']['cells'])
report.update({'case_sha256':sha(CASE),'script_sha256':sha(Path(__file__)),'reference_face_order_script_sha256':sha(ROOT/'scripts/refine_hex_uniform.py'),'adjacent_vertex_edge_diagonal_three_node_fixtures_passed':True,'qualification':'research_only_unqualified','limitations':['indexed intersections only; geometric intersections and hanging features with distinct indices are not detected','conditional on implementation and Hex8 ordering','global volume injectivity, CAD correspondence and physical calibration remain unproved']})
(OUT/'relaxed-load-count-cell-intersections.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report,indent=2))
