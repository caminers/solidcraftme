#!/usr/bin/env python3
"""Independently read synthetic integration-point VTK files with meshio."""
import hashlib,json,shutil,subprocess,tempfile
from pathlib import Path
import meshio
import numpy as np
ROOT=Path(__file__).resolve().parents[1]; CLI=ROOT/'target/debug/gendesign'; OUT=ROOT/'outputs/stage2-benchmarks/integration-vtu-meshio-20261027.json'
CASES=[('hex',ROOT/'outputs/stage2-benchmarks/cuboid-single-revision-refinement-final-20261027/bundle-8','service','worker/case-000'),('tetra',ROOT/'outputs/stage2-benchmarks/tetra-vtu-retained-bundle-20261027','experimental-case-1','worker')]
sha=lambda b:hashlib.sha256(b).hexdigest()
def run(bundle,case,quantity,dest):return subprocess.run([str(CLI),'export-research-integration-vtu',str(bundle),case,quantity,str(dest)],capture_output=True,text=True,timeout=120)
if OUT.exists():raise ValueError('DESTINATION_EXISTS')
results=[]
for name,bundle,case,worker in CASES:
    worker=bundle/worker;mesh=json.loads((worker/'mesh.json').read_bytes());nodes=np.asarray(mesh['nodes_m']);cells=np.asarray(mesh['cells']);points=[]
    for cell in cells:
        p=nodes[cell]
        if name=='tetra':points.append(p.mean(axis=0));continue
        for x in (-1,1):
            for y in (-1,1):
                for z in (-1,1):
                    signs=np.asarray([[-1,-1,-1],[1,-1,-1],[1,1,-1],[-1,1,-1],[-1,-1,1],[1,-1,1],[1,1,1],[-1,1,1]])
                    q=np.asarray([x,y,z])/np.sqrt(3);weights=np.prod(1+signs*q,axis=1)/8;points.append(weights@p)
    for quantity in ('stress','strain'):
        dest=ROOT/f'outputs/stage2-benchmarks/{name}-{quantity}-integration-20261027.vtu'
        if dest.exists():raise ValueError('DESTINATION_EXISTS')
        p=run(bundle,case,quantity,dest)
        if p.returncode:raise ValueError(p.stderr)
        report=json.loads(p.stdout);expected=[];field=json.loads((worker/f'{quantity}.manifest.json').read_bytes())
        for i,c in enumerate(field['chunks']):
            raw=(worker/f'{quantity}-{i:06}.bin').read_bytes()
            if sha(raw)!=c['sha256'] or len(raw)!=c['bytes']:raise ValueError('CHUNK_DIGEST')
            expected.append(np.frombuffer(raw,dtype='<f8').reshape(-1,6))
        read=meshio.read(dest);values=np.concatenate(expected);error=float(np.max(np.abs(read.points-np.asarray(points))))
        if len(read.cells)!=1 or read.cells[0].type!='vertex' or not np.array_equal(read.cells[0].data[:,0],np.arange(len(values))) or not np.array_equal(read.point_data[quantity],values) or error>1e-14 or report['analysis_admitted'] is not False:raise ValueError('RESULT_MISMATCH')
        before=sha(dest.read_bytes());assert run(bundle,case,quantity,dest).returncode!=0 and sha(dest.read_bytes())==before
        results.append({'case':name,'quantity':quantity,'records':len(values),'max_position_error_m':error,'vtu_sha256':before,'exact_values':True,'existing_destination_refused':True})
with tempfile.TemporaryDirectory(dir=ROOT/'.work',prefix='integration-vtu-test-') as td:
    dest=Path(td)/'bad.vtu';assert run(CASES[0][1],CASES[0][2],'displacement',dest).returncode!=0 and not dest.exists()
    copy=Path(td)/'bundle';shutil.copytree(CASES[0][1],copy);chunk=copy/'worker/case-000/stress-000000.bin';b=bytearray(chunk.read_bytes());b[0]^=1;chunk.write_bytes(b)
    assert run(copy,'service','stress',dest).returncode!=0 and not dest.exists()
receipt={'status':'passed','meshio_version':meshio.__version__,'meshio_wheel_sha256':'0736c6e34ecc768f62f2cde5d8233a3529512a9399b25c68ea2ca0d5900cdc10','cli_sha256':sha(CLI.read_bytes()),'test_sha256':sha(Path(__file__).read_bytes()),'spec_sha256':sha((ROOT/'docs/benchmarks/stage-2-numerics.md').read_bytes()),'cases':results,'unsupported_quantity_refused':True,'corrupt_bundle_refused':True,'limitations':['synthetic fields; no independent solve or physical material qualification','point clouds do not bound continuous fields','meshio readback, no interactive viewer']}
with OUT.open('x') as f:json.dump(receipt,f,indent=2);f.write('\n')
print(json.dumps(receipt,indent=2))
