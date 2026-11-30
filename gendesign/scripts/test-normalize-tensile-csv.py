#!/usr/bin/env python3
"""Synthetic end-to-end check of explicit tensile CSV conversion and fitting."""
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile

root=Path(__file__).resolve().parents[1]
cli=Path(os.environ['GENDESIGN_CLI']).resolve()
with tempfile.TemporaryDirectory(prefix='tensile-csv-') as temp:
    path=Path(temp); raw=path/'raw.csv'; mapping=path/'mapping.json'; out=path/'fit.json'
    raw.write_text('force_kN,axial_percent,lateral_percent\n0.1,0,-0.001\n0.2,0.05,-0.016\n0.3,0.1,-0.031\n0.4,0.15,-0.046\n')
    settings={'specimen_id':'synthetic','delimiter':',','force_column':'force_kN','force_to_n':1000,
              'axial_strain_column':'axial_percent','axial_strain_to_fraction':0.01,
              'transverse_strain_column':'lateral_percent','transverse_strain_to_fraction':0.01,
              'cross_section_m2':0.0001,'sample_start':0,'sample_end':4,'normalization_notes':'synthetic measured-column example'}
    mapping.write_text(json.dumps(settings))
    command=[sys.executable,str(root/'scripts/normalize-tensile-csv.py'),'--csv',str(raw),'--mapping',str(mapping),'--output',str(out)]
    subprocess.run(command,check=True,capture_output=True,text=True)
    normalized=json.loads(out.read_bytes())
    assert normalized['source_sha256']==hashlib.sha256(raw.read_bytes()).hexdigest()
    assert hashlib.sha256(mapping.read_bytes()).hexdigest() in normalized['normalization_description']
    fit=json.loads(subprocess.run([str(cli),'calibration-fit-tensile',str(out),str(raw)],check=True,capture_output=True,text=True).stdout)
    assert math.isclose(fit['young_modulus_pa'],2e9,rel_tol=1e-12)
    assert math.isclose(fit['poisson_ratio'],0.3,rel_tol=1e-12)
    assert fit['qualification']=='unverified_pilot_fit'
    before=out.read_bytes(); assert subprocess.run(command,capture_output=True).returncode!=0 and out.read_bytes()==before
    bad=path/'bad.csv';bad.write_text('force_kN,axial_percent,axial_percent,lateral_percent\n0.1,0,0,0\n')
    bad_output=path/'bad.json';bad_command=command.copy();bad_command[bad_command.index(str(raw))]=str(bad);bad_command[bad_command.index(str(out))]=str(bad_output)
    assert subprocess.run(bad_command,capture_output=True).returncode!=0 and not bad_output.exists()
    bad.write_text('force_kN,axial_percent,lateral_percent\n0.1,0,0\n0.2,,0\n0.3,0.1,0\n')
    assert subprocess.run(bad_command,capture_output=True).returncode!=0 and not bad_output.exists()
    bad.write_text('force_kN,axial_percent,lateral_percent\n0.1,0,0\n0.2,nan,0\n0.3,0.1,0\n')
    assert subprocess.run(bad_command,capture_output=True).returncode!=0 and not bad_output.exists()
    duplicate=path/'duplicate-mapping.json';duplicate.write_text('{"specimen_id":"one","specimen_id":"two"}')
    duplicate_command=bad_command.copy();duplicate_command[duplicate_command.index(str(mapping))]=str(duplicate)
    assert subprocess.run(duplicate_command,capture_output=True).returncode!=0 and not bad_output.exists()
    raw.write_text('changed')
    assert subprocess.run([str(cli),'calibration-fit-tensile',str(out),str(raw)],capture_output=True).returncode!=0
    print('Synthetic conversion and fit passed; invalid headers, rows, mappings, overwrite and changed source refused.')
