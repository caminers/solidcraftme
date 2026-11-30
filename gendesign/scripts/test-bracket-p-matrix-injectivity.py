#!/usr/bin/env python3
"""Controls for the P-matrix cell screens."""
import runpy
from pathlib import Path
root=Path(__file__).resolve().parents[1]
fast=runpy.run_path(str(root/'scripts/screen-bracket-p-matrix-injectivity.py'))
independent=runpy.run_path(str(root/'scripts/audit-bracket-p-matrix-symbolic.py'))
bits=fast['h'].BITS
cube=[tuple(p) for p in bits]
fold=[(x,y,z*(2-3*x)) for x,y,z in bits]
reflection=[(-x,y,z) for x,y,z in bits]
for points,expected in ((cube,True),(fold,False),(reflection,True)):
    assert fast['screen'](points) == expected
    assert independent['audit'](points)[0] == expected
print('P-matrix affine, reflected, and interior-fold controls passed')
