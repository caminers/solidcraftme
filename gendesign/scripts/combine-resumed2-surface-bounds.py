#!/usr/bin/env python3
"""Combine two fully audited conditional upper bounds on the same surfaces."""
import hashlib,json
from fractions import Fraction
from pathlib import Path
R=Path(__file__).resolve().parents[1];O=R/'outputs/stage2-benchmarks'; sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
def load(trial,audit,direction):
    p=O/trial;a=O/audit;r=json.loads(p.read_bytes());v=json.loads(a.read_bytes());x=r[direction]
    if v['trial_receipt_sha256']!=sha(p) or not v[direction]['complete_four_child_subdivision'] or not v[direction]['exact_maximum_matches'] or v[direction]['leaf_file_sha256']!=x['leaf_file_sha256']:raise ValueError('coverage or identity failure')
    return r,{'upper_numerator':x['upward_distance_numerator'],'upper_denominator':x['distance_denominator'],'approximate_upper_mm':float(Fraction(int(x['upward_distance_numerator']),int(x['distance_denominator']))),'trial_sha256':sha(p),'audit_sha256':sha(a),'stop_reason':x['stop_reason']}
a,first=load('whole-surface-exact-resumed2-leaves.json','resumed2-surface-leaf-coverage-audit.json','capture_to_mesh')
b,second=load('whole-surface-exact-indexed-leaves.json','indexed-surface-leaf-coverage-audit.json','mesh_to_capture')
if a['source_sha256']!=b['source_sha256'] or a['mesh_model_sha256']!=b['mesh_model_sha256']:raise ValueError('different surface identities')
report={'source_sha256':a['source_sha256'],'mesh_model_sha256':a['mesh_model_sha256'],'script_sha256':sha(Path(__file__)),'capture_to_mesh':first,'mesh_to_capture':second,'qualification':'research_only_unqualified','limitations':['conditional on trial, tree-auditor and shared source-reader correctness','captured tessellation is not exact CAD','0.5 mm is a computational target, not an engineering acceptance tolerance','no region identity, volume injectivity or physical calibration established']}
(O/'combined-resumed2-surface-bounds.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
