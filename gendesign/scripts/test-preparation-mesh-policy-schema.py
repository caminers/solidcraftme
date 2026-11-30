#!/usr/bin/env python3
"""Check the exported preparation policy schema against its runtime contract."""
import copy
import json
import subprocess
import tempfile
from pathlib import Path
import jsonschema

root = Path(__file__).resolve().parents[1]
cli = root / 'target/debug/gendesign'
with tempfile.TemporaryDirectory() as temp:
    subprocess.run([str(cli), 'schemas', temp], check=True)
    generated = json.loads((Path(temp) / 'request.schema.json').read_text())
    checked_in = json.loads((root / 'schemas/v1/request.schema.json').read_text())
    assert generated == checked_in
    jsonschema.Draft202012Validator.check_schema(generated)
    validator = jsonschema.Draft202012Validator(generated)
    req = {'op': 'research_prepare_multi', 'project_id': 'p', 'revision_id': 'r',
           'preparation': {'schema_version': 1, 'mesh': {'nodes_m': [], 'cells': []}, 'material': {}, 'cases': []}}
    assert validator.is_valid(req)
    req['preparation']['mesh_screen_policy'] = {'schema_version': 1, 'near_node_tolerance_m': 1e-9}
    assert validator.is_valid(req)
    req['preparation']['mesh_screen_policy']['require_rectilinear_partition'] = True
    assert validator.is_valid(req)
    req['preparation']['mesh_screen_policy']['require_cell_injectivity'] = True
    assert validator.is_valid(req)
    for policy in [{'schema_version': 1, 'near_node_tolerance_m': 1e-9, 'require_rectilinear_partition': None}, {'schema_version': 1, 'near_node_tolerance_m': 1e-9, 'require_cell_injectivity': None}, None, {'schema_version': 2, 'near_node_tolerance_m': 1e-9},
                   {'schema_version': 1, 'near_node_tolerance_m': 0},
                   {'schema_version': 1, 'near_node_tolerance_m': 1e-9, 'extra': True}]:
        invalid = copy.deepcopy(req)
        invalid['preparation']['mesh_screen_policy'] = policy
        assert not validator.is_valid(invalid)
print('Preparation mesh policy schema passed; runtime and mesh checks remain separate.')
