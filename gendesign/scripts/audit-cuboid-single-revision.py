#!/usr/bin/env python3
"""Independently recheck captured source and boundary chain for one revision."""
import argparse,copy,hashlib,importlib.util,io,json,zipfile,xml.etree.ElementTree as ET
from decimal import Decimal
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];RUN=ROOT/'outputs/stage2-benchmarks/cuboid-single-revision-refinement-final-20261027'
def sha(b):return hashlib.sha256(b).hexdigest()
def module(name,path):
 spec=importlib.util.spec_from_file_location(name,path);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
src=module('source_audit',ROOT/'scripts/audit-cuboid-source-analytic.py');bc=module('boundary_audit',ROOT/'scripts/audit-cuboid-refinement-boundary.py')
def parse(b):return json.loads(b,parse_float=Decimal)
def blob(bundle,d):
 b=(bundle/'blobs'/d).read_bytes()
 if sha(b)!=d:raise ValueError('BLOB_HASH')
 return b
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);p.add_argument('--run',type=Path,default=RUN);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 receipt_bytes=(a.run/'receipt.json').read_bytes();receipt=json.loads(receipt_bytes)
 if receipt['same_immutable_revision'] is not True or receipt['two_percent_screen_passed'] is not True:raise ValueError('RUN_FAILED')
 items={r['n']:r for r in receipt['results']};results=[];expected=None;mutation_refused=False
 for n in (8,16,32):
  bundle=a.run/f'bundle-{n}';manifest_bytes=(bundle/'manifest.json').read_bytes();manifest=parse(manifest_bytes);revision=manifest['revision'];identity={k:revision[k] for k in ('revision_id','geometry_fingerprint','source','surface','face_map')}
  if expected is None:expected=identity
  elif identity!=expected:raise ValueError('REVISION_IDENTITY_MISMATCH')
  if sha(manifest_bytes)!=items[n]['bundle_manifest_sha256']:raise ValueError('MANIFEST_MISMATCH')
  source= parse(blob(bundle,revision['source']['digest']));mapping=parse(blob(bundle,revision['face_map']['digest']));surface=blob(bundle,revision['surface']['digest']);inp=parse(blob(bundle,manifest['base_input_sha256']))
  with zipfile.ZipFile(io.BytesIO(surface)) as z:xml=ET.fromstring(z.read('3D/3dmodel.model'))
  faces=src.validate(source,mapping,xml);boundary=bc.audit(manifest,mapping,inp,surface,n)
  if len(faces)!=6:raise ValueError('SOURCE_FACE_COUNT')
  if n==8:
   altered=copy.deepcopy(inp);altered['study']['cases'][0]['forces'][0]['force_n'][1]=Decimal('1')
   try:bc.audit(manifest,mapping,altered,surface,n)
   except (ValueError,KeyError,IndexError):mutation_refused=True
   else:raise ValueError('MUTATED_FORCE_ACCEPTED')
  results.append({'divisions':n,'manifest_sha256':sha(manifest_bytes),'input_sha256':manifest['base_input_sha256'],'source_face_count':len(faces),'boundary':boundary})
 if not mutation_refused:raise ValueError('MUTATION_NOT_TESTED')
 report={'status':'passed_fixture_assumptions_only','same_revision':True,'revision_id':expected['revision_id'],'source_sha256':expected['source']['digest'],'surface_sha256':expected['surface']['digest'],'face_map_sha256':expected['face_map']['digest'],'results':results,'mutated_force_refused':mutation_refused,'lifecycle_receipt_sha256':sha(receipt_bytes),'source_audit_sha256':sha((ROOT/'scripts/audit-cuboid-source-analytic.py').read_bytes()),'boundary_audit_sha256':sha((ROOT/'scripts/audit-cuboid-refinement-boundary.py').read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['independent audit reuses previously developed diagnostic code','assumes source feature semantics and exact decimal literals','single captured cuboid and synthetic material, no exact CAD solver validation','no physical calibration, live socket or desktop']}
 with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps({'status':report['status'],'revision_id':report['revision_id'],'divisions':[r['divisions'] for r in results]}))
if __name__=='__main__':main()
