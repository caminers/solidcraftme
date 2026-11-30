#!/usr/bin/env python3
"""Select the smaller conditional upper bound per direction from audited trials."""
import hashlib,json
from fractions import Fraction
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
paths=[OUT/'whole-surface-exact-projected-leaves.json',OUT/'whole-surface-exact-indexed-leaves.json']
audits=[OUT/'projected-surface-leaf-coverage-audit.json',OUT/'indexed-surface-leaf-coverage-audit.json']
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
receipts=[json.loads(p.read_bytes()) for p in paths]
for r,a,p in zip(receipts,audits,paths,strict=True):
    audit=json.loads(a.read_bytes())
    if audit['trial_receipt_sha256']!=sha(p) or not audit['capture_to_mesh']['exact_maximum_matches'] or not audit['mesh_to_capture']['exact_maximum_matches'] or not audit['capture_to_mesh']['complete_four_child_subdivision'] or not audit['mesh_to_capture']['complete_four_child_subdivision']:raise ValueError('audit mismatch')
if any(r['source_sha256']!=receipts[0]['source_sha256'] or r['mesh_model_sha256']!=receipts[0]['mesh_model_sha256'] for r in receipts):raise ValueError('surface identities differ')
chosen={}
for direction in ('capture_to_mesh','mesh_to_capture'):
    options=[]
    for p,a,r in zip(paths,audits,receipts,strict=True):
        d=r[direction];bound=Fraction(int(d['upward_distance_numerator']),int(d['distance_denominator']));options.append((bound,p,a,d))
    bound,p,a,d=min(options,key=lambda v:v[0]);chosen[direction]={'bound_numerator':str(bound.numerator),'bound_denominator':str(bound.denominator),'approximate_upper_mm':float(bound),'source_receipt':p.name,'source_receipt_sha256':sha(p),'coverage_audit_sha256':sha(a),'trial_stop_reason':d['stop_reason']}
report={'source_sha256':receipts[0]['source_sha256'],'mesh_model_sha256':receipts[0]['mesh_model_sha256'],'script_sha256':sha(Path(__file__)),'selected':chosen,'qualification':'research_only_unqualified','limitations':['conditional on trial and tree-auditor correctness and shared source readers','captured surface is a tessellation, not exact CAD','0.5 mm was a computational target, not an engineering acceptance tolerance','no region identity, global injectivity or physical calibration established']}
(OUT/'combined-surface-full-leaf-bounds.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
