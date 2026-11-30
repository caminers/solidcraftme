#!/usr/bin/env python3
"""Compare current Rust bracket pair counts with current Python exact checks."""
import argparse,hashlib,importlib.util,json,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];SOURCE=ROOT/'outputs/stage2-benchmarks/host-tight-welded.3mf';OLD=ROOT/'outputs/stage2-benchmarks/inspected-surface-exact.json';HELPER=ROOT/'scripts/check-nonshared-exact.py';sha=lambda b:hashlib.sha256(b).hexdigest()
spec=importlib.util.spec_from_file_location('nonshared',HELPER);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--probe',type=Path,required=True);p.add_argument('--exporter',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args();a.output.mkdir(exist_ok=False)
 old=json.loads(OLD.read_bytes())
 if sha(SOURCE.read_bytes())!=old['source_sha256']:raise ValueError('SOURCE_CHANGED')
 path=a.output/'surface.json';subprocess.run([str(a.exporter),str(SOURCE),'2',str(path)],check=True,timeout=120);raw=path.read_bytes();s=json.loads(raw);tri=[t['vertices'] for t in s['triangles']]
 if s['object_id']!=2 or s['self_intersections_checked'] is not False:raise ValueError('SURFACE_SCOPE')
 shared=m.helper.classify(s['points_m'],tri);nonshared=m.classify(s['points_m'],tri)
 result=subprocess.run([str(a.probe),'--spatial-budget','40000000',str(SOURCE),'2'],capture_output=True,text=True,check=True,timeout=60);rust=json.loads(result.stdout);(a.output/'rust.json').write_text(result.stdout)
 hits=shared['beyond_shared_vertex']+shared['beyond_shared_edge']+shared['duplicate_pairs']+nonshared['intersecting_nonshared_pairs'];candidates=shared['pairs']+nonshared['nonshared_aabb_pairs_examined']
 if rust['inspection_sha256']!=sha(raw) or rust['work_limit']!=40000000 or rust['shared_pairs']!=shared['pairs'] or rust['aabb_candidate_pairs']!=candidates or rust['intersecting_pairs']!=hits or rust['analysis_ready'] is not False:raise ValueError('PAIR_MISMATCH')
 report={'status':'passed_current_representation' if hits==0 else 'intersections_detected','source_sha256':sha(SOURCE.read_bytes()),'current_inspected_sha256':sha(raw),'historical_inspected_sha256':old['inspected_surface_sha256'],'historical_bytes_identical':sha(raw)==old['inspected_surface_sha256'],'probe_sha256':sha(a.probe.read_bytes()),'exporter_sha256':sha(a.exporter.read_bytes()),'rust_source_sha256':sha((ROOT/'crates/analysis/src/surface_intersections.rs').read_bytes()),'python_nonshared_sha256':sha(HELPER.read_bytes()),'python_shared_sha256':sha((ROOT/'scripts/check-all-shared-exact.py').read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'rust':rust,'python_shared':shared,'python_nonshared':nonshared,'limitations':['previous inspection bytes differ; identity with historical representation is unverified','related exact predicates are not independent proof','no CAD fidelity, clearance or production admission']}
 with (a.output/'receipt.json').open('x') as out:json.dump(report,out,indent=2);out.write('\n')
 print(json.dumps({'status':report['status'],'previous_bytes_match':report['historical_bytes_identical'],'candidate_pairs':candidates,'intersections':hits}))
 if hits:raise SystemExit(1)
if __name__=='__main__':main()
