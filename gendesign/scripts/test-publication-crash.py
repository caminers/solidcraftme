#!/usr/bin/env python3
"""Kill the real daemon after candidate insertion but before SQLite commit, then recover."""
from pathlib import Path
import argparse,json,os,runpy,socket,subprocess,tempfile,time
ROOT=Path(__file__).resolve().parents[1]

def main():
    p=argparse.ArgumentParser();p.add_argument('--binary',type=Path,required=True);p.add_argument('--output',type=Path,default=ROOT/'outputs/stage1-publication-crash');a=p.parse_args();a.output.mkdir(parents=True,exist_ok=True)
    fixture=runpy.run_path(str(ROOT/'scripts/test-service.py'))['fixture'];process=None
    with tempfile.TemporaryDirectory(prefix='gendesign-pub-') as directory:
        state=Path(directory);marker=state/'publication-ready.json';sock=state/'service.sock';log=open(a.output/'service.log','w')
        def rpc(op,**kwargs):
            with socket.socket(socket.AF_UNIX) as s:
                s.settimeout(10);s.connect(str(sock));s.sendall((json.dumps(dict(op=op,**kwargs))+'\n').encode());reply=json.loads(s.makefile('rb').readline())
            if not reply['ok']:raise RuntimeError(reply['error'])
            return reply['result']
        def start(fault):
            env=dict(os.environ)
            if fault:env['GENDESIGN_TEST_PUBLICATION_READY']=str(marker)
            else:env.pop('GENDESIGN_TEST_PUBLICATION_READY',None)
            proc=subprocess.Popen([str(a.binary),'serve',str(state)],env=env,stdout=log,stderr=log)
            for _ in range(200):
                if proc.poll() is not None:raise RuntimeError('Fault-test service exited')
                try:rpc('capabilities');return proc
                except (OSError,RuntimeError):time.sleep(.025)
            raise TimeoutError('Startup')
        try:
            process=start(True);revision=rpc('capture',capture=fixture());project=revision['study']['project_id'];job=rpc('submit',project_id=project,revision_id=revision['revision_id'],idempotency_key='publication-crash',delay_ms=25)['job_id']
            for _ in range(400):
                if marker.exists():break
                time.sleep(.025)
            assert marker.exists(),'Publication checkpoint not reached; build with gendesign-service/test-hooks'
            boundary=json.loads(marker.read_text());assert boundary['job_id']==job
            assert rpc('results',project_id=project,job_id=job)['candidate'] is None,'Uncommitted candidate became visible'
            process.kill();process.wait(timeout=10);process=start(False)
            recovered=rpc('results',project_id=project,job_id=job);assert recovered['job']['state']=='interrupted' and recovered['candidate'] is None
            rpc('retry',project_id=project,job_id=job)
            for _ in range(400):
                result=rpc('results',project_id=project,job_id=job)
                if result['job']['state'] in ('completed','failed'):break
                time.sleep(.025)
            assert result['job']['state']=='completed' and result['candidate']['attempt_generation']>boundary['generation']
            report={'passed':True,'publication_boundary':boundary['boundary'],'uncommitted_candidate_invisible':True,'crash_rolled_back_candidate':True,'recovered_state':recovered['job']['state'],'retry_generation':result['candidate']['attempt_generation'],'candidate_id':result['candidate']['candidate_id']}
            (a.output/'publication-evidence.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
        finally:
            if process and process.poll() is None:process.terminate();process.wait(timeout=10)
            log.close()
if __name__=='__main__':main()
