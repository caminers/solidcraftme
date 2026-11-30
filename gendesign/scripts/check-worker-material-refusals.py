#!/usr/bin/env python3
"""Exercise predeclared synthetic material and frame refusals in the research worker."""
import argparse
import copy
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
def sha(data):
    return hashlib.sha256(data).hexdigest()

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('worker', 'verifier', 'output'):
        parser.add_argument('--' + name, required=True, type=Path)
    args = parser.parse_args()
    if args.output.exists() or args.output.is_symlink():
        raise ValueError('OUTPUT_EXISTS')
    worker, verifier = args.worker.resolve(strict=True), args.verifier.resolve(strict=True)
    worker_hash, verifier_hash = sha(worker.read_bytes()), sha(verifier.read_bytes())
    nodes = [[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]]
    material = {'young_moduli_pa':[10e9,5e9,3e9], 'shear_moduli_pa':[2e9,1.2e9,1.5e9], 'poisson_ratios':[.2,.15,.1], 'material_to_part':[[0,-1,0],[1,0,0],[0,0,1]]}
    variants = []
    def variant(name, field, value, expected):
        m=copy.deepcopy(material); m[field]=value; variants.append((name,m,expected))
    variant('valid_rotated_orthotropic', 'material_to_part', material['material_to_part'], None)
    iso={'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[.8e9]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}
    variants.append(('valid_isotropic', iso, None))
    variant('zero_young','young_moduli_pa',[0,5e9,3e9],'ELASTIC_CONSTANT_INVALID')
    variant('negative_shear','shear_moduli_pa',[2e9,-1.2e9,1.5e9],'ELASTIC_CONSTANT_INVALID')
    variant('indefinite_compliance','poisson_ratios',[5,5,5],'ELASTIC_NOT_POSITIVE_DEFINITE_OR_ILL_CONDITIONED')
    variant('ill_conditioned_shear','shear_moduli_pa',[2e9,1.2e9,1e24],'ELASTIC_NOT_POSITIVE_DEFINITE_OR_ILL_CONDITIONED')
    variant('mirrored_frame','material_to_part',[[-1,0,0],[0,1,0],[0,0,1]],'FRAME_NOT_RIGHT_HANDED')
    variant('nonorthonormal_frame','material_to_part',[[1,.1,0],[0,1,0],[0,0,1]],'FRAME_NOT_ORTHONORMAL')
    variant('unknown_material_field','unexpected',1,'unknown field')
    records=[]
    with tempfile.TemporaryDirectory(prefix='gendesign-material-refusals-',dir=ROOT/'.work') as tmp:
        directory=Path(tmp)
        for name, mat, expected in variants:
            request={'schema_version':1,'revision_id':'synthetic-material-refusal','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes,'cells':[[0,1,2,3,4,5,6,7]]},'material':mat,'cases':[{'name':'load','constraints':[{'node':n,'axis':a,'displacement_m':0.} for n in [0,3,4,7] for a in range(3)],'forces':[{'node':1,'force_n':[1.,0.,0.]}]}]}}
            raw=json.dumps(request,separators=(',',':'),allow_nan=False).encode()
            inp=directory/(name+'.json'); inp.write_bytes(raw); out=directory/name
            result=subprocess.run([str(worker),str(inp),str(out)],capture_output=True,text=True,timeout=45)
            manifest=(out/'manifest.json').is_file(); verified=False
            if expected is None:
                if result.returncode!=0 or not manifest: raise ValueError(f'{name}: valid control failed: {result.stderr}')
                check=subprocess.run([str(verifier),str(out),str(inp),sha(raw)],capture_output=True,text=True,timeout=45)
                if check.returncode!=0: raise ValueError(f'{name}: verifier failed: {check.stderr}')
                verified=True
            elif result.returncode==0 or manifest or expected not in result.stderr:
                raise ValueError(f'{name}: expected {expected}, rc={result.returncode}, manifest={manifest}, stderr={result.stderr}')
            records.append({'case':name,'input_sha256':sha(raw),'exit_code':result.returncode,'stderr':result.stderr.strip(),'complete_manifest_present':manifest,'verified':verified})
    if sha(worker.read_bytes())!=worker_hash or sha(verifier.read_bytes())!=verifier_hash: raise ValueError('EXECUTABLE_CHANGED')
    report={'passed':True,'qualification':'research_only_unqualified','worker_sha256':worker_hash,'verifier_sha256':verifier_hash,'script_sha256':sha(Path(__file__).read_bytes()),'cases':records,'limitations':['specified synthetic controls only','verifier shares project libraries','no physical calibration or CAD qualification']}
    args.output.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if __name__=='__main__': main()
