#!/usr/bin/env python3
"""Combine all four exact faceted-volume shards; refuse incomplete sets."""
import hashlib,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
CASE=OUT/'native-six-relaxed-load-count-2x-case.json';SCRIPT=ROOT/'scripts/check-projected-volume-surrogate.py'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
paths=[OUT/f'relaxed-load-count-volume-shard-{i}.json' for i in range(4)]
records=[json.loads(p.read_bytes()) for p in paths];case=json.loads(CASE.read_bytes());n=len(case['mesh']['cells'])
for i,r in enumerate(records):
    if r['shard_index']!=i or r['shard_count']!=4 or r['whole_mesh_evaluated'] or r['candidate_case_sha256']!=sha(CASE) or r['script_sha256']!=sha(SCRIPT):raise ValueError('shard identity mismatch')
    if r['evaluated_cells']!=len(range(i,n,4)) or r['shared_quad_diagonal_mismatches']!=0 or r['baseline'] is not None or r['predicate_crosscheck']['mismatches']!=0:raise ValueError('shard scope mismatch')
keys=['cell_aabb_pairs','tetra_pairs_tested','positive_volume_cross_element_overlaps','positive_volume_within_element_overlaps','negative_oriented_evaluated_tetrahedra','zero_volume_evaluated_tetrahedra']
counts={k:sum(r['candidate'][k] for r in records) for k in keys}
examples=[dict(shard=r['shard_index'],**x) for r in records for x in r['candidate']['examples']][:20]
passed=not any(counts[k] for k in ('positive_volume_cross_element_overlaps','positive_volume_within_element_overlaps','negative_oriented_evaluated_tetrahedra','zero_volume_evaluated_tetrahedra'))
report={'case_sha256':sha(CASE),'script_sha256':sha(Path(__file__)),'worker_script_sha256':sha(SCRIPT),
        'shard_sha256':[sha(p) for p in paths],'shard_indices':[r['shard_index'] for r in records],
        'evaluated_cells':sum(r['evaluated_cells'] for r in records),'total_cells':n,'shared_quad_diagonal_mismatches':0,
        'counts':counts,'first_examples':examples,'all_shards_completed':True,'faceted_surrogate_passed':passed,
        'qualification':'research_only_unqualified','limitations':['faceted tetrahedral surrogate, not true trilinear Hex8 geometry',
        'positive-volume test excludes contact and near contact','exact calculations use parsed binary64 coordinates',
        'no exact CAD or physical material qualification']}
if report['evaluated_cells']!=n:raise ValueError('incomplete cell coverage')
(OUT/'relaxed-load-count-partitioned-volume-surrogate.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
