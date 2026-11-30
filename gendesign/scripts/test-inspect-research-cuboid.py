#!/usr/bin/env python3
"""Verify read-only cuboid reconstruction from retained research bundles."""
import argparse,hashlib,json,shutil,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];CLI=ROOT/'target/debug/gendesign';CUBOID=ROOT/'outputs/stage2-benchmarks/translated-prism-partition-final-20261027/bundle';OTHER=ROOT/'outputs/stage2-benchmarks/host-stress-extrema-inprocess-final-20261027/bundle'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run(bundle,obj):return subprocess.run([str(CLI),'inspect-research-cuboid',str(bundle),str(obj)],capture_output=True,text=True,timeout=120)
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 positive=run(CUBOID,2);negative=run(OTHER,2)
 if positive.returncode or negative.returncode:raise ValueError(positive.stderr+negative.stderr)
 matched=json.loads(positive.stdout);unmatched=json.loads(negative.stdout);c=matched['classification']
 if c['status']!='matched_parsed_tessellation_only' or c['report']['tessellation_partition']!='six_rectangles_with_two_diagonal_triangles_each' or c['report']['grid']['grid_cells']!=[8,8,8] or matched['analysis_admitted'] is not False:raise ValueError('MATCH_INVALID')
 if unmatched['classification']['status']!='not_established' or unmatched['analysis_admitted'] is not False:raise ValueError('UNSUPPORTED_ACCEPTED')
 if run(CUBOID,999).returncode==0:raise ValueError('UNKNOWN_OBJECT_ACCEPTED')
 with tempfile.TemporaryDirectory(prefix='cuboid-inspection-',dir=ROOT/'.work') as d:
  copied=Path(d)/'bundle';shutil.copytree(CUBOID,copied);manifest=json.loads((copied/'manifest.json').read_bytes());blob=copied/'blobs'/manifest['revision']['surface']['digest'];blob.write_bytes(blob.read_bytes()+b' ')
  if run(copied,2).returncode==0:raise ValueError('CORRUPT_SURFACE_ACCEPTED')
 report={'status':'passed','matched':matched,'noncuboid':unmatched,'unknown_object_refused':True,'corrupted_surface_refused':True,'cuboid_manifest_sha256':sha(CUBOID/'manifest.json'),'other_manifest_sha256':sha(OTHER/'manifest.json'),'cli_sha256':sha(CLI),'script_sha256':sha(Path(__file__)),'limitations':['same cuboid matcher implementation, not independent numerical proof','classification describes parsed tessellation, not native CAD fidelity','synthetic in-process research bundles; no physical calibration or production admission']}
 with a.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
 print('Cuboid bundle inspection and refusal checks passed.')
if __name__=='__main__':main()
