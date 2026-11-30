#!/usr/bin/env python3
"""Independent trilinear Hex8 Jacobian sampling diagnostic; research only."""
import argparse
import hashlib
import importlib.util
import itertools
import json
import math
import zipfile
from pathlib import Path

spec=importlib.util.spec_from_file_location('fieldcraft_volume',Path(__file__).with_name('inspect-fieldcraft-volume.py'))
module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module)
Reader=module.Reader
signs=((-1,-1,-1),(1,-1,-1),(1,1,-1),(-1,1,-1),(-1,-1,1),(1,-1,1),(1,1,1),(-1,1,1))

def jacobian(points,at):
    if len(points)!=8:raise ValueError('Hex8 needs eight nodes')
    r,s,t=at
    cols=[[0.0]*3 for _ in range(3)]
    for p,(a,b,c) in zip(points,signs):
        weights=(a*(1+b*s)*(1+c*t)/8,b*(1+a*r)*(1+c*t)/8,c*(1+a*r)*(1+b*s)/8)
        for i in range(3):
            for j in range(3):cols[j][i]+=p[i]*weights[j]
    u,v,w=cols
    det=u[0]*(v[1]*w[2]-v[2]*w[1])+u[1]*(v[2]*w[0]-v[0]*w[2])+u[2]*(v[0]*w[1]-v[1]*w[0])
    scale=math.prod(math.sqrt(sum(x*x for x in c)) for c in cols)
    if not math.isfinite(det) or not math.isfinite(scale) or scale<=1e-24:raise ValueError('degenerate Jacobian columns')
    return det,det/scale

def main():
    ap=argparse.ArgumentParser();ap.add_argument('model',type=Path);ap.add_argument('output',type=Path);a=ap.parse_args()
    raw=a.model.read_bytes();sha=lambda b:hashlib.sha256(b).hexdigest()
    with zipfile.ZipFile(a.model) as z:
        manifest=json.loads(z.read('fieldcraft.json'));data=z.read('mesh.bin');info=manifest['parts']['mesh.bin']
        if manifest['format']!='fieldcraft/1' or len(data)!=info['bytes'] or sha(data)!=info['sha256']:raise ValueError('invalid mesh archive')
    reader=Reader(data)
    if reader.take(8)!=b'MCMESH01':raise ValueError('unsupported mesh')
    nn,ne,ng,nt,nnt=reader.read('5Q')
    if not 0<nn<=2_000_000 or not 0<ne<=2_000_000:raise ValueError('mesh size')
    nodes={}
    for _ in range(nn):
        lab,*p=reader.read('I3d')
        if lab in nodes or not all(math.isfinite(x) for x in p):raise ValueError('bad node')
        nodes[lab]=p
    elements={}
    for _ in range(ne):
        lab,kind=reader.read('IB');conn=reader.read('8I')
        if kind!=10 or lab in elements or len(set(conn))!=8 or any(n not in nodes for n in conn):raise ValueError('bad element')
        elements[lab]=conn
    g=1/math.sqrt(3)
    samples={'corners':list(itertools.product((-1.,1.),repeat=3)),
             'gauss':list(itertools.product((-g,g),repeat=3)), 'center':[(0.,0.,0.)]}
    reports={name:{'minimum_normalized':None,'minimum_determinant_mm3':None,'below_0_3_elements':0,'below_0_5_elements':0,'nonpositive_elements':0,'worst':None} for name in samples}
    for lab,conn in elements.items():
        pts=[nodes[n] for n in conn]
        for name,locations in samples.items():
            values=[(*jacobian(pts,loc),loc) for loc in locations]
            det=min(x[0] for x in values);worst=min(values,key=lambda x:x[1]);s=reports[name]
            s['minimum_determinant_mm3']=det if s['minimum_determinant_mm3'] is None else min(det,s['minimum_determinant_mm3'])
            if s['minimum_normalized'] is None or worst[1]<s['minimum_normalized']:
                s['minimum_normalized']=worst[1];s['worst']={'element':lab,'reference_position':worst[2], 'centroid_mm':[sum(p[i] for p in pts)/8 for i in range(3)]}
            s['below_0_3_elements']+=worst[1]<0.3;s['below_0_5_elements']+=worst[1]<0.5;s['nonpositive_elements']+=det<=0
    out={'model_sha256':sha(raw),'mesh_sha256':sha(data),'script_sha256':sha(Path(__file__).read_bytes()),'nodes':nn,'elements':ne,'samples':reports,'qualification':'research_only_unqualified','limitations':['sampled Jacobians do not prove positivity everywhere','this is not a complete FieldCraft quality metric or CAD fidelity check','no qualified region of interest established']}
    a.output.write_text(json.dumps(out,indent=2)+'\n');print(json.dumps(out,indent=2))
if __name__=='__main__':main()
