#!/usr/bin/env python3
"""Compare exact sweep enumeration with direct closed-box pairs."""
import itertools
import random
import runpy
from pathlib import Path

m=runpy.run_path(str(Path(__file__).resolve().parents[1]/'scripts/audit-bracket-exact-cell-aabb.py'))
rng=random.Random(20261027)
for trial in range(50):
    nodes=[tuple(rng.randrange(-6,7) for _ in range(3)) for _ in range(48)]
    cells=[rng.sample(range(len(nodes)),8) for _ in range(20)]
    counts,_=m['audit'](nodes,cells)
    expected=nonshared=0
    for a,b in itertools.combinations(cells,2):
        bounds=lambda cell,axis:(min(nodes[i][axis] for i in cell),max(nodes[i][axis] for i in cell))
        overlap=all((lambda x,y:x[0]<=y[1] and y[0]<=x[1])(bounds(a,k),bounds(b,k)) for k in range(3))
        if overlap:
            expected+=1
            if set(a).isdisjoint(b):nonshared+=1
    assert counts['closed_aabb_overlap_pairs']==expected
    assert counts['nonshared_overlap']==nonshared
print('exact AABB sweep matched brute-force controls')
