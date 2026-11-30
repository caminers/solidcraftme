#!/usr/bin/env python3
"""Exercise the tensile pilot CLI on synthetic data, not physical measurements."""
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import tempfile

binary = Path(os.environ.get('GENDESIGN_CLI', 'target/debug/gendesign'))
with tempfile.TemporaryDirectory(prefix='tensile-fit-') as temp:
    root = Path(temp)
    raw = root / 'raw.dat'
    raw.write_bytes(b'synthetic source')
    data = {'schema_version': 1, 'specimen_id': 'synthetic',
            'source_sha256': hashlib.sha256(raw.read_bytes()).hexdigest(),
            'normalization_description': 'synthetic analytic example', 'cross_section_m2': 1e-4,
            'sample_start': 0, 'sample_end': 4,
            'samples': [{'axial_strain': strain, 'force_n': (2e9 * strain + 1000 + noise) * 1e-4,
                         'transverse_strain': 0.00001 - 0.3 * strain}
                        for noise, strain in [(-100, 0), (100, .0005), (100, .001), (-100, .0015)]]}
    normalized = root / 'normalized.json'
    normalized.write_text(json.dumps(data))
    command = [str(binary), 'calibration-fit-tensile', str(normalized), str(raw)]
    result = json.loads(subprocess.run(command, check=True, capture_output=True, text=True).stdout)
    assert math.isclose(result['young_modulus_pa'], 2e9, rel_tol=1e-12)
    assert math.isclose(result['poisson_ratio'], 0.3, rel_tol=1e-12)
    assert math.isclose(result['slope_standard_error_pa'], 126491.10640673518, rel_tol=1e-10)
    assert result['qualification'] == 'unverified_pilot_fit'
    raw.write_bytes(b'changed')
    refused = subprocess.run(command, capture_output=True, text=True)
    assert refused.returncode != 0 and 'TENSILE_SOURCE_INVALID' in refused.stderr
    print('Synthetic tensile fit and changed-source refusal passed; no physical calibration.')
