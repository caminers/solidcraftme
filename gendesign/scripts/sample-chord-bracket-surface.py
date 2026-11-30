#!/usr/bin/env python3
"""Sample captured-to-adjusted-bracket surface distances using bilinear subdivisions."""
import argparse
from collections import defaultdict
import hashlib
import importlib.util
import json
from pathlib import Path
import numpy as np

ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks'
SURFACE=BASE/'spatial-surface-pair-bracket-hashchecked-20261027/surface.json'
PROVENANCE=BASE/'spatial-surface-pair-bracket-hashchecked-20261027/receipt.json'
CAPTURE=BASE/'service-surface-pairs-20261027/bracket-surface.3mf'
MESH=BASE/'bracket-chord-expanded-trial-fixed-20261027/mesh.json'
TRIAL=BASE/'bracket-chord-expanded-trial-fixed-20261027/receipt.json'
HELPER=ROOT/'scripts/compare-whole-captured-surface.py'
SUBDIVISIONS=2
FACES=((0,3,2,1),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7))

def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def point(q,u,v):
    return (1-u)*(1-v)*q[0]+u*(1-v)*q[1]+u*v*q[2]+(1-u)*v*q[3]

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    if a.output.exists():raise ValueError('OUTPUT_EXISTS')
    proof=json.dumps(json.loads(PROVENANCE.read_bytes()));trial=json.loads(TRIAL.read_bytes())
    if sha(CAPTURE) not in proof or sha(SURFACE) not in proof or trial['mesh_sha256']!=sha(MESH):raise ValueError('INPUT_IDENTITY')
    surface=json.loads(SURFACE.read_bytes());points=np.asarray(surface['points_m'],dtype=float)*1000
    captured=points[np.asarray([x['vertices'] for x in surface['triangles']],dtype=int)]
    mesh=json.loads(MESH.read_bytes());nodes=np.asarray(mesh['nodes_m'],dtype=float)*1000;owners=defaultdict(list)
    for cell in mesh['cells']:
        for order in FACES:
            face=[cell[i] for i in order];owners[tuple(sorted(face))].append(face)
    if any(len(v)>2 for v in owners.values()):raise ValueError('NONMANIFOLD_FACE')
    faces=[x[0] for x in owners.values() if len(x)==1];triangles=[];bounds=[]
    for face in faces:
        q=nodes[face];bounds.append(float(np.linalg.norm(q[0]-q[1]+q[2]-q[3])/(4*SUBDIVISIONS**2)))
        for i in range(SUBDIVISIONS):
            for j in range(SUBDIVISIONS):
                u0,u1=i/SUBDIVISIONS,(i+1)/SUBDIVISIONS;v0,v1=j/SUBDIVISIONS,(j+1)/SUBDIVISIONS
                a0,b,c,d=point(q,u0,v0),point(q,u1,v0),point(q,u1,v1),point(q,u0,v1)
                triangles.extend(([a0,b,c],[a0,c,d]))
    target=np.asarray(triangles)
    spec=importlib.util.spec_from_file_location('distance_helper',HELPER);helper=importlib.util.module_from_spec(spec);spec.loader.exec_module(helper)
    test=np.array([[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]]]);
    if abs(float(helper.closest_distances(np.array([.2,.2,2.]),test)[0])-2.)>1e-14:raise ValueError('DISTANCE_CONTROL')
    cap_samples,cap_area=helper.samples(captured,20261027);mesh_samples,mesh_area=helper.samples(target,20261028)
    capture_to_mesh=helper.measure(cap_samples,target);mesh_to_capture=helper.measure(mesh_samples,captured)
    report={'status':'sampled_not_qualified','capture_to_mesh':capture_to_mesh,'mesh_to_capture':mesh_to_capture,
            'captured_triangles':len(captured),'exterior_bilinear_quads':len(faces),'subdivision_per_axis':SUBDIVISIONS,'approximation_triangles':len(target),
            'max_bilinear_to_facets_bound_estimate_mm':max(bounds),'captured_area_mm2':cap_area,'faceted_exterior_area_mm2':mesh_area,
            'seeds':[20261027,20261028],'surface_sha256':sha(SURFACE),'capture_sha256':sha(CAPTURE),'mesh_sha256':sha(MESH),
            'trial_receipt_sha256':sha(TRIAL),'helper_sha256':sha(HELPER),'script_sha256':sha(Path(__file__)),
            'limitations':['sampled maxima are not whole-surface error bounds','bilinear-to-facets formula evaluated in floating point without directed rounding','floating nearest-triangle search with eight exhaustive spot checks per direction','captured tessellation is not exact CAD','no engineering tolerance, global injectivity or physical calibration']}
    with a.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
    print(json.dumps(report,indent=2))

if __name__=='__main__':main()
