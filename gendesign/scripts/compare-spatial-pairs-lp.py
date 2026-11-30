#!/usr/bin/env python3
"""Replay retained synthetic LP fixtures through both bounded Rust broad phases."""
import argparse,hashlib,json,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks/rust-surface-pair-lp-final-20261027';sha=lambda b:hashlib.sha256(b).hexdigest()
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--probe',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args();a.output.mkdir(exist_ok=False)
 fixtures=(BASE/'fixtures.json').read_bytes();reference=(BASE/'lp-reference.json').read_bytes();old=json.loads((BASE/'receipt.json').read_bytes())
 if sha(fixtures)!=old['fixtures_sha256'] or sha(reference)!=old['reference_sha256'] or old['status']!='passed':raise ValueError('INPUT_DIGEST')
 expected=json.loads(reference);outputs=[]
 for mode in ('--batch','--batch-spatial'):
  result=subprocess.run([str(a.probe),mode,str(BASE/'fixtures.json')],capture_output=True,text=True,check=True,timeout=120);outputs.append(json.loads(result.stdout))
 if len(outputs[0])!=3600 or len(outputs[1])!=3600 or len(expected)!=3600:raise ValueError('RESULT_COUNT')
 for sweep,spatial,lp in zip(*outputs,expected):
  for key in ('triangle_count','aabb_candidate_pairs','shared_pairs','intersecting_pairs','analysis_ready'):
   if sweep[key]!=spatial[key]:raise ValueError('BROAD_PHASE_MISMATCH')
  if bool(spatial['intersecting_pairs'])!=lp['intersects']:raise ValueError('LP_MISMATCH')
 result=a.output/'spatial-results.json';result.write_text(json.dumps(outputs[1],separators=(',',':')))
 report={'status':'passed','cases':3600,'lp_mismatches':0,'broad_phase_mismatches':0,'fixtures_sha256':sha(fixtures),'lp_reference_sha256':sha(reference),'spatial_results_sha256':sha(result.read_bytes()),'probe_sha256':sha(a.probe.read_bytes()),'rust_source_sha256':sha((ROOT/'crates/analysis/src/surface_intersections.rs').read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['reference LP is floating-point','synthetic two-triangle cases are not general correctness proof','no CAD or physical qualification']}
 with (a.output/'receipt.json').open('x') as out:json.dump(report,out,indent=2);out.write('\n')
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
