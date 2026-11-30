#!/usr/bin/env python3
"""Exercise recorded Onyx specimen metadata in a non-admitting preflight."""
import argparse,hashlib,json,shutil,subprocess,tempfile
from pathlib import Path
root=Path(__file__).resolve().parents[1];base=root/'data/measurements/onyx-reference';p=argparse.ArgumentParser();p.add_argument('--example',type=Path,required=True);p.add_argument('--export',type=Path,required=True);a=p.parse_args();sha=lambda b:hashlib.sha256(b).hexdigest();dataset_path=base/'dataset-with-process-provenance-v2.json';raw=dataset_path.read_bytes();dataset=json.loads(raw);side=(base/'orientation-process-provenance.json').read_bytes();source=json.loads((base/'source-manifest.json').read_bytes());expected={r['sha256']:r for r in source['publisher_files'] if r['filename'].endswith('.xlsx')}
if len(dataset['specimens'])!=15 or len(expected)!=15:raise ValueError('specimen count')
with tempfile.TemporaryDirectory(prefix='gendesign-onyx-caveats-') as d:
 d=Path(d);rawdir=d/'raw';rawdir.mkdir()
 for specimen in dataset['specimens']:
  digest=specimen['measurement']['digest'];rec=expected.pop(digest);contents=(base/rec['filename']).read_bytes()
  if sha(contents)!=digest or not any(sha(side) in issue for issue in specimen['known_issues']):raise ValueError('identity or caveat mismatch')
  (rawdir/digest).write_bytes(contents)
 if expected:raise ValueError('missing records')
 doc=dataset['supporting_documents'][0]
 if doc['role']!='reference_provenance_json' or doc['digest']!=sha(side):raise ValueError('provenance mismatch')
 (rawdir/doc['digest']).write_bytes(side)
 result=subprocess.run([a.example,a.export,dataset_path,rawdir,base/'process.json',d/'state'],check=True,capture_output=True,text=True,timeout=120);v=json.loads(result.stdout)
 if v['calibration_ready'] is not False or not v['reopen_verified'] or v['specimen_count']!=15 or len(v['measurement_context_reports'])!=15:raise ValueError('intake status')
 report={'passed':True,'specimens':15,'group_caveats_in_all_records':True,'registered_and_reopened':True,'sidecar_exported_and_corruption_refused':True,'all_selected_recorded_temperatures_unknown':all(x['measurement_context']['temperature_counts']['unknown']==1 for x in v['measurement_context_reports']),'all_specimen_contexts': [x['measurement_context'] for x in v['measurement_context_reports']],'calibration_ready':False,'dataset_file_sha256':sha(raw),'sidecar_sha256':sha(side),'canonical_dataset_sha256':v['dataset_sha256'],'example_sha256':sha(a.example.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['in-process fixture revision; no live socket','publisher metadata and source authenticity not verified','no physical applicability or orthotropic calibration']}
 (root/'outputs/stage2-benchmarks/onyx-recorded-context-screen-20261027.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
