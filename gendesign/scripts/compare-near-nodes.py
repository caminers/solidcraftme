#!/usr/bin/env python3
"""Compare tolerance-specific Rust proximity detection with SciPy cKDTree."""
import hashlib,json,subprocess
from pathlib import Path
import numpy as np
import scipy
from scipy.spatial import cKDTree
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';CASE=OUT/'native-six-relaxed-load-count-2x-case.json';BIN=ROOT/'target/release/examples/near_nodes_probe'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
case=json.loads(CASE.read_bytes());points=np.asarray(case['mesh']['nodes_m']);tolerance=1e-9
reference=cKDTree(points).query_pairs(tolerance,output_type='ndarray')
report=json.loads(subprocess.run([str(BIN),str(CASE),str(tolerance)],check=True,capture_output=True,text=True,timeout=120).stdout)
if report['exact_pairs']+report['nonzero_pairs_within_tolerance']!=len(reference):raise ValueError('pair count mismatch')
# Candidate currently has no pairs; nonempty synthetic pairs are covered by Rust exhaustive tests.
result={'case_sha256':sha(CASE),'rust_executable_sha256':sha(BIN),'rust_source_sha256':sha(ROOT/'crates/analysis/src/near_nodes.rs'),'script_sha256':sha(Path(__file__)),
        'scipy_version':scipy.__version__,'tolerance_m':tolerance,'scipy_pair_count':len(reference),'rust_report':report,'count_matches':True,
        'qualification':'research_only_unqualified','limitations':['floating comparisons at threshold are not exact','tolerance is diagnostic only',
        'not a check for hanging interfaces, element intersections, CAD or material fidelity']}
(OUT/'relaxed-load-count-near-nodes.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
