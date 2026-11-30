#!/usr/bin/env python3
"""Test inherited launcher limits and an in-process supervised lifecycle on Linux."""
import hashlib
import json
import os
import resource
import subprocess
import tempfile
from pathlib import Path

root = Path(__file__).resolve().parents[1]
target = Path('/tmp/gendesign-stage2-fresh-20261026/debug')
launcher = target / 'gendesign-research-launcher'
worker = target / 'gendesign-research-worker'
service = target / 'examples/research_tight_capture_multicase'
host = root / '.work/solidcraft/target/ci/examples/experimental_capture'
case = root / 'outputs/stage2-benchmarks/native-six-conservative-case.json'
key = 'GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES'
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
with tempfile.TemporaryDirectory(prefix='gendesign-launcher-test-') as tmp:
    tmp = Path(tmp)
    probe = tmp / 'noncooperative-worker'
    probe.write_text('#!/usr/bin/python3\nimport json,os,resource\na,b=resource.getrlimit(resource.RLIMIT_AS)\ntry:\n resource.setrlimit(resource.RLIMIT_AS,(256*1024**2,256*1024**2)); raised=True\nexcept (ValueError,PermissionError): raised=False\ntry:\n x=bytearray(256*1024**2); allocated=True\nexcept MemoryError: allocated=False\nprint(json.dumps({"soft":a,"hard":b,"raised":raised,"allocated":allocated,"variable_present": "GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES" in os.environ}))\n')
    probe.chmod(0o700)
    env = os.environ.copy()
    env[key] = str(128 * 1024**2)
    def invoke(env, preexec_fn=None):
        return subprocess.run([str(launcher), str(probe), 'input', 'output'], env=env, preexec_fn=preexec_fn, capture_output=True, text=True, timeout=30)
    result = json.loads(invoke(env).stdout)
    assert result == {'soft': 128*1024**2, 'hard': 128*1024**2, 'raised': False, 'allocated': False, 'variable_present': False}, result
    def lower():
        resource.setrlimit(resource.RLIMIT_AS, (96*1024**2, 96*1024**2))
    result_lower = json.loads(invoke(env, lower).stdout)
    assert result_lower['soft'] == result_lower['hard'] == 96*1024**2 and not result_lower['raised'] and not result_lower['allocated']
    for invalid in (None, 'invalid', '0', str(65*1024**3)):
        bad = env.copy()
        if invalid is None: bad.pop(key)
        else: bad[key] = invalid
        r = invoke(bad)
        assert r.returncode and ('RESEARCH_MEMORY_LIMIT_REQUIRED' if invalid is None else 'RESEARCH_MEMORY_LIMIT_INVALID') in r.stderr
    r = subprocess.run([str(launcher), 'relative', 'input', 'output'], env=env, capture_output=True, text=True)
    assert r.returncode and 'RESEARCH_LAUNCHER_ARGUMENTS_INVALID' in r.stderr
    capture = tmp / 'capture'
    host_result = json.loads(subprocess.run([str(host), str(capture)], check=True, capture_output=True, text=True, timeout=90).stdout)
    env[key] = str(1024**3)
    env['GENDESIGN_RESEARCH_LAUNCHER'] = str(launcher)
    result = json.loads(subprocess.run([str(service), str(capture / 'request.json'), str(case), str(worker)], env=env, check=True, capture_output=True, text=True, timeout=300).stdout)
    assert result['supervised_publication'] and result['export_verified'] and result['field_ids_and_counts_verified'] and result['qualification'] == 'research_only_unqualified'
    report = {'launcher_sha256':sha(launcher), 'launcher_source_sha256':sha(root/'crates/analysis/src/bin/gendesign-research-launcher.rs'), 'supervisor_source_sha256':sha(root/'crates/service/src/research_jobs.rs'), 'worker_sha256':sha(worker), 'service_sha256':sha(service), 'script_sha256':sha(Path(__file__)), 'noncooperative_worker_hard_limit_bytes':128*1024**2, 'stricter_inherited_limit_bytes':96*1024**2, 'hard_limit_raise_and_allocation_refused':True, 'missing_invalid_limit_and_relative_executable_refused':True, 'host_capture':host_result, 'supervised_result':result, 'qualification':'research_only_unqualified', 'limitations':['optional trusted Linux launcher, not a sandbox against malicious processes or privileged executables','per-process virtual address-space hard limit, not aggregate RSS, CPU or disk control','supervisor and host remain outside this limit','in-process service exercise, no socket or desktop lifecycle','capture and material remain unqualified']}
    (root/'outputs/stage2-benchmarks/research-launcher-lifecycle.json').write_text(json.dumps(report,indent=2)+'\n')
    print(json.dumps(report,indent=2))
