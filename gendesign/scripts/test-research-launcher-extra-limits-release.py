#!/usr/bin/env python3
"""Check noncooperative Linux CPU and file limits plus research lifecycle."""
import hashlib,json,os,resource,signal,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];BUILD=Path('/tmp/gendesign-stage2-fresh-20261026/debug');LAUNCHER=BUILD/'gendesign-research-launcher';WORKER=Path('/tmp/gendesign-stage2-fresh-20261026/release/gendesign-research-worker');SERVICE=BUILD/'examples/research_tight_capture_multicase';HOST=ROOT/'.work/solidcraft/target/ci/examples/experimental_capture';CASE=ROOT/'outputs/stage2-benchmarks/native-six-conservative-case.json';OUT=ROOT/'outputs/stage2-benchmarks/research-launcher-extra-limits-release-20261027.json'
CPU='GENDESIGN_RESEARCH_MAX_CPU_SECONDS';FILE='GENDESIGN_RESEARCH_MAX_FILE_BYTES';MEM='GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES';sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 if OUT.exists():raise ValueError('DESTINATION_EXISTS')
 with tempfile.TemporaryDirectory(prefix='gendesign-extra-limit-') as tmp:
  tmp=Path(tmp);probe=tmp/'probe.py';probe.write_text('''#!/usr/bin/python3
import json,os,resource,sys
c=resource.getrlimit(resource.RLIMIT_CPU); f=resource.getrlimit(resource.RLIMIT_FSIZE)
def raise_hard(kind):
 try: resource.setrlimit(kind,(resource.RLIM_INFINITY,resource.RLIM_INFINITY)); return True
 except (ValueError,PermissionError,OSError): return False
try:
 with open(sys.argv[2],'wb') as out: out.write(b'x'*(2*1024*1024))
 fail=False
except OSError: fail=True
print(json.dumps({'cpu':c,'file':f,'cpu_raised':raise_hard(resource.RLIMIT_CPU),'file_raised':raise_hard(resource.RLIMIT_FSIZE),'write_failed':fail,'file_size':os.path.getsize(sys.argv[2]),'extra_env_present':any(k in os.environ for k in ('GENDESIGN_RESEARCH_MAX_CPU_SECONDS','GENDESIGN_RESEARCH_MAX_FILE_BYTES'))}))
''');probe.chmod(0o700);env=os.environ.copy();env.update({MEM:str(128*1024**2),CPU:'4',FILE:str(1024**2)});dest=tmp/'limit.bin'
  def run(en,preexec_fn=None):return subprocess.run([str(LAUNCHER),str(probe),'input',str(dest)],env=en,preexec_fn=preexec_fn,capture_output=True,text=True,timeout=20)
  first=run(env);first.check_returncode();result=json.loads(first.stdout)
  if result!={'cpu':[4,4],'file':[1024**2,1024**2],'cpu_raised':False,'file_raised':False,'write_failed':True,'file_size':1024**2,'extra_env_present':False}:raise ValueError(f'LIMIT_PROBE {result}')
  def lower():resource.setrlimit(resource.RLIMIT_CPU,(2,2));resource.setrlimit(resource.RLIMIT_FSIZE,(1024**2,1024**2))
  higher=env.copy();higher[FILE]=str(2*1024**2);strict=run(higher,lower);strict.check_returncode();strict_result=json.loads(strict.stdout)
  if strict_result['cpu']!=[2,2] or strict_result['file']!=[1024**2,1024**2] or strict_result['cpu_raised'] or strict_result['file_raised']:raise ValueError('INHERITED_LIMITS')
  for key,value,error in ((CPU,'0','RESEARCH_CPU_LIMIT_INVALID'),(CPU,'86401','RESEARCH_CPU_LIMIT_INVALID'),(FILE,'bad','RESEARCH_FILE_LIMIT_INVALID'),(FILE,'1024','RESEARCH_FILE_LIMIT_INVALID')):
   bad=env.copy();bad[key]=value;r=run(bad)
   if r.returncode==0 or error not in r.stderr or r.stdout:raise ValueError('INVALID_LIMIT_ACCEPTED')
  spinner=tmp/'spin.py';spinner.write_text('#!/usr/bin/python3\nwhile True: pass\n');spinner.chmod(0o700);spin_env=env.copy();spin_env[CPU]='1';spin=subprocess.run([str(LAUNCHER),str(spinner),'input','output'],env=spin_env,capture_output=True,text=True,timeout=15)
  if spin.returncode!=-signal.SIGKILL:raise ValueError(f'CPU_LIMIT_NOT_ENFORCED {spin.returncode}')
  capture=tmp/'capture';host=json.loads(subprocess.run([str(HOST),str(capture)],check=True,capture_output=True,text=True,timeout=90).stdout);lifecycle=env.copy();lifecycle.update({MEM:str(1024**3),CPU:'120',FILE:str(64*1024**2),'GENDESIGN_RESEARCH_LAUNCHER':str(LAUNCHER)})
  finished=subprocess.run([str(SERVICE),str(capture/'request.json'),str(CASE),str(WORKER)],env=lifecycle,check=False,capture_output=True,text=True,timeout=300)
  if finished.returncode:
   failure={'status':'failed','stage':'supervised_large_synthetic_lifecycle','returncode':finished.returncode,'stderr_tail':finished.stderr[-5000:],'stdout_tail':finished.stdout[-5000:],'passed_limit_probe':result,'passed_stricter_probe':strict_result,'cpu_bound_process_killed':True,'launcher_sha256':sha(LAUNCHER),'worker_sha256':sha(WORKER),'service_sha256':sha(SERVICE),'script_sha256':sha(Path(__file__))}
   OUT.write_text(json.dumps(failure,indent=2)+'\n');raise ValueError('SUPERVISED_LIFECYCLE_FAILED: '+finished.stderr[-2000:])
  result_lifecycle=json.loads(finished.stdout)
  if not result_lifecycle['supervised_publication'] or not result_lifecycle['export_verified'] or not result_lifecycle['field_ids_and_counts_verified'] or result_lifecycle['qualification']!='research_only_unqualified':raise ValueError('LIFECYCLE')
  report={'status':'passed','worker_build_profile':'release','probe':result,'stricter_inherited_probe':strict_result,'invalid_limits_refused_before_exec':True,'cpu_bound_process_killed':True,'cpu_signal':int(signal.SIGKILL),'host_capture':host,'supervised_result':result_lifecycle,'launcher_sha256':sha(LAUNCHER),'worker_sha256':sha(WORKER),'service_sha256':sha(SERVICE),'launcher_source_sha256':sha(ROOT/'crates/analysis/src/bin/gendesign-research-launcher.rs'),'resource_source_sha256':sha(ROOT/'crates/analysis/src/worker_resource.rs'),'script_sha256':sha(Path(__file__)),'limitations':['Linux per-process CPU and per-file size limits, not aggregate quotas or a security sandbox','CPU and file requests not persisted in attempt metadata','supervisor and host remain outside these limits','in-process lifecycle, not live socket or desktop','synthetic input and unqualified geometry and material']}
 OUT.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({'status':report['status'],'cpu_bound_process_killed':True,'per_file_limit_enforced':True,'supervised_publication':True},indent=2))
if __name__=='__main__':main()
