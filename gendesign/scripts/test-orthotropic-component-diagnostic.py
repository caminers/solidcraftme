#!/usr/bin/env python3
import importlib.util
import math
from pathlib import Path
import numpy as np

path = Path(__file__).with_name('orthotropic-component-diagnostic.py')
spec = importlib.util.spec_from_file_location('diagnostic', path)
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)
coarse = np.zeros((1, 1, 1, 2, 2, 2, 6))
fine = np.zeros((2, 2, 2, 2, 2, 2, 6))
coarse[..., 0] = 2
fine[..., 0] = 4
fine[..., 1] = 3
coarse[..., 2] = 1
numerator, denominator, count = m.compare(coarse, fine, 1)
result = m.component_summary(numerator, denominator, count)
assert count == 64
assert math.isclose(result[0]['relative_l2'], 0.5)
assert math.isclose(result[1]['relative_l2'], 1.0)
assert result[2]['relative_l2'] is None and math.isclose(result[2]['difference_rms'], 1)
assert math.isclose(sum(x['difference_squared_fraction'] for x in result), 1)
assert math.isclose(sum(x['fine_squared_fraction'] for x in result), 1)
print('component diagnostic synthetic control passed')
