#!/usr/bin/env python3
"""Smoke-test local research package integrity and packaged executables."""
import argparse,hashlib,json,os,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];SCRIPT=ROOT/'scripts/package-research-runtime.py';VERIFY=ROOT/'target/release/examples/verify_multicase'
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('--output',type=Path,required=True)
parser.add_argument('--package',type=Path,default=ROOT/'outputs/stage2-research-runtime-exact-20261028')
parser.add_argument('--inventory',type=Path,default=ROOT/'outputs/stage2-benchmarks/release-exact-dependency-inventory-20261028.json')
parser.add_argument('--source-review',type=Path,default=ROOT/'outputs/stage2-source-review-exact-20261028')
parser.add_argument('--build-receipt',type=Path,default=ROOT/'outputs/stage2-runtime-build-exact-20261028/receipt.json')
parser.add_argument('--bin-dir',type=Path,default=ROOT/'.work/runtime-exact-build-20261028/release')
args=parser.parse_args();OUT=args.output;PACKAGE=args.package
CREATE=['--inventory',args.inventory,'--source-review',args.source_review,'--build-receipt',args.build_receipt,'--bin-dir',args.bin_dir]
sha=lambda b:hashlib.sha256(b).hexdigest();file_sha=lambda p:sha(p.read_bytes())
def run(args,**kw):return subprocess.run(list(map(str,args)),capture_output=True,text=True,timeout=120,**kw)
def must(args,**kw):
 r=run(args,**kw)
 if r.returncode:raise ValueError('PROCESS_FAILED: '+r.stderr)
 return r
