#!/usr/bin/env python3
"""Check sufficient closed-cell sign proof on explicit synthetic controls."""
import runpy
from pathlib import Path

root=Path(__file__).resolve().parents[1]
m=runpy.run_path(str(root/'scripts/screen-chord-warped-closed-cells.py'))
left=[(0,0,0),(10,0,0),(10,10,0),(0,10,0),(0,0,10),(10,0,10),(11,10,10),(0,10,10)]
points=left+[(20,0,0),(20,10,0),(20,0,10),(20,10,10)]
a=list(range(8));b=[1,8,9,2,5,10,11,6];shared=frozenset((1,2,6,5));form=m['h'].old.surface([points[i] for i in (1,2,6,5)])
sign=m['sign_and_zero_face']
assert sign(a,shared,points,form)*sign(b,shared,points,form)==-1
assert sign(a,shared,points,form)*sign(a,shared,points,form)==1
collapsed=points.copy()
for dest,src in zip((8,9,10,11),(1,2,5,6)):
    collapsed[dest]=collapsed[src]
assert sign(b,shared,collapsed,form)==0
assert m['same_cycle']((1,2,6,5),(2,1,5,6))
assert not m['same_cycle']((1,2,6,5),(1,6,2,5))
print('closed-cell sign controls passed')
