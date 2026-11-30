#!/usr/bin/env python3
"""Exercise the real daemon and worker processes, including abrupt restart and exact export."""
from pathlib import Path
import argparse, hashlib, io, json, os, socket, sqlite3, subprocess, tempfile, time, uuid, zipfile

ROOT=Path(__file__).resolve().parents[1]
def normalized(v):
    if isinstance(v,float) and v==0:return 0
    if isinstance(v,dict):return {k:normalized(x) for k,x in v.items()}
    if isinstance(v,list):return [normalized(x) for x in v]
    return v
def canonical(v):return json.dumps(normalized(v),sort_keys=True,separators=(',',':'),ensure_ascii=False).encode()
def sha(b):return hashlib.sha256(b).hexdigest()

def fixture():
    study=dict(schema_version=1,project_id=str(uuid.uuid4()),study_id=str(uuid.uuid4()),title='Original process-test fixture',regions=[dict(name='mount',body='Fixture',face='F1:+x',role='support')],load_cases=[dict(name='mount',region='mount',force_n=[0.,0.,0.],fixed_dofs=[True]*3)],process_profile={'schema_version':1,'provisional':True,'printer':{'id':'custom-fixture'}},material_card=None,objective={'kind':'minimum_compliance','material_fraction':0.5},service_temperature_k=293.15,load_duration_s=1.,build_rotation=[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]])
    native={'format':'solidcraft/38','gendesign_study':study}
    bio=io.BytesIO()
    with zipfile.ZipFile(bio,'w') as z:
        z.writestr('3D/3dmodel.model','<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:ft="https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10"><resources><object id="2" ft:faces="1"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/></vertices><triangles><triangle v1="0" v2="1" v3="2" ft:face="0"/></triangles></mesh></object></resources><build><item objectid="2"/></build></model>')
    return dict(study=study,host_commit=json.loads((ROOT/'integrations/solidcraft/receipt.json').read_text())['host_commit'],source={'media_type':'application/vnd.solidcraft+json','bytes':list(canonical(native))},surface={'media_type':'model/3mf','bytes':list(bio.getvalue())},face_map={'bindings':[dict(body='Fixture',face='F1:+x',object_id=2,face_index=0,exact=True)]},geometry_fingerprint=sha(canonical({'format':'solidcraft/38'})),source_units='millimeter',source_to_analysis_scale=0.001)

