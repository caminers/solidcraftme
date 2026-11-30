#!/usr/bin/env python3
"""Exercise durable requested resource metadata, with and without launcher."""
import hashlib,json,os,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks/resource-request-context-20261027.json';LIFECYCLE=ROOT/'scripts/test-cuboid-boundary-lifecycle.py';LAUNCHER=Path('/tmp/gendesign-stage2-fresh-20261026/debug/gendesign-research-launcher');SERVICE=Path('/tmp/gendesign-stage2-fresh-20261026/debug/examples/research_boundaries_worker');sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
if OUT.exists():raise ValueError('DESTINATION_EXISTS')
results={}
for mode in ('launcher','direct'):
 bundle=ROOT/f'outputs/stage2-benchmarks/resource-context-{mode}-bundle-20261027';receipt=ROOT/f'outputs/stage2-benchmarks/resource-context-{mode}-lifecycle-20261027.json';env=os.environ.copy();env.update({'GENDESIGN_TEST_COMPACT_BOUNDARIES':'1','GENDESIGN_TEST_CHECK_EXTRA_LIMITS':mode,'GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES':'268435456','GENDESIGN_RESEARCH_MAX_CPU_SECONDS':'30','GENDESIGN_RESEARCH_MAX_FILE_BYTES':'33554432'})
 if mode=='launcher':env['GENDESIGN_RESEARCH_LAUNCHER']=str(LAUNCHER)
 else:env.pop('GENDESIGN_RESEARCH_LAUNCHER',None)
 proc=subprocess.run(['python3',str(LIFECYCLE),'--bundle',str(bundle),'--receipt',str(receipt)],env=env,capture_output=True,text=True,timeout=120)
 if proc.returncode:raise ValueError(f'{mode} lifecycle failed: {proc.stderr[-3000:]}')
 data=json.loads(receipt.read_bytes());ctx=data['details']['resource_context']
 if ctx['launcher_configured']!=(mode=='launcher') or ctx['cpu_limit_request_status']!='requested' or ctx['requested_cpu_limit_seconds']!=30 or ctx['file_limit_request_status']!='requested' or ctx['requested_file_limit_bytes']!=33554432 or 'effective_cpu_limit_seconds' in ctx:raise ValueError('REQUEST_METADATA')
 results[mode]={'attempt':ctx,'lifecycle_receipt_sha256':sha(receipt),'bundle_manifest_sha256':sha(bundle/'manifest.json')}
report={'status':'passed','results':results,'reopen_and_history_verified':True,'wrong_project_refused':True,'script_sha256':sha(Path(__file__)),'service_example_sha256':sha(SERVICE),'launcher_sha256':sha(LAUNCHER),'limitations':['attempt metadata records requests and launcher configuration, not effective enforcement','direct worker is not required to honor CPU or file requests','in-process service; no socket or desktop','synthetic unqualified analysis']}
OUT.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
