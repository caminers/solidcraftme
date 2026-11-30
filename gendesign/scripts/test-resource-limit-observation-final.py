#!/usr/bin/env python3
"""Test point-in-time child limits and durable status using a delayed trusted worker."""
import hashlib,json,os,resource,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks/resource-limit-observation-final-20261027.json';LIFECYCLE=ROOT/'scripts/test-cuboid-boundary-lifecycle.py';LAUNCHER=Path('/tmp/gendesign-stage2-fresh-20261026/debug/gendesign-research-launcher');WORKER=Path('/tmp/gendesign-stage2-fresh-20261026/debug/examples/experimental_multicase_direct');SERVICE=Path('/tmp/gendesign-stage2-fresh-20261026/debug/examples/research_boundaries_worker');sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
if OUT.exists():raise ValueError('DESTINATION_EXISTS')
for res,requested in ((resource.RLIMIT_CPU,30),(resource.RLIMIT_FSIZE,33554432),(resource.RLIMIT_AS,268435456)):
 soft,hard=resource.getrlimit(res)
 if (soft!=resource.RLIM_INFINITY and soft<=requested) or (hard!=resource.RLIM_INFINITY and hard<=requested):raise ValueError('INHERITED_LIMIT_WOULD_INVALIDATE_DIRECT_CONTROL')
results={}
with tempfile.TemporaryDirectory(prefix='gendesign-limit-observe-') as td:
 wrapper=Path(td)/'worker.py';wrapper.write_text('#!/usr/bin/python3\nimport os,sys,time\ntime.sleep(0.4)\nos.execv('+repr(str(WORKER))+',['+repr(str(WORKER))+']+sys.argv[1:])\n');wrapper.chmod(0o700);wrapper_hash=sha(wrapper)
 for mode in ('launcher','direct'):
  bundle=ROOT/f'outputs/stage2-benchmarks/limit-observation-final-{mode}-bundle-20261027';receipt=ROOT/f'outputs/stage2-benchmarks/limit-observation-final-{mode}-lifecycle-20261027.json';env=os.environ.copy();env.update({'GENDESIGN_TEST_WORKER_PATH':str(wrapper),'GENDESIGN_TEST_COMPACT_BOUNDARIES':'1','GENDESIGN_TEST_CHECK_EXTRA_LIMITS':mode,'GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES':'268435456','GENDESIGN_RESEARCH_MAX_CPU_SECONDS':'30','GENDESIGN_RESEARCH_MAX_FILE_BYTES':'33554432'})
  if mode=='launcher':env['GENDESIGN_RESEARCH_LAUNCHER']=str(LAUNCHER)
  else:env.pop('GENDESIGN_RESEARCH_LAUNCHER',None)
  proc=subprocess.run(['python3',str(LIFECYCLE),'--bundle',str(bundle),'--receipt',str(receipt)],env=env,capture_output=True,text=True,timeout=120)
  if proc.returncode:raise ValueError(f'{mode} lifecycle failed: {proc.stderr[-3000:]}')
  data=json.loads(receipt.read_bytes());ctx=data['details']['resource_context'];observation=ctx['limit_observation']
  if mode=='launcher':
   if observation is None or observation['status']!='requested_limits_observed_at_sample' or observation['cpu_seconds']['hard']>30 or observation['file_bytes']['hard']>33554432 or observation['virtual_bytes']['hard']>268435456:raise ValueError('OBSERVATION_INVALID')
  elif observation is not None:raise ValueError('DIRECT_WORKER_FALSE_OBSERVATION')
  results[mode]={'attempt':ctx,'lifecycle_receipt_sha256':sha(receipt),'bundle_manifest_sha256':sha(bundle/'manifest.json')}
report={'status':'passed','results':results,'reopen_and_history_verified':True,'direct_unlimited_control_has_no_observation':True,'wrapper_sha256':wrapper_hash,'service_example_sha256':sha(SERVICE),'launcher_sha256':sha(LAUNCHER),'worker_sha256':sha(WORKER),'script_sha256':sha(Path(__file__)),'limitations':['single best-effort /proc observation before child reaping, not proof of lifetime enforcement','not aggregate memory, CPU or disk containment and not a security sandbox','null means not observed, not necessarily unenforced','in-process service, synthetic unqualified geometry and material']}
OUT.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