def main():
    p=argparse.ArgumentParser();p.add_argument('--binary',type=Path,default=ROOT/'target/debug/gendesign');p.add_argument('--output',type=Path,default=ROOT/'outputs/stage1-service');a=p.parse_args();a.output.mkdir(parents=True,exist_ok=True)
    report={'checks':{},'status_latency_ms':[]};process=None
    with tempfile.TemporaryDirectory(prefix='gendesign-s1-') as folder:
        state=Path(folder);sock=state/'service.sock';log=open(a.output/'service.log','w')
        def rpc(op,**kwargs):
            with socket.socket(socket.AF_UNIX) as s:
                s.settimeout(10);s.connect(str(sock));s.sendall(canonical(dict(op=op,**kwargs))+b'\n');reply=json.loads(s.makefile('rb').readline())
            if not reply['ok']:raise RuntimeError(reply['error'])
            return reply['result']
        def fails(op,**kwargs):
            try:rpc(op,**kwargs)
            except RuntimeError:return
            raise AssertionError('Expected refusal: '+op)
        def start():
            proc=subprocess.Popen([str(a.binary),'serve',str(state)],stdout=log,stderr=log)
            for _ in range(200):
                if proc.poll() is not None:raise RuntimeError('Service exited')
                try:rpc('capabilities');return proc
                except (OSError,RuntimeError):time.sleep(.025)
            raise TimeoutError('Service startup')
        def until(job,states):
            for _ in range(500):
                value=rpc('status',project_id=project,job_id=job)
                if value['state'] in states:return value
                time.sleep(.02)
            raise TimeoutError('Job transition: '+job)
        try:
            process=start();report['capabilities']=rpc('capabilities')
            assert report['capabilities']['generation_available'] is True
            assert report['capabilities']['generation_backend']=='gendesign-topopt-v1'
            assert os.stat(sock).st_mode & 0o777==0o600
            second=subprocess.run([str(a.binary),'serve',str(state)],capture_output=True,text=True,timeout=10);assert second.returncode and 'SERVICE_ALREADY_RUNNING' in second.stderr
            report['checks']['exclusive_service_and_socket_permissions']=True
            capture=fixture();revision=rpc('capture',capture=capture);project=revision['study']['project_id'];study=revision['study']['study_id']
            request=dict(project_id=project,revision_id=revision['revision_id'],idempotency_key='recovery',delay_ms=1800)
            job=rpc('submit',**request)['job_id'];assert rpc('submit',**request)['job_id']==job;fails('submit',**dict(request,delay_ms=1900));report['checks']['idempotent_submission']=True
            running=until(job,{'running'});events=rpc('events',project_id=project,job_id=job,after=0)
            for _ in range(100):
                workers=[x['event']['worker_pid'] for x in events['events'] if 'worker_pid' in x['event']]
                if workers:break
                time.sleep(.01);events=rpc('events',project_id=project,job_id=job,after=0)
            assert workers and workers[0]!=process.pid;report['worker_pid']=workers[0];report['checks']['separate_worker_process']=True
            process.kill();process.wait(timeout=10);process=start();assert rpc('status',project_id=project,job_id=job)['state']=='interrupted';rpc('retry',project_id=project,job_id=job);completed=until(job,{'completed','failed'});assert completed['state']=='completed' and completed['generation']>running['generation'];report['checks']['abrupt_restart_retry_and_fencing']=True
            candidate=rpc('results',project_id=project,job_id=job)['candidate'];assert candidate['geometry']['digest']==revision['surface']['digest'];assert candidate['evidence']['numerical']=='not_run'
            cancel=rpc('submit',**dict(request,idempotency_key='cancel',delay_ms=5000))['job_id'];until(cancel,{'running'})
            t=time.perf_counter();rpc('cancel',project_id=project,job_id=cancel);report['status_latency_ms'].append((time.perf_counter()-t)*1000)
            assert until(cancel,{'cancelled','completed','failed'})['state']=='cancelled';assert rpc('results',project_id=project,job_id=cancel)['candidate'] is None;report['checks']['running_cancellation_no_publication']=True
            fails('status',project_id=str(uuid.uuid4()),job_id=job);fails('artifact',project_id=str(uuid.uuid4()),digest=revision['source']['digest']);report['checks']['project_isolation']=True
            capture['study']['title']='New draft after old outcome';capture['source']['bytes']=list(canonical({'format':'solidcraft/38','gendesign_study':capture['study']}));rpc('capture',capture=capture)
            export=state/'exact-export';command=[str(a.binary),'export',str(sock),project,candidate['candidate_id'],str(export)];subprocess.run(command,check=True,capture_output=True);manifest=json.loads((export/'manifest.json').read_text());assert manifest['revision']['study']['title']=='Original process-test fixture'
            assert sha((export/'candidate.3mf').read_bytes())==candidate['geometry']['digest'];assert sha((export/'blobs'/candidate['geometry']['digest']).read_bytes())==candidate['geometry']['digest'];subprocess.run([str(a.binary),'inspect-export',str(export)],check=True,capture_output=True);assert subprocess.run(command,capture_output=True).returncode;report['checks']['exact_export_and_no_overwrite']=True
            (export/'blobs'/candidate['geometry']['digest']).write_bytes(b'corrupt');assert subprocess.run([str(a.binary),'inspect-export',str(export)],capture_output=True).returncode;report['checks']['export_corruption_detection']=True
            db=sqlite3.connect(state/'catalog.sqlite')
            try:db.execute("UPDATE revisions SET data='{}'")
            except sqlite3.DatabaseError:report['checks']['database_revision_immutability']=True
            else:raise AssertionError('Revision mutated')
            db.close();cursor=rpc('events',project_id=project,job_id=job,after=0)['cursor'];assert rpc('events',project_id=project,job_id=job,after=cursor)['events']==[];report['checks']['resumable_event_cursor']=True
            report['candidate']=candidate;report['revision_id']=revision['revision_id'];report['passed']=True
        finally:
            if process and process.poll() is None:process.terminate();process.wait(timeout=10)
            log.close()
    (a.output/'process-evidence.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))

if __name__=='__main__':main()
