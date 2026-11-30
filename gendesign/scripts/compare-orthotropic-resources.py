#!/usr/bin/env python3
"""Repeat the existing synthetic Tet4 solver fixture and record process resources."""
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import statistics
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
RUST = Path(os.environ['GENDESIGN_ORTHO_RUST']).resolve()
MFEM = Path(os.environ['GENDESIGN_ORTHO_MFEM']).resolve()
FIXTURE = ROOT / 'outputs/stage2-benchmarks/tetra-isotropic-result.json'

def sha(path): return hashlib.sha256(path.read_bytes()).hexdigest()
def line(values): return ' '.join(format(v, '.17g') if isinstance(v, float) else str(v) for v in values)

def main():
    case = json.loads(FIXTURE.read_bytes())['case']
    mesh, constraints, forces = case['mesh'], case['constraints'], case['forces']
    lines = [f"{len(mesh['nodes_m'])} {len(mesh['cells'])} {len(constraints)} {len(forces)}"]
    lines += [line(n) for n in mesh['nodes_m']]
    lines += [line(c) for c in mesh['cells']]
    lines += [line([c['node'], c['axis'], c['displacement_m']]) for c in constraints]
    lines += [line([f['node'], *f['force_n']]) for f in forces]
    with tempfile.TemporaryDirectory(prefix='orthotropic-resources-') as td:
        temp = Path(td); inp = temp / 'mfem.in'; inp.write_text('\n'.join(lines)+'\n')
        records = []
        for i in range(5):
            results = {}
            for name, exe, args in [('rust', RUST, [FIXTURE, temp/'rust.json']), ('mfem', MFEM, [inp, temp/'mfem.txt'])]:
                timing = temp / f'{name}-{i}.time'
                proc = subprocess.run(['/usr/bin/time', '-f', '%e %M %x', '-o', str(timing), str(exe), *map(str,args)], capture_output=True, text=True, check=True)
                elapsed, rss, status = timing.read_text().split()
                if status != '0': raise ValueError('process failed')
                results[name] = {'elapsed_seconds':float(elapsed), 'peak_rss_kib':int(rss)}
                if name == 'rust': rust = json.loads((temp/'rust.json').read_bytes())['solution']
                else: mfem = json.loads(proc.stdout); vector = [float(x) for x in (temp/'mfem.txt').read_text().split()]
            rvec = [x for node in rust['displacement_m'] for x in node]
            if len(vector) != len(rvec) or not vector: raise ValueError('vector mismatch')
            refnorm = math.sqrt(sum(x*x for x in vector))
            if refnorm <= 1e-12 or abs(mfem['applied_work_j']) <= 1e-12: raise ValueError('reference scale too small')
            results.update({'displacement_relative_l2':math.sqrt(sum((x-y)**2 for x,y in zip(rvec,vector)))/refnorm,
                            'work_relative_error':abs(rust['applied_work_j']-mfem['applied_work_j'])/abs(mfem['applied_work_j']),
                            'rust_relative_residual':rust['relative_residual'], 'mfem_relative_residual':mfem['free_relative_residual']})
            records.append(results)
        passed = all(r['displacement_relative_l2'] <= 1e-6 and r['work_relative_error'] <= 1e-6 and r['rust_relative_residual'] <= 1e-8 and r['mfem_relative_residual'] <= 1e-8 for r in records)
        summary = {name:{'median_elapsed_seconds':statistics.median(r[name]['elapsed_seconds'] for r in records), 'median_peak_rss_kib':statistics.median(r[name]['peak_rss_kib'] for r in records)} for name in ['rust','mfem']}
        report = {'fixture':'synthetic rotated orthotropic Tet4, unqualified geometry', 'repetitions':5, 'order':'rust then mfem per repetition', 'nodes':len(mesh['nodes_m']), 'cells':len(mesh['cells']), 'runs':records, 'summary':summary,
                  'fixture_sha256':sha(FIXTURE), 'mfem_input_sha256':sha(inp), 'rust_executable_sha256':sha(RUST), 'mfem_executable_sha256':sha(MFEM),
                  'rust_source_sha256':sha(ROOT/'crates/analysis/examples/orthotropic_reference.rs'), 'mfem_source_sha256':sha(ROOT/'benchmarks/mfem_orthotropic_reference.cpp'), 'script_sha256':sha(Path(__file__)),
                  'platform':platform.platform(), 'passed':passed, 'limitations':['different output formats and parsing costs','GNU time wall resolution 0.01 seconds','fixed order and uncontrolled system load','synthetic single mesh, no packaging, cancellation, CAD or physical qualification']}
        (ROOT/'outputs/stage2-benchmarks/orthotropic-resource-comparison.json').write_text(json.dumps(report,indent=2)+'\n')
        print(json.dumps(report,indent=2))
        if not passed: raise SystemExit(1)

if __name__ == '__main__': main()
