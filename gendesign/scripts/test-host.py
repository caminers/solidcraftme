#!/usr/bin/env python3
"""Run the real SolidCraft headless acceptance example against a separate daemon."""
from pathlib import Path
import argparse,json,os,socket,subprocess,tempfile,time

ROOT=Path(__file__).resolve().parents[1]
def main():
    p=argparse.ArgumentParser();p.add_argument('--service',type=Path,default=ROOT/'target/debug/gendesign');p.add_argument('--output',type=Path,default=ROOT/'outputs/stage1-host');p.add_argument('--example',type=Path,default=ROOT/'.work/solidcraft/target/ci/examples/study_workflow');a=p.parse_args();a.output.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='gendesign-host-') as state:
        log=open(a.output/'service.log','w');service=subprocess.Popen([str(a.service.resolve()),'serve',state],stdout=log,stderr=log)
        try:
            sock=Path(state)/'service.sock'
            for _ in range(200):
                if sock.exists():break
                if service.poll() is not None:raise RuntimeError('Service failed')
                time.sleep(.025)
            env=dict(os.environ,GENDESIGN_SOCKET=str(sock))
            example=a.example.resolve()
            run=subprocess.run([str(example),str(a.output)],env=env,capture_output=True,text=True,timeout=120)
            (a.output/'headless.stdout').write_text(run.stdout);(a.output/'headless.stderr').write_text(run.stderr)
            if run.returncode:raise RuntimeError(run.stderr)
            evidence=json.loads((a.output/'headless-evidence.json').read_text());assert evidence['reconnected_same_candidate']
            subprocess.run([str(a.service.resolve()),'inspect-export',str(a.output/'exact-export')],check=True,capture_output=True)
            print(json.dumps({'passed':True,'candidate_id':evidence['candidate']['candidate_id'],'source_bytes':evidence['revision']['source']['bytes'],'surface_bytes':evidence['revision']['surface']['bytes'],'evidence':str(a.output/'headless-evidence.json')},indent=2))
        finally:
            if service.poll() is None:service.terminate();service.wait(timeout=10)
            log.close()
if __name__=='__main__':main()
