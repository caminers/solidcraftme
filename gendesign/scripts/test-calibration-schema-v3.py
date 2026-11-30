#!/usr/bin/env python3
"""Check published multi-stream schema shape and legacy-version separation."""
import argparse,copy,hashlib,json,subprocess,tempfile
from pathlib import Path
import jsonschema
ROOT=Path(__file__).resolve().parents[1]
def sha(b):return hashlib.sha256(b).hexdigest()
def main():
    p=argparse.ArgumentParser();p.add_argument('--cli',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    if a.output.exists():raise ValueError('DESTINATION_EXISTS')
    with tempfile.TemporaryDirectory(dir=ROOT/'.work') as d:
        subprocess.run([str(a.cli),'schemas',d],check=True,capture_output=True,text=True);generated=(Path(d)/'calibration_dataset_v3.schema.json').read_bytes();schema=json.loads(generated);saved=json.loads((ROOT/'schemas/v3/calibration_dataset.schema.json').read_bytes())
        if schema!=saved:raise ValueError('SCHEMA_MISMATCH')
        jsonschema.Draft202012Validator.check_schema(schema);v3=jsonschema.Draft202012Validator(schema);v2=jsonschema.Draft202012Validator(json.loads((ROOT/'schemas/v2/calibration_dataset.schema.json').read_bytes()))
        fixture=json.loads((ROOT/'data/measurements/onyx-reference/dataset-with-process-provenance-v2.json').read_bytes());fixture['schema_version']=3;fixture['additional_streams']=[{'specimen_id':fixture['specimens'][0]['specimen_id'],'channel':'optical_strain','measurement':{'digest':'a'*64,'role':'raw_measurements','media_type':'text/csv','bytes':8},'origin':'converted_measurement_file','original_sha256':None}]
        if not v3.is_valid(fixture):raise ValueError('V3_SHAPE_REJECTED')
        for version in (1,2,4):
            changed=copy.deepcopy(fixture);changed['schema_version']=version
            if v3.is_valid(changed):raise ValueError('WRONG_VERSION_ACCEPTED')
        legacy=copy.deepcopy(fixture);legacy['schema_version']=2
        if v2.is_valid(legacy):raise ValueError('V2_STREAM_ACCEPTED')
        bad=copy.deepcopy(fixture);bad['additional_streams'][0]['unrecognized']=True
        if v3.is_valid(bad):raise ValueError('UNKNOWN_FIELD_ACCEPTED')
        report={'status':'passed','v3_shape_accepted':True,'v2_rejects_stream_field':True,'wrong_version_and_unknown_field_refused':True,'schema_sha256':sha(generated),'cli_sha256':sha(a.cli.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['schema checks structure only; runtime checks references, uniqueness, size and hashes','association and synchronization remain unverified']}
        with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
        print('Version 3 schema and legacy separation passed.')
if __name__=='__main__':main()
