#!/usr/bin/env python3
"""Check whether fixed projected boundary triples force non-convex quads."""
import argparse
from collections import Counter
from fractions import Fraction
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT/'outputs/stage2-benchmarks/bracket-corrected-support-projection-20261027'
TRIAL = ROOT/'outputs/stage2-benchmarks/bracket-voxel-harmonic-load-projection-20261027'

def sha(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()

def checked(root):
    receipt = json.loads((root/'receipt.json').read_bytes())
    row = next(row for row in receipt['results'] if row['name'] == 'load')
    path = root/'load-input.json'
    if sha(path) != row['input_sha256']:
        raise ValueError('INPUT_IDENTITY')
    return json.loads(path.read_bytes())

def coord(point):
    # Exact rational values of the parsed binary64 coordinates used by the probe.
    return (Fraction(point[0]), Fraction(point[1]))

def turn(a,b,c):
    return (b[0]-a[0])*(c[1]-a[1]) - (b[1]-a[1])*(c[0]-a[0])

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--output', type=Path, required=True)
    args = p.parse_args()
    if args.output.exists():
        raise ValueError('DESTINATION_EXISTS')
    baseline, projected = checked(BASE), checked(TRIAL)
    if baseline['mesh']['cells'] != projected['mesh']['cells'] or baseline['load']['faces'] != projected['load']['faces']:
        raise ValueError('CONNECTIVITY_CHANGED')
    for value in (baseline,projected):
        load = value['load']
        if load['plane_origin_m'] != [0.,0.,0.] or load['plane_u'] != [1.,0.,0.] or load['plane_v'] != [0.,1.,0.]:
            raise ValueError('UNSUPPORTED_PROJECTION_FRAME')
    faces=projected['load']['faces']
    edges=Counter(tuple(sorted((face[i],face[(i+1)%4]))) for face in faces for i in range(4))
    if any(count not in (1,2) for count in edges.values()):
        raise ValueError('PATCH_NONMANIFOLD')
    boundary={node for edge,count in edges.items() if count==1 for node in edge}
    original=baseline['mesh']['nodes_m']; modified=projected['mesh']['nodes_m']
    if len(original)!=len(modified):
        raise ValueError('NODE_COUNT_CHANGED')
    witnesses=[];bad_faces=[]
    for index,face in enumerate(faces):
        before=[coord(original[n]) for n in face];after=[coord(modified[n]) for n in face]
        bt=[turn(before[i],before[(i+1)%4],before[(i+2)%4]) for i in range(4)]
        at=[turn(after[i],after[(i+1)%4],after[(i+2)%4]) for i in range(4)]
        sign=1 if bt[0]>0 else -1
        if any(sign*x<=0 for x in bt):
            raise ValueError('BASELINE_QUAD_NOT_STRICTLY_CONVEX')
        reversed_turns=[i for i,x in enumerate(at) if sign*x<=0]
        if reversed_turns:
            bad_faces.append(index)
            candidates=[i for i in reversed_turns if all(face[(i+j)%4] in boundary for j in range(3))]
            if not candidates:
                raise ValueError('NON_BOUNDARY_OBSTRUCTION')
            i=candidates[0];triple=[face[(i+j)%4] for j in range(3)]
            witnesses.append({'face_index':index,'nodes':face,'fixed_boundary_triple':triple,
                              'baseline_turn_m2':float(bt[i]),'projected_turn_m2':float(at[i]),
                              'projected_turn_exact':str(at[i]),'opposes_baseline_orientation':True})
    if len(bad_faces)!=8 or len(witnesses)!=len(bad_faces):
        raise ValueError('UNEXPECTED_WITNESSES')
    report={'status':'fixed_boundary_obstruction_established_for_this_candidate','bad_face_count':len(bad_faces),
            'load_boundary_nodes':len(boundary),'witnesses':witnesses,'exact_predicate':'rational arithmetic on parsed binary64 XY coordinates',
            'conclusion':'Every failed quad has a reversed boundary-only triple; changing its fourth node cannot make all turns strictly convex with the baseline winding while those three positions remain fixed.',
            'baseline_input_sha256':sha(BASE/'load-input.json'),'projected_input_sha256':sha(TRIAL/'load-input.json'),
            'script_sha256':sha(Path(__file__)),
            'limitations':['only this captured bracket, patch and previously selected projection','sign result is exact for parsed coordinates, not exact CAD','does not rule out moving boundary nodes or changing mesh topology','no physical calibration or general mesh qualification']}
    with args.output.open('x') as f:
        json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps({'status':report['status'],'bad_faces':len(bad_faces),'boundary_only_witnesses':len(witnesses)},indent=2))

if __name__=='__main__':
    main()
