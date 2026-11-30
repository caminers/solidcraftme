#!/usr/bin/env python3
"""Exercise captured-card material comparison on three synthetic research bundles."""
import hashlib,json,os,shutil,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks/research-material-preflight-and-comparison-20261027.json';CLI=Path('/tmp/gendesign-stage2-fresh-20261026/debug/gendesign');SERVICE=Path('/tmp/gendesign-stage2-fresh-20261026/debug/examples/research_boundaries_worker');SCRIPT=ROOT/'scripts/test-cuboid-boundary-lifecycle.py';MISSING=ROOT/'outputs/stage2-benchmarks/cuboid-refinement-extended-20261027/bundle-8'
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def invoke(args,env=None):
 p=subprocess.run([str(x) for x in args],capture_output=True,text=True,env=env,timeout=180)
 if p.returncode:raise ValueError(f'{args[0]} failed: {p.stderr[-3000:]}')
 return json.loads(p.stdout)
def main():
 if OUT.exists():raise ValueError('DESTINATION_EXISTS')
 results={}
 for mode in ('match','mismatch'):
  bundle=ROOT/f'outputs/stage2-benchmarks/material-card-{mode}-preflight-bundle-20261027';receipt=ROOT/f'outputs/stage2-benchmarks/material-card-{mode}-preflight-lifecycle-20261027.json'
  env=os.environ.copy();env['GENDESIGN_TEST_CAPTURE_MATERIAL']=mode;env['GENDESIGN_TEST_COMPACT_BOUNDARIES']='1'
  invoke(['python3',SCRIPT,'--bundle',bundle,'--receipt',receipt],env)
  actual_receipt=json.loads(receipt.read_bytes())
  result=invoke([CLI,'inspect-research-material',bundle]);expected='tensor_values_match' if mode=='match' else 'tensor_values_differ'
  if actual_receipt['details']['auto_material_status']!=expected:raise ValueError('PREPARATION_MATERIAL_STATUS')
  if result['material_comparison']['status']!=expected or result['analysis_admitted'] is not False or result['material_comparison']['assessment']['calibration_applicability']!='provisional':raise ValueError('MATERIAL_COMPARISON')
  reasons=result['material_comparison']['assessment']['reasons']
  if 'isotropic_symmetry_assumed' not in reasons or 'shear_modulus_derived_from_young_and_poisson' not in reasons:raise ValueError('ISOTROPIC_ASSUMPTIONS')
  differences=result['material_comparison']['differences']
  if (mode=='match' and differences) or (mode=='mismatch' and ({x['field'] for x in differences}!={'young_moduli_pa','shear_moduli_pa'} or len(differences)!=6)):raise ValueError('DIFFERENCE_SET')
  results[mode]={'bundle_manifest_sha256':sha(bundle/'manifest.json'),'lifecycle_receipt_sha256':sha(receipt),'report':result}
 missing=invoke([CLI,'inspect-research-material',MISSING])
 if missing['material_comparison']['status']!='captured_material_missing' or missing['analysis_admitted'] is not False:raise ValueError('MISSING_CARD')
 with tempfile.TemporaryDirectory(prefix='gendesign-material-inspection-') as td:
  dest=Path(td)/'bundle';shutil.copytree(MISSING,dest);manifest=json.loads((dest/'manifest.json').read_bytes());blob=dest/'blobs'/manifest['base_input_sha256'];blob.write_bytes(b'corrupt')
  corrupt=subprocess.run([str(CLI),'inspect-research-material',str(dest)],capture_output=True,text=True,timeout=120)
  if corrupt.returncode==0:raise ValueError('CORRUPT_INPUT_ACCEPTED')
 report={'status':'passed','synthetic_captured_cards':True,'match_and_mismatch':results,'missing_material':missing,'corrupt_bundle_refused':True,'cli_sha256':sha(CLI),'service_example_sha256':sha(SERVICE),'test_sha256':sha(Path(__file__)),'limitations':['material cards and research constants are synthetic','exact tensor equality is not physical applicability','research frame is supplied rather than independently checked against build axes','in-process capture and service, no live socket or desktop','bundle hashes do not authenticate origin']}
 OUT.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({'status':'passed','match':'tensor_values_match','mismatch_fields':len(results['mismatch']['report']['material_comparison']['differences']),'missing':missing['material_comparison']['status'],'corrupt_bundle_refused':True},indent=2))
if __name__=='__main__':main()
