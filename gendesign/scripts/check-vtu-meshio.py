#!/usr/bin/env python3
"""Independent meshio readback of two synthetic research VTK exports."""
import hashlib
import json
from pathlib import Path
import meshio
import numpy as np

ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/'outputs/stage2-benchmarks/vtu-meshio-comparison-20261027.json'
CASES=[('hex',ROOT/'outputs/stage2-benchmarks/cuboid-single-revision-refinement-final-20261027/bundle-8',ROOT/'outputs/stage2-benchmarks/cuboid-displacement-vtu-20261027.vtu','hexahedron','worker/case-000'),('tetra',ROOT/'outputs/stage2-benchmarks/tetra-vtu-retained-bundle-20261027',ROOT/'outputs/stage2-benchmarks/tetra-displacement-vtu-20261027.vtu','tetra','worker')]
sha=lambda data:hashlib.sha256(data).hexdigest()
if OUT.exists():raise ValueError('DESTINATION_EXISTS')
results=[]
for name,bundle,export,cell_type,worker_path in CASES:
    worker=bundle/worker_path; mesh=json.loads((worker/'mesh.json').read_bytes());field=json.loads((worker/'displacement.manifest.json').read_bytes());parts=[]
    for i,c in enumerate(field['chunks']):
        raw=(worker/f'displacement-{i:06}.bin').read_bytes()
        if sha(raw)!=c['sha256'] or len(raw)!=c['bytes']:raise ValueError('INPUT_CHUNK_DIGEST')
        parts.append(np.frombuffer(raw,dtype='<f8').reshape(-1,3))
    read=meshio.read(export)
    if len(read.cells)!=1 or read.cells[0].type!=cell_type:raise ValueError('CELL_TYPE')
    if not np.array_equal(read.points,np.asarray(mesh['nodes_m'])) or not np.array_equal(read.cells[0].data,np.asarray(mesh['cells'])) or not np.array_equal(read.point_data['displacement_m'],np.concatenate(parts)):raise ValueError('READER_MISMATCH')
    results.append({'name':name,'bundle_manifest_sha256':sha((bundle/'manifest.json').read_bytes()),'vtu_sha256':sha(export.read_bytes()),'nodes':len(read.points),'cells':len(read.cells[0].data),'cell_type':cell_type,'exact_arrays_match':True})
receipt={'status':'passed','meshio_version':meshio.__version__,'meshio_wheel_sha256':'0736c6e34ecc768f62f2cde5d8233a3529512a9399b25c68ea2ca0d5900cdc10','script_sha256':sha(Path(__file__).read_bytes()),'spec_sha256':sha((ROOT/'docs/benchmarks/stage-2-numerics.md').read_bytes()),'cases':results,'limitations':['independent library reader, not an interactive viewer','synthetic fields only, no CAD or physical qualification','same source values, no independent numerical solution']}
with OUT.open('x') as f:json.dump(receipt,f,indent=2);f.write('\n')
print(json.dumps(receipt,indent=2))
