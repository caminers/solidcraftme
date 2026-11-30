#!/usr/bin/env python3
"""Compare exact planar face screens on simple controls."""
import runpy
from pathlib import Path
root=Path(__file__).resolve().parents[1]
a=runpy.run_path(str(root/'scripts/screen-bracket-planar-shared-faces.py'))
b=runpy.run_path(str(root/'scripts/audit-bracket-planar-shared-faces.py'))
cases=[([(0,0,0),(2,0,2),(3,2,5),(1,2,3)],True),
       ([(0,0,0),(2,0,0),(1,1,0),(0,2,0)],False),
       ([(0,0,0),(2,0,0),(2,2,1),(0,2,0)],False),
       ([(0,0,0),(2,2,0),(2,0,0),(0,2,0)],False)]
for points,expected in cases:
    assert bool(a['convex_planar'](points)) == expected
    assert bool(b['independent_convex'](points)) == expected
print('planar face geometry controls passed')
