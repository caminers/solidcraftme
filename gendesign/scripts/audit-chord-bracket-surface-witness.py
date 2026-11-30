#!/usr/bin/env python3
"""Exhaustively recheck the two retained sampled surface-distance witnesses."""
import argparse
from collections import defaultdict
import hashlib
import importlib.util
import json
from pathlib import Path
import numpy as np

ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks'
SAMPLE=BASE/'bracket-chord-surface-distance-samples-20261027.json'
MESH=BASE/'bracket-chord-expanded-trial-fixed-20261027/mesh.json'
SURFACE=BASE/'spatial-surface-pair-bracket-hashchecked-20261027/surface.json'
HELPER=ROOT/'scripts/compare-whole-captured-surface.py'
SAMPLER=ROOT/'scripts/sample-chord-bracket-surface.py'

def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def module(name,path):
    spec=importlib.util.spec_from_file_location(name,path);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--output',type=Path,required=True);args=parser.parse_args()
    if args.output.exists():raise ValueError('OUTPUT_EXISTS')
    receipt=json.loads(SAMPLE.read_bytes())
    if receipt['mesh_sha256']!=sha(MESH) or receipt['surface_sha256']!=sha(SURFACE) or receipt['helper_sha256']!=sha(HELPER) or receipt['script_sha256']!=sha(SAMPLER):raise ValueError('INPUT_IDENTITY')
    sample=module('chord_sampler',SAMPLER);helper=module('distance_helper',HELPER)
    mesh=json.loads(MESH.read_bytes());nodes=np.asarray(mesh['nodes_m'],dtype=float)*1000;owners=defaultdict(list)
    for cell in mesh['cells']:
        for order in sample.FACES:
            face=[cell[i] for i in order];owners[tuple(sorted(face))].append(face)
    if any(len(v)>2 for v in owners.values()):raise ValueError('NONMANIFOLD_FACE')
    triangles=[];n=receipt['subdivision_per_axis']
    for own in owners.values():
        if len(own)!=1:continue
        q=nodes[own[0]]
        for i in range(n):
            for j in range(n):
                u0,u1=i/n,(i+1)/n;v0,v1=j/n,(j+1)/n
                a,b,c,d=sample.point(q,u0,v0),sample.point(q,u1,v0),sample.point(q,u1,v1),sample.point(q,u0,v1)
                triangles.extend(([a,b,c],[a,c,d]))
    target=np.asarray(triangles);surface=json.loads(SURFACE.read_bytes());points=np.asarray(surface['points_m'],dtype=float)*1000;captured=points[np.asarray([t['vertices'] for t in surface['triangles']],dtype=int)]
    if len(target)!=receipt['approximation_triangles'] or len(captured)!=receipt['captured_triangles']:raise ValueError('TRIANGLE_COUNT')
    results=[]
    for label,tri in [('capture_to_mesh',target),('mesh_to_capture',captured)]:
        prior=receipt[label];witness=np.asarray(prior['max_sample_point_mm']);distances=helper.closest_distances(witness,tri);index=int(np.argmin(distances));actual=float(distances[index]);error=abs(actual-prior['max_mm'])
        if error>1e-9:raise ValueError('WITNESS_DISTANCE_MISMATCH')
        results.append({'direction':label,'target_triangles_checked':len(tri),'exhaustive_distance_mm':actual,'reported_distance_mm':prior['max_mm'],'difference_mm':error,'closest_triangle_index':index})
    report={'status':'passed_sample_witness_check','results':results,'sampling_receipt_sha256':sha(SAMPLE),'mesh_sha256':sha(MESH),'surface_sha256':sha(SURFACE),'helper_sha256':sha(HELPER),'sampler_sha256':sha(SAMPLER),'script_sha256':sha(Path(__file__)),
            'limitations':['exhaustive only for two sampled points','shares floating nearest-triangle function with indexed sampler','faceted bilinear approximation and captured surface are not exact CAD','no whole-surface bound or physical qualification']}
    with args.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
    print(json.dumps(report,indent=2))

if __name__=='__main__':main()
