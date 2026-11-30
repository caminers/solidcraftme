#!/usr/bin/env python3
"""Kill a test-hook service after first-case import and verify recovery/fencing."""
import hashlib,json,os,sqlite3,subprocess,tempfile,time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];HELPER=Path('/tmp/gendesign-stage2-fresh-20261026/debug/examples/research_crash_helper');WORKER=Path('/tmp/gendesign-stage2-fresh-20261026/debug/examples/experimental_multicase_direct');EXPORT=Path('/tmp/gendesign-lifecycle-fixture');OUT=ROOT/'outputs/stage2-benchmarks/research-import-crash.json'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
with tempfile.TemporaryDirectory(prefix='gendesign-import-crash-') as d:
 root=Path(d)/'service';marker=Path(d)/'first-case.json';env=dict(os.environ,GENDESIGN_TEST_RESEARCH_IMPORT_READY=str(marker));process=subprocess.Popen([HELPER,'start',root,EXPORT,WORKER],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE,text=True)
 try:
  deadline=time.monotonic()+30
  while True:
   if process.poll() is not None:raise RuntimeError('service exited before checkpoint: '+process.stderr.read())
   try:checkpoint=json.loads(marker.read_text());break
   except (OSError,ValueError):
    if time.monotonic()>deadline:raise TimeoutError('import checkpoint not reached')
    time.sleep(.01)
  meta=json.loads((root/'crash-test-meta.json').read_text());project=meta['project'];job_id=meta['job'];db=root/'catalog.sqlite'
  def snapshot():
   with sqlite3.connect(f'file:{db}?mode=ro',uri=True,timeout=3) as connection:
    return connection.execute('SELECT state,generation,result FROM research_jobs WHERE project=? AND id=?',(project,job_id)).fetchone(),{row[0] for row in connection.execute('SELECT digest FROM refs WHERE project=?',(project,))}
  before,refs=snapshot(); staged={a['digest'] for a in checkpoint['artifacts']}-refs
  if before[0]!='running' or before[2] is not None or not staged or not all((root/'blobs'/h).is_file() for h in staged):raise RuntimeError('invalid pre-crash state')
  process.kill();process.wait(timeout=10);after,after_refs=snapshot()
  if after!=before or after_refs!=refs:raise RuntimeError('partial result became visible')
  recovered=subprocess.run([HELPER,'recover',root,WORKER],capture_output=True,text=True,check=True,timeout=60,env={k:v for k,v in os.environ.items() if k!='GENDESIGN_TEST_RESEARCH_IMPORT_READY'});final,final_refs=snapshot()
  if final[0]!='completed' or final[1]<=before[1] or final[2] is None or not (final_refs-refs):raise RuntimeError('recovery failed')
  receipt={'boundary':checkpoint['boundary'],'first_case':checkpoint['case_id'],'staged_unreferenced_blobs':len(staged),'old_generation':before[1],'new_generation':final[1],'partial_result_invisible_after_kill':True,'retry_completed':True,'recovery':json.loads(recovered.stdout),'helper_sha256':sha(HELPER),'worker_sha256':sha(WORKER),'script_sha256':sha(Path(__file__)),'qualification':'research_only_unqualified','limitations':['test-hook in-process service, explicit recovery; no live socket','crash between case imports, not within an individual blob write or power-loss simulation','unreferenced blobs remain; no reclamation demonstrated','synthetic unqualified geometry and material']}
  OUT.write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
 finally:
  if process.poll() is None:process.kill();process.wait(timeout=10)