with tempfile.TemporaryDirectory(dir=ROOT/'.work',prefix='runtime-test-') as temp:
 p=Path(temp);copy=p/'candidate';must(['python3',SCRIPT,'create',copy,*CREATE]);must(['python3',SCRIPT,'verify',copy])
 if (copy/'manifest.json').read_bytes()!=(PACKAGE/'manifest.json').read_bytes():raise ValueError('PACKAGE_NOT_REPRODUCIBLE')
 binary=copy/'bin/gendesign';worker=copy/'bin/gendesign-research-worker';launcher=copy/'bin/gendesign-research-launcher'
 helptext=must([binary,'help']).stdout
 if 'serve-research' not in helptext:raise ValueError('CLI_HELP_MISSING')
 nodes=[[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[0.,0.,1.],[1.,0.,1.],[1.,1.,1.],[0.,1.,1.]];mesh={'nodes_m':nodes,'cells':[[0,1,2,3,4,5,6,7]]};mesh_file=p/'mesh.json';mesh_file.write_text(json.dumps(mesh,separators=(',',':')))
 screen=json.loads(must([binary,'screen-research-mesh',mesh_file,'1e-9']).stdout)
 if screen['screen_passed'] is not True or screen['analysis_admitted'] is not False:raise ValueError('MESH_SCREEN_INVALID')
 case={'name':'load','constraints':[{'node':n,'axis':a,'displacement_m':0.} for n in [0,3,4,7] for a in range(3)],'forces':[{'node':n,'force_n':[25.,0.,0.]} for n in [1,2,5,6]]}
 req={'schema_version':1,'revision_id':'package-smoke','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'mesh_screen_policy':{'schema_version':1,'near_node_tolerance_m':1e-9},'study':{'schema_version':1,'mesh':mesh,'material':{'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[.8e9]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]},'cases':[case]}}
 inp=p/'input.json';inp.write_text(json.dumps(req,separators=(',',':')));out=p/'solved';env=os.environ.copy();env.pop('GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES',None);env.pop('GENDESIGN_RESEARCH_MAX_CPU_SECONDS',None);env.pop('GENDESIGN_RESEARCH_MAX_FILE_BYTES',None)
 refused=run([launcher,worker,inp,out],env=env)
 if refused.returncode==0 or 'RESEARCH_MEMORY_LIMIT_REQUIRED' not in refused.stderr or out.exists():raise ValueError('LAUNCHER_CAP_NOT_REQUIRED')
 env['GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES']=str(1<<30);must([launcher,worker,inp,out],env=env);report=json.loads(must([VERIFY,out,inp,file_sha(inp)]).stdout)
 if report['cases'][0]['case_id']!='load' or report['qualification']!='research_only_unqualified':raise ValueError('WORKER_RESULT_INVALID')
 binary.write_bytes(binary.read_bytes()+b'corrupt');bad=run(['python3',SCRIPT,'verify',copy]);assert bad.returncode and 'FILE_MISMATCH' in bad.stderr
 binary.write_bytes((PACKAGE/'bin/gendesign').read_bytes());binary.chmod(0o755);(copy/'unexpected').write_text('unexpected');bad=run(['python3',SCRIPT,'verify',copy]);assert bad.returncode and 'PACKAGE_FILE_SET_MISMATCH' in bad.stderr;(copy/'unexpected').unlink()
 (copy/'third-party').rename(copy/'original-third-party');(copy/'third-party').symlink_to(copy/'original-third-party',target_is_directory=True);bad=run(['python3',SCRIPT,'verify',copy]);assert bad.returncode and 'PACKAGE_SYMLINK' in bad.stderr
 if run(['python3',SCRIPT,'create',PACKAGE,*CREATE]).returncode==0:raise ValueError('EXISTING_PACKAGE_OVERWRITTEN')
 # Even internally intact manifests must agree about requested features.
 (copy/'third-party').unlink();(copy/'original-third-party').rename(copy/'third-party')
 changed_manifest=json.loads((copy/'manifest.json').read_bytes());changed_manifest['requested_features']=[]
 (copy/'manifest.json').write_text(json.dumps(changed_manifest))
 bad=run(['python3',SCRIPT,'verify',copy])
 if bad.returncode==0 or 'FEATURE_GRAPH_MISMATCH' not in bad.stderr:raise ValueError('MANIFEST_FEATURE_MISMATCH_ACCEPTED')
 (copy/'manifest.json').write_bytes((PACKAGE/'manifest.json').read_bytes())
 source_controls=[]
 if changed_manifest['schema_version']==3:
  original_manifest=json.loads((PACKAGE/'manifest.json').read_bytes())
  source_name='third-party/sources/rustix-1.1.5/COPYRIGHT'
  notice_name='third-party/notices/rustix-1.1.5/COPYRIGHT'
  def check_package_mutation(label, expected_error, transform):
   changed=json.loads(json.dumps(original_manifest));name,data=transform(changed)
   path=copy/name;previous=path.read_bytes() if path.exists() else None
   try:
    if data is None:path.unlink()
    else:path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(data);path.chmod(0o644)
    (copy/'manifest.json').write_text(json.dumps(changed))
    refused=run(['python3',SCRIPT,'verify',copy])
    if refused.returncode==0 or expected_error not in refused.stderr:raise ValueError('SOURCE_CONTROL_ACCEPTED '+label+' '+refused.stderr)
    source_controls.append(label)
   finally:
    if previous is None:path.unlink(missing_ok=True)
    else:path.write_bytes(previous);path.chmod(0o644)
    (copy/'manifest.json').write_bytes((PACKAGE/'manifest.json').read_bytes())
  def omit_source(manifest):
   record=next(e for e in manifest['files'] if e['path']==source_name)
   manifest['files'].remove(record);manifest['dependency_source_file_count']-=1;manifest['dependency_source_bytes']-=record['bytes']
   return source_name,None
  check_package_mutation('source_omitted_with_self_consistent_counts','DEPENDENCY_SOURCE_MISSING',omit_source)
  def rewrite_source(manifest):
   data=(copy/source_name).read_bytes()+b'changed\n';record=next(e for e in manifest['files'] if e['path']==source_name)
   manifest['dependency_source_bytes']+=len(data)-record['bytes'];record.update(sha256=sha(data),bytes=len(data))
   return source_name,data
  check_package_mutation('source_rewritten_with_updated_manifest','DEPENDENCY_SOURCE_MISMATCH',rewrite_source)
  def omit_notice(manifest):
   manifest['files']=[e for e in manifest['files'] if e['path']!=notice_name]
   return notice_name,None
  check_package_mutation('copyright_notice_omitted_with_updated_manifest','LEGAL_NOTICE_MISSING',omit_notice)
  def rewrite_consolidated(manifest):
   name='THIRD-PARTY-NOTICES.txt';data=b'notices omitted\n';record=next(e for e in manifest['files'] if e['path']==name);record.update(sha256=sha(data),bytes=len(data));return name,data
  check_package_mutation('consolidated_notices_rewritten_with_updated_manifest','CONSOLIDATED_NOTICES_MISMATCH',rewrite_consolidated)
  def inject_source(manifest):
   name='third-party/sources/unreviewed-1.0/injected.rs';data=b'unreviewed\n';manifest['files'].append({'path':name,'sha256':sha(data),'bytes':len(data),'mode':'0o644'});manifest['dependency_source_file_count']+=1;manifest['dependency_source_bytes']+=len(data);return name,data
  check_package_mutation('unreviewed_source_added_with_updated_manifest','DEPENDENCY_SOURCE_SET_MISMATCH',inject_source)
  must(['python3',SCRIPT,'verify',copy])
 # A feature-mismatched legacy inventory and a missing optional dependency
 # must fail before a destination is published, even with all binaries present.
 inv=json.loads(args.inventory.read_bytes());inv['requested_features']=[]
 bad_inv=p/'wrong-features.json';bad_inv.write_text(json.dumps(inv))
 destination=p/'refused-feature-package'
 bad=run(['python3',SCRIPT,'create',destination,'--inventory',bad_inv,'--source-review',args.source_review,'--build-receipt',args.build_receipt,'--bin-dir',args.bin_dir])
 if bad.returncode==0 or 'FEATURE_GRAPH_MISMATCH' not in bad.stderr or destination.exists():raise ValueError('FEATURE_MISMATCH_ACCEPTED')
 inv=json.loads(args.inventory.read_bytes());inv['packages']=[x for x in inv['packages'] if x['name']!='num-bigint']
 bad_inv.write_text(json.dumps(inv))
 bad=run(['python3',SCRIPT,'create',destination,'--inventory',bad_inv,'--source-review',args.source_review,'--build-receipt',args.build_receipt,'--bin-dir',args.bin_dir])
 if bad.returncode==0 or destination.exists():raise ValueError('MISSING_BIGINT_ACCEPTED')
 build=json.loads(args.build_receipt.read_bytes());build['binaries']['gendesign-research-worker']['sha256']='0'*64
 bad_build=p/'wrong-build.json';bad_build.write_text(json.dumps(build))
 bad=run(['python3',SCRIPT,'create',destination,'--inventory',args.inventory,'--source-review',args.source_review,'--build-receipt',bad_build,'--bin-dir',args.bin_dir])
 if bad.returncode==0 or 'BINARY_BUILD_MISMATCH' not in bad.stderr or destination.exists():raise ValueError('WRONG_BUILD_ACCEPTED')
 container_controls=[]
 if build.get('status')=='container_locked_source_build_completed':
  import shutil
  folder=p/'container-controls';folder.mkdir()
  for filename in ('events.jsonl','build.log'):shutil.copy2(args.build_receipt.parent/filename,folder/filename)
  bad_record=folder/'receipt.json'
  def refuse_context(value, expected):
   bad_record.write_text(json.dumps(value))
   bad=run(['python3',SCRIPT,'create',destination,'--inventory',args.inventory,'--source-review',args.source_review,'--build-receipt',bad_record,'--bin-dir',args.bin_dir])
   if bad.returncode==0 or expected not in bad.stderr or destination.exists():raise ValueError('CONTAINER_CONTEXT_CONTROL_ACCEPTED')
  original=json.loads(args.build_receipt.read_bytes())
  changed=json.loads(json.dumps(original));changed['container_image_id']='ubuntu:latest'
  refuse_context(changed,'CONTAINER_BUILD_IDENTITY_INVALID');container_controls.append('mutable_image_tag')
  changed=json.loads(json.dumps(original));changed['target_dir']=str(p/'wrong-target')
  refuse_context(changed,'BUILD_ARTIFACT_MISMATCH');container_controls.append('wrong_target_mapping')
  changed=json.loads(json.dumps(original));lines=[]
  for line in (folder/'events.jsonl').read_text().splitlines():
   event=json.loads(line)
   if event.get('reason')=='compiler-artifact' and event.get('executable'):
    event['executable']=str(args.bin_dir.resolve()/Path(event['executable']).name)
   lines.append(json.dumps(event))
  (folder/'events.jsonl').write_text('\n'.join(lines)+'\n')
  changed['events_sha256']=file_sha(folder/'events.jsonl')
  refuse_context(changed,'BUILD_ARTIFACT_MISMATCH');container_controls.append('relabeled_host_artifact_paths')
 record={'status':'passed','package_manifest_sha256':file_sha(PACKAGE/'manifest.json'),'package_script_sha256':file_sha(SCRIPT),'test_script_sha256':file_sha(Path(__file__)),'verifier_sha256':file_sha(VERIFY),'same_host_package_reproducible':True,'packaged_cli_screen':True,'launcher_requires_memory_cap':True,'packaged_worker_result_verified':True,'required_mesh_policy_checked':True,'corrupt_extra_file_and_symlink_refused':True,'existing_destination_refused':True,'wrong_features_missing_bigint_wrong_build_refused':True,'requested_features':['exact-jacobian'],'manifest_feature_mismatch_refused':True,'limits':['synthetic one-element job and local smoke test','verifier is external to package','same-host byte identity does not establish independent build reproducibility','no socket, desktop, physical calibration or distribution approval']}
 record['container_build_mapping_refusals']=container_controls
 record['dependency_source_controls']=source_controls
 with OUT.open('x') as f:json.dump(record,f,indent=2);f.write('\n')
 print(json.dumps(record,indent=2))
