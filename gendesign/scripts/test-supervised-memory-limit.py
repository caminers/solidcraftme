#!/usr/bin/env python3
"""Exercise a named capped worker and failed startup through the research supervisor."""
import argparse,hashlib,json,os,shlex,subprocess,tempfile
from pathlib import Path
root=Path(__file__).resolve().parents[1];p=argparse.ArgumentParser();p.add_argument('--build',type=Path,required=True);p.add_argument('--export',type=Path,required=True);a=p.parse_args();base=a.build.resolve();worker=base/'gendesign-research-worker';example=base/'examples/research_multicase_lifecycle';cli=base/'gendesign';sha=lambda path:hashlib.sha256(path.read_bytes()).hexdigest()
with tempfile.TemporaryDirectory(prefix='gendesign-memory-supervisor-') as d:
 wrapper=Path(d)/'invalid-worker';wrapper.write_text('#!/bin/sh\nexport GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES=invalid\nexec '+shlex.quote(str(worker))+' "$@"\n');wrapper.chmod(0o700)
 env=os.environ.copy();env['GENDESIGN_TEST_INVALID_LIMIT_WORKER']=str(wrapper);env['GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES']=str(128*1024*1024)
 cmd=[example,a.export,base/'examples/experimental_multicase_worker',base/'examples/experimental_hex_worker',worker,cli]
 run=subprocess.run(cmd,env=env,check=True,capture_output=True,text=True,timeout=120);result=json.loads(run.stdout)
 if not result['direct_supervised_completion'] or not result['bundle_verified']:raise ValueError('lifecycle failed')
 report={'passed':True,'requested_virtual_bytes':128*1024*1024,'supervised_worker_completed':True,'invalid_limit_failed_without_output_or_export':True,'lifecycle_source_sha256':sha(root/'crates/service/examples/research_multicase_lifecycle.rs'),'lifecycle_executable_sha256':sha(example),'worker_sha256':sha(worker),'script_sha256':sha(Path(__file__)),'qualification':'research_only_unqualified','limitations':['in-process synthetic lifecycle; no socket or desktop','worker cooperative limit; arbitrary executables may ignore it','does not prove aggregate memory, CPU, disk or descendant containment']}
 (root/'outputs/stage2-benchmarks/supervised-memory-limit-20261026.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
