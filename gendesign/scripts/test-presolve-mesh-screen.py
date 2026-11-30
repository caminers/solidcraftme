#!/usr/bin/env python3
"""Exercise standalone pre-solve Hex8 mesh screening on a retained research mesh."""
import argparse,hashlib,json,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];CLI=ROOT/'target/debug/gendesign';BUNDLE=ROOT/'outputs/stage2-benchmarks/translated-prism-partition-final-20261027/bundle'
def sha(b):return hashlib.sha256(b).hexdigest()
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 manifest=json.loads((BUNDLE/'manifest.json').read_bytes());stored=(BUNDLE/'blobs'/manifest['base_input_sha256']).read_bytes()
 if sha(stored)!=manifest['base_input_sha256']:raise ValueError('INPUT_DIGEST')
 mesh=json.loads(stored)['study']['mesh'];raw=json.dumps(mesh,separators=(',',':'),allow_nan=False).encode()
 with tempfile.TemporaryDirectory(prefix='presolve-mesh-',dir=ROOT/'.work') as d:
  root=Path(d);path=root/'mesh.json';path.write_bytes(raw)
  def run(tol):return subprocess.run([str(CLI),'screen-research-mesh',str(path),str(tol)],capture_output=True,text=True,timeout=120)
  good=run(1e-9)
  if good.returncode:raise ValueError('VALID_CONTROL_FAILED '+good.stderr)
  report=json.loads(good.stdout)
  if report['input_sha256']!=sha(raw) or report['analysis_admitted'] is not False or report['result']['inconclusive_cells']!=0 or report['topology']['combinatorial_checks_passed'] is not True or report['near_nodes']['nonzero_pairs_within_tolerance']!=0:raise ValueError('REPORT_SCOPE_INVALID')
  near=run(.02)
  if near.returncode==0 or 'RESEARCH_NEAR_NODES_FOUND' not in near.stderr or json.loads(near.stdout)['near_nodes']['nonzero_pairs_within_tolerance']==0:raise ValueError('NEAR_NODE_NOT_REFUSED')
  invalid=run(0)
  if invalid.returncode==0 or 'NEAR_NODES_TOLERANCE_INVALID' not in invalid.stderr:raise ValueError('INVALID_TOLERANCE_ACCEPTED')
  duplicate=json.loads(raw);duplicate['nodes_m'][1]=duplicate['nodes_m'][0];path.write_text(json.dumps(duplicate,separators=(',',':')));bad=run(1e-9)
  if bad.returncode==0 or not ('EXACT_JACOBIAN_INCONCLUSIVE' in bad.stderr or 'RESEARCH_MESH_EXACT_COINCIDENT_NODES' in bad.stderr):raise ValueError('COINCIDENT_NOT_REFUSED')
  path.write_text('{"nodes_m":[]');bad=run(1e-9)
  if bad.returncode==0 or 'RESEARCH_MESH_INVALID' not in bad.stderr:raise ValueError('MALFORMED_ACCEPTED')
 receipt={'status':'passed','mesh_input_sha256':sha(raw),'source_bundle_manifest_sha256':sha((BUNDLE/'manifest.json').read_bytes()),'valid_report':report,'near_node_threshold_refused':True,'invalid_tolerance_refused':True,'coincident_nodes_refused':True,'malformed_mesh_refused':True,'cli_sha256':sha(CLI.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['pre-solve screen only; no solver, service or host exercised','tolerance is caller selected, not a universal geometry threshold','no global nonintersection, CAD boundary, physical material or production qualification']}
 with a.output.open('x') as f:json.dump(receipt,f,indent=2,allow_nan=False);f.write('\n')
 print('Pre-solve mesh screen and refusal checks passed.')
if __name__=='__main__':main()
