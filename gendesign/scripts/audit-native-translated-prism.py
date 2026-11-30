#!/usr/bin/env python3
"""Check native face planes and wires against a verified translated-prism bundle."""
import argparse
import copy
import hashlib
import importlib.util
import io
import json
import subprocess
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BUNDLE = ROOT/'outputs/stage2-benchmarks/translated-prism-partition-final-20261027/bundle'
PROBE = ROOT/'.work/solidcraft/target/ci/debug/examples/research_native_trim_probe'
CLI = ROOT/'target/debug/gendesign'
TRIMS = ROOT/'scripts/audit-native-cuboid-trims.py'
BOUNDS_MM = ((-125.,125.,0.),(125.,250.,375.))

def sha(data):
    return hashlib.sha256(data).hexdigest()

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--bundle',type=Path,default=BUNDLE)
    parser.add_argument('--probe',type=Path,default=PROBE)
    parser.add_argument('--cli',type=Path,default=CLI)
    parser.add_argument('--bounds-mm',type=float,nargs=6,metavar=('MIN_X','MIN_Y','MIN_Z','MAX_X','MAX_Y','MAX_Z'),help='independently specified expected native bounds in millimetres')
    args=parser.parse_args()
    bundle=args.bundle
    probe_path=args.probe
    cli=args.cli
    bounds=(tuple(args.bounds_mm[:3]),tuple(args.bounds_mm[3:])) if args.bounds_mm else BOUNDS_MM
    if args.output.exists():
        raise ValueError('DESTINATION_EXISTS')
    spec=importlib.util.spec_from_file_location('trims',TRIMS)
    trims=importlib.util.module_from_spec(spec); spec.loader.exec_module(trims)
    manifest_raw=(bundle/'manifest.json').read_bytes(); manifest=json.loads(manifest_raw); revision=manifest['revision']
    source=trims.base.blob(bundle,revision['source']['digest'])
    face_map=json.loads(trims.base.blob(bundle,revision['face_map']['digest']))
    surface=trims.base.blob(bundle,revision['surface']['digest'])
    objects={x['object_id'] for x in face_map['bindings']}
    if len(objects)!=1: raise ValueError('OBJECT_IDENTITY')
    verified=json.loads(subprocess.run([str(cli),'inspect-research-cuboid',str(bundle.resolve()),str(next(iter(objects)))],capture_output=True,text=True,check=True,timeout=120).stdout)
    if verified['bundle_manifest_sha256']!=sha(manifest_raw) or verified['revision_id']!=revision['revision_id'] or verified['surface_sha256']!=sha(surface) or verified['face_map_sha256']!=revision['face_map']['digest'] or verified['classification']['status']!='matched_parsed_tessellation_only' or verified['analysis_admitted'] is not False:
        raise ValueError('BUNDLE_IDENTITY')
    with tempfile.TemporaryDirectory(prefix='translated-native-',dir=ROOT/'.work') as d:
        path=Path(d)/'source.solidcraft';path.write_bytes(source)
        probe=json.loads(subprocess.run([str(probe_path),str(path)],capture_output=True,text=True,check=True,timeout=120).stdout)
    if probe['source_sha256']!=sha(source) or probe['scope']!='host_kernel_native_line_loop_diagnostic_only': raise ValueError('PROBE_IDENTITY')
    with zipfile.ZipFile(io.BytesIO(surface)) as z:
        mesh=ET.fromstring(z.read('3D/3dmodel.model'))
    faces=trims.check(revision,face_map,mesh,probe,bounds)
    mutations=[]
    for name in ('changed_endpoint','reordered_edge','unsupported_curve','extra_loop','swapped_binding','wrong_expected_bounds'):
        fmap=copy.deepcopy(face_map); native=copy.deepcopy(probe); test_bounds=bounds
        f=native['bodies'][0]['face_planes'][0]
        if name=='changed_endpoint': f['native_line_loops'][0][0]['end'][0]+=0.01
        elif name=='reordered_edge': f['native_line_loops'][0][0],f['native_line_loops'][0][1]=f['native_line_loops'][0][1],f['native_line_loops'][0][0]
        elif name=='unsupported_curve': f['native_line_loops']=None
        elif name=='extra_loop': f['native_line_loops'].append(copy.deepcopy(f['native_line_loops'][0]))
        elif name=='swapped_binding': fmap['bindings'][0]['face_index'],fmap['bindings'][1]['face_index']=fmap['bindings'][1]['face_index'],fmap['bindings'][0]['face_index']
        else: test_bounds=((bounds[0][0]+1.,bounds[0][1],bounds[0][2]),bounds[1])
        try: trims.check(revision,fmap,mesh,native,test_bounds)
        except (ValueError,KeyError,IndexError,TypeError): mutations.append(name)
        else: raise ValueError('MUTATION_ACCEPTED '+name)
    report={'status':'passed','bounds_mm':bounds,'revision_id':revision['revision_id'],'manifest_sha256':sha(manifest_raw),'source_sha256':sha(source),'surface_sha256':sha(surface),'face_map_sha256':revision['face_map']['digest'],'native_faces':faces,'mutations_refused':mutations,'tolerance_mm':trims.TOL,'probe_sha256':sha(probe_path.read_bytes()),'cli_sha256':sha(cli.read_bytes()),'plane_script_sha256':sha((ROOT/'scripts/audit-native-cuboid-planes.py').read_bytes()),'trim_script_sha256':sha(TRIMS.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['same CAD kernel for capture and reconstruction','one caller-specified axis-aligned cuboid fixture','floating comparisons do not certify rounding or general CAD fidelity','source is not authenticated','no production admission or physical calibration']}
    with args.output.open('x') as f:
        json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
    print(json.dumps(report,indent=2))

if __name__=='__main__':main()
