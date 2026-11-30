#!/usr/bin/env python3
"""Create a distinct, unverified Onyx dataset manifest with group-specific caveats."""
import argparse,hashlib,json,uuid
from pathlib import Path
root=Path(__file__).resolve().parents[1];base=root/'data/measurements/onyx-reference';p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);a=p.parse_args();sha=lambda b:hashlib.sha256(b).hexdigest()
raw=(base/'dataset.json').read_bytes();source=(base/'source-manifest.json').read_bytes();side=(base/'orientation-process-provenance.json').read_bytes();dataset=json.loads(raw);publisher=json.loads(source);provenance=json.loads(side)
if provenance['source_manifest_sha256']!=sha(source) or provenance['dataset_doi']!=publisher['dataset_doi'] or provenance['status']!='publisher_reported_unverified':raise ValueError('provenance identity mismatch')
records={r['sha256']:Path(r['filename']).stem for r in publisher['publisher_files'] if r['filename'].endswith('.xlsx')}
labels={x['label']:x['group'] for x in provenance['specimens']}
if len(records)!=15 or len(labels)!=15 or set(records.values())!=set(labels):raise ValueError('specimen mapping ambiguous')
notes={'0':'Publisher reports 0-degree flat build with 15 concentric walls.', '45':'Publisher reports plus/minus 45-degree flat build with one wall.', '90':'Publisher reports 90-degree vertical build; wall count not established.'}
for specimen in dataset['specimens']:
 label=records.pop(specimen['measurement']['digest']);group=labels[label]
 specimen['known_issues'].append(notes[group]+' Group differences include build and process changes; orientation alone is not isolated.')
 specimen['known_issues'].append('Group process provenance is unverified; sidecar SHA-256: '+sha(side))
if records:raise ValueError('missing specimens')
dataset['dataset_id']=str(uuid.uuid5(uuid.NAMESPACE_URL,'gendesign:onyx-process-caveats:'+sha(raw)+':'+sha(side)))
if a.output.exists():raise ValueError('output exists')
with a.output.open('x',encoding='utf-8') as f:json.dump(dataset,f,indent=2);f.write('\n')
print(json.dumps({'dataset_id':dataset['dataset_id'],'specimens':len(dataset['specimens']),'source_manifest_sha256':sha(raw),'provenance_sha256':sha(side),'status':'recorded_unverified'},indent=2))
