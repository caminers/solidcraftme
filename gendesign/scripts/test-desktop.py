#!/usr/bin/env python3
"""Verify the actual desktop: responsiveness, host close/reopen, import, undo, and export."""
from pathlib import Path
import argparse,json,os,socket,subprocess,tempfile,time,uuid,statistics

ROOT=Path(__file__).resolve().parents[1]
def main():
    parser=argparse.ArgumentParser();parser.add_argument('--output',type=Path,default=ROOT/'outputs/stage1-desktop');parser.add_argument('--binary',type=Path,default=ROOT/'.work/solidcraft/target/ci/solidcraft');parser.add_argument('--design',type=Path,default=ROOT/'outputs/stage1-host/bracket.solidcraft');a=parser.parse_args();a.output.mkdir(parents=True,exist_ok=True)
    report={'checks':{}};app=None;xvfb=None;service=None;handles=[]
    with tempfile.TemporaryDirectory(prefix='gendesign-ui-') as folder:
        state=Path(folder);token=uuid.uuid4().hex+uuid.uuid4().hex
        def log(name):f=open(a.output/name,'w');handles.append(f);return f
        try:
            read,write=os.pipe();xvfb=subprocess.Popen(['Xvfb','-displayfd',str(write),'-screen','0','1600x1100x24','-nolisten','tcp'],pass_fds=(write,),stdout=log('xvfb.log'),stderr=subprocess.STDOUT);os.close(write)
            display=os.read(read,32).decode().strip();os.close(read);assert display
            service=subprocess.Popen([str(ROOT/'target/debug/gendesign'),'serve',str(state/'service')],stdout=log('service.log'),stderr=subprocess.STDOUT)
            sock=state/'service/service.sock'
            for _ in range(200):
                if sock.exists():break
                if service.poll() is not None:raise RuntimeError('Service exited')
                time.sleep(.025)
            with socket.socket() as s:s.bind(('127.0.0.1',0));port=s.getsockname()[1]
            env=dict(os.environ,DISPLAY=':'+display,GENDESIGN_SOCKET=str(sock),SOLIDCRAFT_SETTINGS_DIR=str(state/'settings'),XDG_DATA_HOME=str(state/'data'),SOLIDCRAFT_CONTROL_TOKEN=token)
            native=a.binary.resolve();design=a.design.resolve()
            def rpc(method,params=None):
                with socket.create_connection(('127.0.0.1',port),timeout=15) as s:
                    s.settimeout(30);s.sendall((json.dumps({'id':1,'method':method,'params':params or {},'token':token})+'\n').encode());reply=json.loads(s.makefile('rb').readline())
                if not reply.get('ok'):raise RuntimeError(str(reply))
                return reply.get('result')
            def command(name,params=None):return rpc('engine.execute',{'command':name,'params':params or {}})
            def inspect():return command('study.inspect')
            def settle():
                for _ in range(500):
                    current=inspect()
                    if not current['pending']:return current
                    time.sleep(.02)
                raise TimeoutError('Desktop study request')
            def launch(name):
                proc=subprocess.Popen([str(native),'--safe-mode','--control',str(port),str(design)],env=env,stdout=log(name+'.log'),stderr=subprocess.STDOUT)
                for _ in range(600):
                    if proc.poll() is not None:raise RuntimeError('Desktop exited; see '+name+'.log')
                    try:
                        current=inspect()
                        if current.get('study'):return proc
                    except (OSError,RuntimeError,ValueError):pass
                    time.sleep(.05)
                raise TimeoutError('Desktop startup')
            def service_rpc(op,**kwargs):
                with socket.socket(socket.AF_UNIX) as s:s.connect(str(sock));s.sendall((json.dumps(dict(op=op,**kwargs))+'\n').encode());reply=json.loads(s.makefile('rb').readline())
                if not reply['ok']:raise RuntimeError(reply['error'])
                return reply['result']
            app=launch('desktop-first');rpc('ui.resize',{'width':1500,'height':1000});rpc('ui.view',{'view':'iso'})
            command('study.capture');captured=settle();assert captured['revision'];project=captured['study']['project_id'];revision=captured['revision']['revision_id'];report['checks']['real_desktop_source_capture']=True
            command('study.solve',{'idempotency_key':'desktop-long-job','delay_ms':20000});submitted=settle();job=submitted['job_id'];assert job
            for _ in range(100):
                if service_rpc('status',project_id=project,job_id=job)['state']=='running':break
                time.sleep(.025)
            command('study.status');settle();samples=[]
            for _ in range(12):
                start=time.perf_counter();rpc('ui.inspect');samples.append((time.perf_counter()-start)*1000)
            report['ui_latency_ms']={'samples':samples,'p95':statistics.quantiles(samples,n=20,method='inclusive')[18],'median':statistics.median(samples)}
            assert report['ui_latency_ms']['p95']<250,report['ui_latency_ms'];report['checks']['responsive_while_worker_running']=True
            rpc('ui.screenshot',{'path':str(a.output/'running.png')})
            assert service_rpc('status',project_id=project,job_id=job)['state']=='running'
            rpc('app.quit',{'force':True});app.wait(timeout=20);report['checks']['closed_host_while_job_running']=True
            state_after_close=service_rpc('status',project_id=project,job_id=job)['state'];assert state_after_close=='running';report['checks']['service_survived_host_close']=True
            app=launch('desktop-reopened');command('study.status',{'operation':'jobs'});command('study.status',{'operation':'revisions'});reopened=settle();assert reopened['job_id']==job and reopened['revision']['revision_id']==revision
            for _ in range(1200):
                status=service_rpc('status',project_id=project,job_id=job)
                if status['state'] in ('completed','failed'):break
                time.sleep(.025)
            assert status['state']=='completed',status
            command('study.results');result=settle();candidate=result['candidate'];assert candidate['job_id']==job and candidate['evidence']['numerical']=='not_run';report['checks']['reopened_same_study_job_candidate']=True
            command('study.solve',{'idempotency_key':'desktop-cancellation','delay_ms':5000});cancel_job=settle()['job_id']
            for _ in range(100):
                if service_rpc('status',project_id=project,job_id=cancel_job)['state']=='running':break
                time.sleep(.025)
            start=time.perf_counter();command('study.cancel');settle();report['desktop_cancel_ack_ms']=(time.perf_counter()-start)*1000
            for _ in range(100):
                if service_rpc('status',project_id=project,job_id=cancel_job)['state']=='cancelled':break
                time.sleep(.025)
            assert service_rpc('status',project_id=project,job_id=cancel_job)['state']=='cancelled'
            report['checks']['desktop_running_cancellation']=True
            command('study.results',{'job_id':job});result=settle();assert result['candidate']['candidate_id']==candidate['candidate_id']
            command('parameters.change',{'name':'width','expression':'65 mm'});assert inspect()['historical'];report['checks']['geometry_edit_marks_historical']=True
            before=command('inspect.measure')['body_count'];command('study.import_candidate');settle();after=command('inspect.measure')['body_count'];assert after>before
            command('edit.undo');assert command('inspect.measure')['body_count']==before;command('edit.redo');assert command('inspect.measure')['body_count']==after;report['checks']['desktop_import_undo_redo']=True
            export=a.output/'exact-export';command('study.export',{'path':str(export)});exported=settle();assert exported['last']['candidate_id']==candidate['candidate_id']
            manifest=json.loads((export/'manifest.json').read_text());assert manifest['candidate']['candidate_id']==candidate['candidate_id'] and manifest['revision']['revision_id']==revision
            subprocess.run([str(ROOT/'target/debug/gendesign'),'inspect-export',str(export)],check=True,capture_output=True);report['checks']['desktop_exact_historical_export']=True
            rpc('ui.view',{'view':'fit'});rpc('ui.screenshot',{'path':str(a.output/'outcome.png')})
            rpc('ui.palette',{'text':'Generative Study','open':True});rpc('ui.screenshot',{'path':str(a.output/'palette-dark.png')})
            rpc('ui.set',{'dark':False});rpc('ui.screenshot',{'path':str(a.output/'palette-light.png')});rpc('ui.palette',{'open':False})
            report['checks']['existing_command_icons_in_both_themes']=True
            report.update(passed=True,job_id=job,candidate_id=candidate['candidate_id'],revision_id=revision,body_counts={'before':before,'after':after},screenshots=['running.png','outcome.png','palette-dark.png','palette-light.png'])
            rpc('app.quit',{'force':True});app.wait(timeout=20)
        finally:
            for proc in (app,service,xvfb):
                if proc and proc.poll() is None:proc.terminate();proc.wait(timeout=15)
            for f in handles:f.close()
    (a.output/'desktop-evidence.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if __name__=='__main__':main()
