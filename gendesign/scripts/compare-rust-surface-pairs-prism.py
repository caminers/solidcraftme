#!/usr/bin/env python3
"""Cross-check the Rust pair sweep against existing exact Python predicates."""
import argparse,hashlib,importlib.util,json,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];INPUT=ROOT/'outputs/stage2-benchmarks/voxel-work-limit-20261027/subdivided.3mf';HELPER=ROOT/'scripts/check-nonshared-exact.py';sha=lambda b:hashlib.sha256(b).hexdigest()
spec=importlib.util.spec_from_file_location('nonshared',HELPER);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--probe',type=Path,required=True);p.add_argument('--exporter',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args();a.output.mkdir(exist_ok=False)
 surface=a.output/'inspected-surface.json';subprocess.run([str(a.exporter),str(INPUT),'2',str(surface)],check=True,timeout=60);s=json.loads(surface.read_bytes());tri=[v['vertices'] for v in s['triangles']]
 if len(tri)!=48 or s['self_intersections_checked'] is not False:raise ValueError('SURFACE_SCOPE')
 py_shared=m.helper.classify(s['points_m'],tri);py_other=m.classify(s['points_m'],tri)
 r=subprocess.run([str(a.probe),str(INPUT),'2'],capture_output=True,text=True,check=True,timeout=60);rust=json.loads(r.stdout)
 expected_hits=py_shared['beyond_shared_vertex']+py_shared['beyond_shared_edge']+py_shared['duplicate_pairs']+py_other['intersecting_nonshared_pairs'];expected_shared=py_shared['pairs'];expected_total=expected_shared+py_other['nonshared_aabb_pairs_examined']
 if rust['intersecting_pairs']!=expected_hits or rust['shared_pairs']!=expected_shared or rust['aabb_candidate_pairs']!=expected_total or rust['analysis_ready'] is not False:raise ValueError('PAIR_COUNT_MISMATCH')
 report={'status':'passed','source_sha256':sha(INPUT.read_bytes()),'inspected_surface_sha256':sha(surface.read_bytes()),'probe_sha256':sha(a.probe.read_bytes()),'exporter_sha256':sha(a.exporter.read_bytes()),'rust_source_sha256':sha((ROOT/'crates/analysis/src/surface_intersections.rs').read_bytes()),'python_nonshared_sha256':sha(HELPER.read_bytes()),'python_shared_sha256':sha((ROOT/'scripts/check-all-shared-exact.py').read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'rust':rust,'python_shared':py_shared,'python_nonshared':py_other,'limitations':['same inspector output and related predicate formulations, not independent proof','exact for parsed coordinates, not original CAD','no near-contact clearance or analysis admission']}
 with (a.output/'receipt.json').open('x') as out:json.dump(report,out,indent=2);out.write('\n')
 print(json.dumps({'status':'passed','candidate_pairs':rust['aabb_candidate_pairs'],'shared_pairs':rust['shared_pairs'],'intersections':rust['intersecting_pairs']}))
if __name__=='__main__':main()
