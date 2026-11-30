#!/usr/bin/env python3
"""Create a version-2 unverified dataset that includes its provenance sidecar."""
import argparse,hashlib,json,uuid
from pathlib import Path
root=Path(__file__).resolve().parents[1];base=root/'data/measurements/onyx-reference';p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args();sha=lambda b:hashlib.sha256(b).hexdigest();source=(base/'dataset-with-process-caveats.json').read_bytes();side=(base/'orientation-process-provenance.json').read_bytes();dataset=json.loads(source)
if dataset['schema_version']!=1 or len(dataset['specimens'])!=15 or any(not any(sha(side) in issue for issue in s['known_issues']) for s in dataset['specimens']):raise ValueError('source or sidecar mismatch')
dataset['schema_version']=2;dataset['dataset_id']=str(uuid.uuid5(uuid.NAMESPACE_URL,'gendesign:onyx-provenance-v2:'+sha(source)+':'+sha(side)))
dataset['supporting_documents']=[{'digest':sha(side),'role':'reference_provenance_json','media_type':'application/json','bytes':len(side)}]
if a.output.exists():raise ValueError('output exists')
with a.output.open('x',encoding='utf-8') as f:json.dump(dataset,f,indent=2);f.write('\n')
print(json.dumps({'dataset_id':dataset['dataset_id'],'sidecar_sha256':sha(side),'specimens':15,'status':'recorded_unverified'},indent=2))
