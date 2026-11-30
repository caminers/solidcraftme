#!/usr/bin/env python3
"""Check that bracket evidence binding notices changes in binary64 and topology."""
import copy
import math
import runpy
from pathlib import Path
root=Path(__file__).resolve().parents[1]
m=runpy.run_path(str(root/'scripts/bind-bracket-cell-evidence.py'))
mesh={'nodes_m':[[0.0,1.0,2.0],[1.0,2.0,3.0]],'cells':[[0,1]]}
equal=m['mesh_equal']
assert equal(mesh,copy.deepcopy(mesh))
changed=copy.deepcopy(mesh);changed['nodes_m'][0][1]=math.nextafter(1.0,2.0)
assert not equal(mesh,changed)
changed=copy.deepcopy(mesh);changed['nodes_m'][0][0]=-0.0
assert not equal(mesh,changed)
changed=copy.deepcopy(mesh);changed['cells'][0]=[1,0]
assert not equal(mesh,changed)
changed=copy.deepcopy(mesh);changed['nodes_m'].pop()
assert not equal(mesh,changed)
print('bitwise coordinate and connectivity controls passed')
