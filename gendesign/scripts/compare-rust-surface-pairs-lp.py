#!/usr/bin/env python3
"""Compare bounded Rust surface-pair decisions against barycentric LP fixtures."""
import argparse,hashlib,importlib.util,json,random,subprocess
from pathlib import Path
import numpy,scipy
ROOT=Path(__file__).resolve().parents[1];REF=ROOT/'scripts/compare-triangle-predicates-lp.py';sha=lambda b:hashlib.sha256(b).hexdigest()
spec=importlib.util.spec_from_file_location('lp_reference',REF);ref=importlib.util.module_from_spec(spec);spec.loader.exec_module(ref)
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--probe',type=Path,required=True);p.add_argument('--output',type=Path,required=True);args=p.parse_args();args.output.mkdir(exist_ok=False);rng=random.Random(20261027);surfaces=[];reference=[];groups=[]
 for planar in (False,True):
  for count in (0,1,2):
   group={'mode':'coplanar' if planar else '3d','shared':count,'start':len(surfaces),'cases':600};groups.append(group)
   while len(surfaces)<group['start']+600:
    points=[]
    while len(points)<6-count:
     q=[rng.randint(-4,4),rng.randint(-4,4),0 if planar else rng.randint(-4,4)]
     if q not in points:points.append(q)
    a=[0,1,2];b=[*range(count),*range(3,6-count)]
    if not ref.nondegenerate([points[i] for i in a]) or not ref.nondegenerate([points[i] for i in b]):continue
    rng.shuffle(a);rng.shuffle(b);expected,status=ref.barycentric_lp(points,a,b,set(a)&set(b))
    if expected is None:raise ValueError('LP_AMBIGUOUS')
    reference.append({'intersects':expected,'lp_status':status})
    surfaces.append({'object_id':1,'points_m':points,'triangles':[{'vertices':a,'face_index':0},{'vertices':b,'face_index':1}],'area_by_face_m2':{},'signed_volume_m3':1.,'bounds_min_m':[-4.,-4.,-4.],'bounds_max_m':[4.,4.,4.],'weld_tolerance_m':1e-9,'max_weld_displacement_m':0.,'self_intersections_checked':False})
 fixtures=args.output/'fixtures.json';fixtures.write_text(json.dumps(surfaces,separators=(',',':')));expected_file=args.output/'lp-reference.json';expected_file.write_text(json.dumps(reference,separators=(',',':')))
 run=subprocess.run([str(args.probe),'--batch',str(fixtures)],capture_output=True,text=True,check=True,timeout=120);rust=json.loads(run.stdout);rust_file=args.output/'rust-results.json';rust_file.write_text(json.dumps(rust,separators=(',',':')))
 if len(rust)!=len(reference):raise ValueError('RESULT_COUNT')
 mismatches=[i for i,(actual,expected) in enumerate(zip(rust,reference)) if bool(actual['intersecting_pairs'])!=expected['intersects'] or actual['analysis_ready'] is not False]
 report={'status':'passed' if not mismatches else 'failed','seed':20261027,'groups':groups,'cases':len(rust),'mismatches':mismatches[:25],'mismatch_count':len(mismatches),'ambiguous_count':0,'fixtures_sha256':sha(fixtures.read_bytes()),'reference_sha256':sha(expected_file.read_bytes()),'rust_results_sha256':sha(rust_file.read_bytes()),'probe_sha256':sha(args.probe.read_bytes()),'rust_source_sha256':sha((ROOT/'crates/analysis/src/surface_intersections.rs').read_bytes()),'lp_source_sha256':sha(REF.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'numerics_sha256':sha((ROOT/'docs/benchmarks/stage-2-numerics.md').read_bytes()),'scipy_version':scipy.__version__,'numpy_version':numpy.__version__,'limitations':['HiGHS is floating-point, not an exact oracle','small synthetic pairs do not prove general predicates or mesh correctness','no CAD fidelity, clearance or admission decision']}
 with (args.output/'receipt.json').open('x') as out:json.dump(report,out,indent=2);out.write('\n')
 print(json.dumps({k:report[k] for k in ('status','cases','mismatch_count','ambiguous_count')},indent=2))
 if mismatches:raise SystemExit(1)
if __name__=='__main__':main()
