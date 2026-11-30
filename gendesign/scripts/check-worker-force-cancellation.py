#!/usr/bin/env python3
"""Compare worker-exported fields for equivalent nodal loads with cancellation."""
import argparse
import hashlib
import json
import math
import struct
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / 'outputs/stage2-benchmarks/worker-force-cancellation.json'
def sha(raw):
    return hashlib.sha256(raw).hexdigest()
def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--worker', required=True, type=Path)
    parser.add_argument('--verifier', required=True, type=Path)
    parser.add_argument('--output', type=Path, default=OUT)
    args = parser.parse_args()
    nodes = [[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]]
    def constraints(fixed):
        return [{'node':i,'axis':a,'displacement_m':0.0} for i,p in enumerate(nodes) if fixed or p[0] == 0 for a in range(3)]
    def case(name, fixed, large):
        return {'name':name, 'constraints':constraints(fixed), 'forces':[{'node':0 if fixed else 1,'force_n':[x,0,0]} for x in ([1e12,1e-5,-1e12] if large else [1e-5])]}
    request = {'schema_version':1,'revision_id':'synthetic-cancellation-check','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,
               'study':{'schema_version':1,'mesh':{'nodes_m':nodes,'cells':[[0,1,2,3,4,5,6,7]]},'material':{'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[8e8]*3,'poisson_ratios':[0.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]},'cases':[case('free-base',False,False),case('free-cancel',False,True),case('fixed-base',True,False),case('fixed-cancel',True,True)]}}
    raw=json.dumps(request,separators=(',',':'),allow_nan=False).encode()
    with tempfile.TemporaryDirectory(prefix='gendesign-force-') as directory:
        temp=Path(directory); inp=temp/'input.json'; out=temp/'output'; inp.write_bytes(raw)
        subprocess.run([str(args.worker.resolve()),str(inp),str(out)],check=True,capture_output=True,text=True,timeout=45)
        subprocess.run([str(args.verifier.resolve()),str(out),str(inp),sha(raw)],check=True,capture_output=True,text=True,timeout=45)
        manifest=json.loads((out/'manifest.json').read_bytes())
        fields={}; summaries={}
        for entry in manifest['cases']:
            child=out/entry['directory']; m=json.loads((child/'manifest.json').read_bytes())
            case_fields={}
            for quantity in ('displacement','reaction','strain','stress'):
                pointer=m['chunked_fields'][quantity]; data=(child/pointer['file']).read_bytes()
                if sha(data)!=pointer['sha256']:raise ValueError('field manifest digest mismatch')
                metadata=json.loads(data); values=[]; count=0
                for index,chunk in enumerate(metadata['chunks']):
                    data=(child/f'{quantity}-{index:06}.bin').read_bytes()
                    if len(data)!=chunk['bytes'] or sha(data)!=chunk['sha256'] or chunk['start_record']!=count:raise ValueError('field chunk mismatch')
                    values.extend(x[0] for x in struct.iter_unpack('<d',data)); count += chunk['record_count']
                if not all(math.isfinite(x) for x in values):raise ValueError('nonfinite field')
                case_fields[quantity]=values
            fields[entry['name']]=case_fields
            summaries[entry['name']]=json.loads((child/'summary.json').read_bytes())
        comparisons={}
        for prefix in ('free','fixed'):
            comparisons[prefix]={}
            for quantity in ('displacement','reaction','strain','stress'):
                reference=fields[prefix+'-base'][quantity];actual=fields[prefix+'-cancel'][quantity]
                if len(reference)!=len(actual):raise ValueError('field lengths differ')
                error=math.sqrt(sum((a-b)**2 for a,b in zip(actual,reference))); scale=math.sqrt(sum(x*x for x in reference))
                if error > (1e-12*scale if scale else 1e-20):raise ValueError('field mismatch')
                comparisons[prefix][quantity]={'absolute_l2':error,'reference_l2':scale}
        reaction=fields['fixed-cancel']['reaction'][0]
        if abs(reaction+1e-5)>1e-18:raise ValueError('reaction mismatch')
        if any(s['free_relative_residual']>1e-8 for s in summaries.values()):raise ValueError('residual mismatch')
    receipt={'input_sha256':sha(raw),'worker_sha256':sha(args.worker.read_bytes()),'verifier_sha256':sha(args.verifier.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'cases':comparisons,'fixed_reaction_n':reaction,'verifier_passed':True,'passed':True,'qualification':'research_only_unqualified','limitations':['synthetic numerical cancellation; no CAD mapping, physical material or load transfer qualification','direct worker process and synthetic fixture; no service socket or desktop']}
    args.output.write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
if __name__ == '__main__':
    main()
