#!/usr/bin/env python3
"""Check exported version-2 schema against its retained example and refusal cases."""
import argparse,copy,hashlib,json,subprocess,tempfile
from pathlib import Path
import jsonschema
root=Path(__file__).resolve().parents[1];p=argparse.ArgumentParser();p.add_argument('--cli',type=Path,required=True);a=p.parse_args();sha=lambda b:hashlib.sha256(b).hexdigest()
with tempfile.TemporaryDirectory(prefix='gendesign-schema-') as d:
 subprocess.run([a.cli,'schemas',d],check=True,capture_output=True,text=True);generated=Path(d)/'calibration_dataset_v2.schema.json';schema=json.loads(generated.read_bytes());saved=json.loads((root/'schemas/v2/calibration_dataset.schema.json').read_bytes())
 if schema!=saved:raise ValueError('checked-in schema differs from CLI')
 jsonschema.Draft202012Validator.check_schema(schema);validator=jsonschema.Draft202012Validator(schema);fixture=json.loads((root/'data/measurements/onyx-reference/dataset-with-process-provenance-v2.json').read_bytes())
 if not validator.is_valid(fixture):raise ValueError('valid fixture rejected')
 for version in (1,3):
  changed=copy.deepcopy(fixture);changed['schema_version']=version
  if validator.is_valid(changed):raise ValueError('wrong version accepted')
 for key,value in [('role','unknown'),('media_type','text/csv')]:
  changed=copy.deepcopy(fixture);changed['supporting_documents'][0][key]=value
  if validator.is_valid(changed):raise ValueError('invalid document accepted')
 report={'passed':True,'cli_schema_matches_repository':True,'version_2_fixture_accepted':True,'invalid_versions_roles_and_media_refused':True,'schema_sha256':sha(generated.read_bytes()),'cli_sha256':sha(a.cli.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['schema checks shape only; runtime identity, unique roles, bytes and provenance remain separate','no live socket or physical material qualification']};(root/'outputs/stage2-benchmarks/calibration-schema-v2-export.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
