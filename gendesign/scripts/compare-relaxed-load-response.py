#!/usr/bin/env python3
"""Independent discrete solver check and response sensitivity for blend candidate."""
import hashlib,json,math,resource,subprocess,tempfile,time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
BASE=OUT/'native-six-projected-blend-2x-half-case.json';CANDIDATE=OUT/'native-six-relaxed-load-count-2x-case.json'
PROBE=OUT/'relaxed-load-count-probe.json';PRIOR=OUT/'blend-projection-response.json';NESTED=OUT/'nested3-bracket-mfem-comparison.json'
TRANSFER=OUT/'relaxed-load-count-independent-transfer.json';BOUNDARY=OUT/'relaxed-load-count-boundary-intersections.json';VOLUME=OUT/'relaxed-load-count-volume-surrogate.json'
RUST=ROOT/'target/release/examples/hex_block_probe';MFEM=Path('/tmp/stage2-mfem-equilibrium');LIMIT=2*1024**3
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
norm=lambda v:math.sqrt(sum(x*x for x in v))
def limit():resource.setrlimit(resource.RLIMIT_AS,(LIMIT,LIMIT))
def main():
    probe=json.loads(PROBE.read_bytes());prior=json.loads(PRIOR.read_bytes());nested=json.loads(NESTED.read_bytes())
    if not probe['jacobian_trial_pass'] or probe['candidate_case_sha256']!=sha(CANDIDATE) or probe['base_case_sha256']!=sha(BASE) or prior['candidate_sha256']!=sha(BASE):raise ValueError('case identity or quality')
    transfer=json.loads(TRANSFER.read_bytes());boundary=json.loads(BOUNDARY.read_bytes());volume=json.loads(VOLUME.read_bytes())
    if transfer['case_sha256']!=sha(CANDIDATE) or not transfer['passed'] or boundary['candidate_case_sha256']!=sha(CANDIDATE) or volume['candidate_case_sha256']!=sha(CANDIDATE):raise ValueError('evidence identity')
    if boundary['candidate']['shared_beyond_contact'] or boundary['candidate']['nonshared_intersections'] or volume['candidate']['positive_volume_cross_element_overlaps'] or volume['candidate']['positive_volume_within_element_overlaps']:raise ValueError('local surrogate intersections')
    original=json.loads(BASE.read_bytes());case=json.loads(CANDIDATE.read_bytes());point=nested['selected_node']
    if any(original[k]!=case[k] for k in ('material','constraints')) or original['mesh']['cells']!=case['mesh']['cells']:raise ValueError('boundary or connectivity changed')
    bound={x['node'] for x in case['constraints']}|{point}
    if any(original['mesh']['nodes_m'][n]!=case['mesh']['nodes_m'][n] for n in bound):raise ValueError('boundary or comparison node moved')
    with tempfile.TemporaryDirectory(prefix='gendesign-blend-response-') as td:
        temp=Path(td);rout=temp/'rust.json';mi=temp/'mfem.in';mu=temp/'mfem-u.txt'
        subprocess.run(['python3',str(ROOT/'scripts/prepare-mfem-hex.py'),str(CANDIDATE),str(mi)],check=True)
        start=time.perf_counter();subprocess.run([str(RUST),str(CANDIDATE),str(rout)],check=True,capture_output=True,text=True,timeout=360,preexec_fn=limit);rust_seconds=time.perf_counter()-start
        start=time.perf_counter();run=subprocess.run([str(MFEM),str(mi),str(mu)],check=True,capture_output=True,text=True,timeout=360,preexec_fn=limit);mfem_seconds=time.perf_counter()-start
        rust=json.loads(rout.read_bytes());mfem=json.loads(run.stdout);u=[x for p in rust['displacement_m'] for x in p];v=[float(x) for x in mu.read_text().split()]
        if len(u)!=3*len(case['mesh']['nodes_m']) or len(v)!=len(u) or min(norm(v),abs(mfem['applied_work_j']),mfem['force_scale_n'],mfem['moment_scale_nm'],abs(prior['applied_work_j']),abs(prior['selected_displacement_y_m']))<=1e-12:raise ValueError('invalid reference scale')
        metrics={'displacement_relative_l2':norm([a-b for a,b in zip(u,v)])/norm(v),
                 'work_relative_error':abs(rust['applied_work_j']-mfem['applied_work_j'])/abs(mfem['applied_work_j']),
                 'rust_residual':rust['free_relative_residual'],'mfem_residual':mfem['original_free_relative_residual'],
                 'rust_force_imbalance_relative':norm(rust['force_imbalance_n'])/mfem['force_scale_n'],
                 'rust_moment_imbalance_relative':norm(rust['moment_imbalance_nm'])/mfem['moment_scale_nm'],
                 'mfem_force_imbalance_relative':norm(mfem['force_imbalance_n'])/mfem['force_scale_n'],
                 'mfem_moment_imbalance_relative':norm(mfem['moment_imbalance_nm'])/mfem['moment_scale_nm']}
        passed=all(metrics[k]<=1e-6 for k in ('displacement_relative_l2','work_relative_error','rust_force_imbalance_relative','rust_moment_imbalance_relative','mfem_force_imbalance_relative','mfem_moment_imbalance_relative')) and all(metrics[k]<=1e-8 for k in ('rust_residual','mfem_residual'))
        report={'candidate_sha256':sha(CANDIDATE),'baseline_sha256':sha(BASE),'projection_receipt_sha256':sha(PROBE),'baseline_response_sha256':sha(PRIOR),'independent_transfer_sha256':sha(TRANSFER),'boundary_check_sha256':sha(BOUNDARY),'volume_check_sha256':sha(VOLUME),
                'rust_executable_sha256':sha(RUST),'mfem_executable_sha256':sha(MFEM),'mfem_input_sha256':sha(mi),'rust_output_sha256':sha(rout),'mfem_displacement_sha256':sha(mu),
                'script_sha256':sha(Path(__file__)),'support_and_comparison_coordinates_unchanged':True,'nodal_loads_recomputed':True,'connectivity_unchanged':True,
                'applied_work_j':mfem['applied_work_j'],'selected_node':point,'selected_displacement_y_m':v[3*point+1],
                'work_relative_change_from_baseline':abs(mfem['applied_work_j']-prior['applied_work_j'])/abs(prior['applied_work_j']),
                'selected_displacement_relative_change_from_baseline':abs(v[3*point+1]-prior['selected_displacement_y_m'])/abs(prior['selected_displacement_y_m']),
                'rust_elapsed_seconds':rust_seconds,'mfem_elapsed_seconds':mfem_seconds,'address_space_limit_bytes':LIMIT,
                'metrics':metrics,'passed':passed,'qualification':'research_only_unqualified',
                'limitations':['same mesh and forces in discrete solvers; no independent geometry check','synthetic material with no physical calibration',
                               'response change combines geometric and nodal-load changes', 'one geometry perturbation is not a mesh-refinement or CAD acceptance study']}
        (OUT/'relaxed-load-count-response.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
        if not passed:raise SystemExit(1)
if __name__=='__main__':main()
