#!/usr/bin/env python3
"""Recheck source-face and boundary audits for each captured cuboid refinement."""
import argparse,hashlib,importlib.util,io,json,zipfile,xml.etree.ElementTree as ET
from decimal import Decimal
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];RUN=ROOT/'outputs/stage2-benchmarks/cuboid-refinement-extended-20261027';BASE=ROOT/'outputs/stage2-benchmarks/cuboid-boundary-bundle-20261027'
def sha(b):return hashlib.sha256(b).hexdigest()
def module(name,path):
 spec=importlib.util.spec_from_file_location(name,path);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
source_audit=module('source_audit',ROOT/'scripts/audit-cuboid-source-analytic.py');boundary=module('boundary_audit',ROOT/'scripts/audit-cuboid-refinement-boundary.py')
def parse(b):return json.loads(b,parse_float=Decimal)
def blob(bundle,digest):
 b=(bundle/'blobs'/digest).read_bytes()
 if sha(b)!=digest:raise ValueError('BLOB_HASH')
 return b

def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 base_bytes=(BASE/'manifest.json').read_bytes();base=parse(base_bytes);base_revision=base['revision'];base_source=parse(blob(BASE,base_revision['source']['digest']));base_geometry={k:base_source[k] for k in ('format','units','params','features')}
 old=json.loads((ROOT/'outputs/stage2-benchmarks/cuboid-refinement-boundary-audit-20261027.json').read_bytes());old_by_n={r['n']:r for r in old['cases']}
 if old['status']!='passed' or set(old_by_n)!={8,16,32}:raise ValueError('BOUNDARY_RECEIPT_INVALID')
 results=[]
 for n in (8,16,32):
  bundle=RUN/f'bundle-{n}';manifest_bytes=(bundle/'manifest.json').read_bytes();manifest=parse(manifest_bytes);revision=manifest['revision'];source_bytes=blob(bundle,revision['source']['digest']);source=parse(source_bytes);mapping_bytes=blob(bundle,revision['face_map']['digest']);mapping=parse(mapping_bytes);surface=blob(bundle,revision['surface']['digest']);input_bytes=blob(bundle,manifest['base_input_sha256']);inp=parse(input_bytes)
  if {k:source[k] for k in base_geometry}!=base_geometry or revision['geometry_fingerprint']!=base_revision['geometry_fingerprint'] or sha(mapping_bytes)!=base_revision['face_map']['digest'] or sha(surface)!=base_revision['surface']['digest']:raise ValueError('SOURCE_GEOMETRY_CHAIN_MISMATCH')
  if sha(manifest_bytes)!=old_by_n[n]['manifest_sha256'] or sha(input_bytes)!=old_by_n[n]['input_sha256']:raise ValueError('BOUNDARY_RECEIPT_IDENTITY_MISMATCH')
  with zipfile.ZipFile(io.BytesIO(surface)) as z:xml=ET.fromstring(z.read('3D/3dmodel.model'))
  faces=source_audit.validate(source,mapping,xml);checked=boundary.audit(manifest,mapping,inp,surface,n)
  if len(faces)!=6 or checked['max_nodal_force_error_n']>checked['force_tolerance_n']:raise ValueError('AUDIT_FAILED')
  results.append({'divisions':n,'revision_id':revision['revision_id'],'source_sha256':sha(source_bytes),'surface_sha256':sha(surface),'face_map_sha256':sha(mapping_bytes),'analysis_input_sha256':sha(input_bytes),'manifest_sha256':sha(manifest_bytes),'analytic_faces_checked':len(faces),'boundary':checked})
 report={'status':'passed_fixture_assumptions_only','base_manifest_sha256':sha(base_bytes),'base_source_sha256':base_revision['source']['digest'],'same_geometry_features_and_capture_surface':True,'results':results,'source_audit_sha256':sha((ROOT/'scripts/audit-cuboid-source-analytic.py').read_bytes()),'boundary_audit_sha256':sha((ROOT/'scripts/audit-cuboid-refinement-boundary.py').read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['source documents and revisions differ despite matching geometry features','assumes stored source feature semantics and does not independently execute CAD solver','reuses prior audit code; decimal literals are not binary error certificates','same fixture synthetic boundary and material; no physical calibration or general geometry qualification']}
 with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps({'status':report['status'],'divisions':[r['divisions'] for r in results],'source_sha256':[r['source_sha256'] for r in results]}))
if __name__=='__main__':main()
