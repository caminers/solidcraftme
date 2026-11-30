#!/usr/bin/env python3
"""Kill a service after a complete field blob is linked, before directory sync."""
import hashlib,json,os,sqlite3,subprocess,tempfile,time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];HELPER=Path('/tmp/gendesign-stage2-fresh-20261026/debug/examples/research_crash_helper');WORKER=Path('/tmp/gendesign-stage2-fresh-20261026/debug/examples/experimental_multicase_direct');EXPORT=Path('/tmp/gendesign-lifecycle-fixture');OUT=ROOT/'outputs/stage2-benchmarks/research-linked-blob-crash.json'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
with tempfile.TemporaryDirectory(prefix='gendesign-linked-blob-') as d:
 root=Path(d)/'service';marker=Path(d)/'partial.json';env=dict(os.environ,GENDESIGN_TEST_LINKED_BLOB_READY=str(marker));process=subprocess.Popen([HELPER,'start',root,EXPORT,WORKER],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.PIPE,text=True)
 try:
  deadline=time.monotonic()+30
  while True:
   if process.poll() is not None:raise RuntimeError('service exited before checkpoint: '+process.stderr.read())
   try:mark=json.loads(marker.read_text());break
   except (OSError,ValueError):
    if time.monotonic()>deadline:raise TimeoutError('partial write checkpoint not reached')
    time.sleep(.01)
  meta=json.loads((root/'crash-test-meta.json').read_text());project=meta['project'];job=meta['job'];db=root/'catalog.sqlite';target=root/'blobs'/mark['target'];partial=root/'blobs'/mark['temporary_name']
  if partial.parent!=root/'blobs' or not partial.name.startswith('.') or not target.is_file() or partial.stat().st_size!=mark['bytes'] or target.stat().st_size!=mark['bytes'] or sha(target)!=mark['target'] or sha(partial)!=mark['target'] or not os.path.samefile(target,partial):raise RuntimeError('invalid linked checkpoint')
  def snapshot():
   with sqlite3.connect(f'file:{db}?mode=ro',uri=True,timeout=3) as con:
    return con.execute('SELECT state,generation,result FROM research_jobs WHERE project=? AND id=?',(project,job)).fetchone(),con.execute('SELECT EXISTS(SELECT 1 FROM refs WHERE project=? AND digest=?)',(project,mark['target'])).fetchone()[0]
  before,ref=snapshot()
  if before[0]!='running' or before[2] is not None or ref:raise RuntimeError('incomplete artifact published')
  process.kill();process.wait(timeout=10);after,ref=snapshot()
  if after!=before or ref or not target.exists() or sha(target)!=mark['target'] or not os.path.samefile(target,partial):raise RuntimeError('linked blob invalid after kill')
  recovery_env={k:v for k,v in os.environ.items() if k!='GENDESIGN_TEST_LINKED_BLOB_READY'}
  recovered=subprocess.run([HELPER,'recover',root,WORKER],capture_output=True,text=True,check=True,timeout=60,env=recovery_env);final,ref=snapshot()
  if final[0]!='completed' or final[1]<=before[1] or not ref or not target.is_file() or target.stat().st_size!=mark['bytes'] or sha(target)!=mark['target']:raise RuntimeError('valid retry publication failed')
  receipt={'full_bytes':mark['bytes'],'artifact_sha256':mark['target'],'complete_target_unreferenced_after_kill':True,'temporary_hardlink_remains':partial.exists(),'old_generation':before[1],'new_generation':final[1],'retry_published_digest_checked_full_blob':True,'recovery':json.loads(recovered.stdout),'helper_sha256':sha(HELPER),'worker_sha256':sha(WORKER),'script_sha256':sha(Path(__file__)),'qualification':'research_only_unqualified','limitations':['test-hook service with explicit recovery, no live socket','one post-link boundary, not power-loss or filesystem durability proof','temporary hardlink remains; no reclamation tested','synthetic geometry and material']}
  OUT.write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
 finally:
  if process.poll() is None:process.kill();process.wait(timeout=10)
