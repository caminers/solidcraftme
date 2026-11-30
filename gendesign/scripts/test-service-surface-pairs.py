#!/usr/bin/env python3
"""Exercise feature-gated surface-pair protocol against captured revisions."""
import argparse,hashlib,json,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks';sha=lambda b:hashlib.sha256(b).hexdigest()
def run(args):
 p=subprocess.run([str(x) for x in args],capture_output=True,text=True,check=True,timeout=180)
 return json.loads(p.stdout)
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--service-example',type=Path,required=True);p.add_argument('--probe',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args();a.output.mkdir(exist_ok=False)
 prism=BASE/'translated-prism-lifecycle-final-20261027/capture';bundle=BASE/'inward-support-boundary-bundle-20261027';manifest=json.loads((bundle/'manifest.json').read_bytes());revision=manifest['revision']
 def blob(name):
  item=revision[name];data=(bundle/'blobs'/item['digest']).read_bytes()
  if sha(data)!=item['digest'] or len(data)!=item['bytes']:raise ValueError('SOURCE_DIGEST')
  return data
 raw_surface=blob('surface');raw_native=blob('source');face_map=json.loads(blob('face_map'))
 capture={'study':revision['study'],'host_commit':revision['host_commit'],'source':{'media_type':revision['source']['media_type'],'bytes':list(raw_native)},'surface':{'media_type':revision['surface']['media_type'],'bytes':list(raw_surface)},'face_map':face_map,'geometry_fingerprint':revision['geometry_fingerprint'],'source_units':revision['source_units'],'source_to_analysis_scale':revision['source_to_analysis_scale']}
 bracket_capture=a.output/'bracket-capture.json';bracket_capture.write_text(json.dumps({'op':'capture','capture':capture},separators=(',',':')));bracket_surface=a.output/'bracket-surface.3mf';bracket_surface.write_bytes(raw_surface)
 cases=[]
 for name,request,surface in [('prism',prism/'request.json',prism/'surface.3mf'),('bracket',bracket_capture,bracket_surface)]:
  service=run([a.service_example,request]);report=service['report'];object_id=report['object_id'];probe=run([a.probe,'--spatial-budget','40000000',surface,object_id]);inspection_hash=probe.pop('inspection_sha256')
  if service['status']!='passed' or report['diagnostic']!=probe or report['inspection_sha256']!=inspection_hash or report['source_surface_sha256']!=sha(surface.read_bytes()) or not service['reopen_verified'] or not service['record_retrieval_and_idempotence_verified'] or not service['record_project_isolation_verified'] or not service['record_corruption_refused'] or not service['wrong_project_revision_object_and_budgets_refused'] or service['preflight']['admitted'] is not False:raise ValueError('SERVICE_PROBE_MISMATCH')
  target=a.output/f'{name}-service.json';target.write_text(json.dumps(service,indent=2)+'\n');cases.append({'name':name,'service_reply_sha256':sha(target.read_bytes()),'source_surface_sha256':sha(surface.read_bytes()),'inspection_sha256':inspection_hash,'candidate_pairs':probe['aabb_candidate_pairs'],'intersections':probe['intersecting_pairs'],'preflight_admitted':False})
 report={'status':'passed','cases':cases,'service_example_sha256':sha(a.service_example.read_bytes()),'probe_sha256':sha(a.probe.read_bytes()),'request_schema_sha256':sha((ROOT/'schemas/v1/request.schema.json').read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['in-process service dispatch, not live socket or desktop','same analysis library used by service and probe','self-intersection diagnostic is non-admitting and does not establish CAD fidelity or clearance','work budget does not bound total service concurrency or wall time']}
 with (a.output/'receipt.json').open('x') as out:json.dump(report,out,indent=2);out.write('\n')
 print(json.dumps({'status':'passed','cases':cases},indent=2))
if __name__=='__main__':main()
