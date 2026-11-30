#!/usr/bin/env python3
"""Exercise generated cuboid face selection through a research worker."""
import argparse,hashlib,importlib.util,json,os,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];BUILD=Path('/tmp/gendesign-stage2-fresh-20261026/debug');HOST=ROOT/'.work/solidcraft/target/ci/debug/examples/experimental_cuboid_capture';SERVICE=BUILD/'examples/research_boundaries_worker';WORKER=BUILD/'examples/experimental_multicase_direct';REPLAY=BUILD/'examples/verify_research_boundary_replay';CLI=BUILD/'gendesign';OUT=ROOT/'outputs/stage2-benchmarks'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run(args,env=None):
    r=subprocess.run([str(x) for x in args],capture_output=True,text=True,timeout=300,env=env)
    if r.returncode:raise RuntimeError(r.stderr)
    return json.loads(r.stdout)
def main():
    parser=argparse.ArgumentParser();parser.add_argument('--bundle',type=Path,default=OUT/'cuboid-derived-8-boundary-bundle-20261027');parser.add_argument('--receipt',type=Path,default=OUT/'cuboid-derived-8-boundary-lifecycle-20261027.json');args=parser.parse_args()
    bundle=args.bundle;receipt=args.receipt
    if bundle.exists() or receipt.exists():raise ValueError('destination exists')
    spec=importlib.util.spec_from_file_location('cuboid_refinement',ROOT/'scripts/test-cuboid-refinement.py');module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module)
    fixture,_=module.fixture(8)
    with tempfile.TemporaryDirectory(prefix='gendesign-derived-cube-') as td:
        root=Path(td);capture=root/'capture';run([HOST,capture]);file=root/'fixture.json';file.write_text(json.dumps(fixture,separators=(',',':')))
        env=os.environ.copy();env['GENDESIGN_TEST_DERIVE_RECTILINEAR_FACES']='1'
        result=run([SERVICE,capture/'request.json',file,WORKER,REPLAY,CLI,bundle.resolve()],env)
        if not result['rectilinear_faces_derived'] or result['qualification']!='research_only_unqualified' or not result['boundary_evidence_retained'] or result['portable_replay']['replayed_cases']!=['service']:raise ValueError('DERIVATION_SCOPE')
        if result['load_uncovered_fraction']>1e-10 or result['support_uncovered_fraction']>1e-10 or result['cli_jacobian']['rectilinear_surface_match']['status']!='matched_parsed_tessellation_only':raise ValueError('DERIVATION_GEOMETRY')
        force=[sum(f['force_n'][a] for f in result['load_forces']) for a in range(3)]
        if any(abs(a-b)>1e-10 for a,b in zip(force,[0.,-10.,0.])) or len(result['constraints'])!=243:raise ValueError('DERIVATION_BOUNDARY')
        replay=run([REPLAY,bundle.resolve()])
        if replay['replayed_cases']!=['service']:raise ValueError('REPLAY')
        report={'status':'passed','generated_mesh_faces_per_boundary':64,'fixed_dofs':len(result['constraints']),'resultant_n':force,'capture_sha256':sha(capture/'request.json'),'bundle_manifest_sha256':sha(bundle/'manifest.json'),'fixture_sha256':sha(file),'script_sha256':sha(Path(__file__)),'fixture_generator_sha256':sha(ROOT/'scripts/test-cuboid-refinement.py'),'service_example_sha256':sha(SERVICE),'details':result,'limitations':['in-process research service only','cuboid tessellation and complete rectilinear grid only','independent CAD face identity, physical calibration and production admission not established']}
        receipt.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({k:report[k] for k in ('status','generated_mesh_faces_per_boundary','fixed_dofs','resultant_n')},indent=2))
if __name__=='__main__':main()
