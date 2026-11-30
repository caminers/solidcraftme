#!/usr/bin/env python3
"""Compare CUDA float64 and CPU component sums on retained research fields."""
import argparse
import importlib.util
import json
import math
import time
from pathlib import Path
import numpy as np
import torch

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / 'scripts/orthotropic-component-diagnostic.py'
spec = importlib.util.spec_from_file_location('diagnostic', SOURCE)
diagnostic = importlib.util.module_from_spec(spec)
spec.loader.exec_module(diagnostic)


def cuda_compare(coarse, fine, n):
    size = n * 2
    start = time.perf_counter()
    coarse = torch.as_tensor(np.asarray(coarse).reshape(n, n, n, 2, 2, 2, 6), device='cuda', dtype=torch.float64)
    fine = torch.as_tensor(np.asarray(fine).reshape(size, size, size, 2, 2, 2, 6), device='cuda', dtype=torch.float64)
    torch.cuda.synchronize()
    transfer_seconds = time.perf_counter() - start
    start = time.perf_counter()
    ind = torch.arange(size, device='cuda') // 2
    parity = (torch.arange(size, device='cuda') % 2).to(torch.float64)
    parent = coarse[ind[:, None, None], ind[None, :, None], ind[None, None, :]]
    g = (1 - 1 / math.sqrt(3)) / 2
    weights = []
    for q in (g, 1 - g):
        t = (parity + q) / 2
        weights.append(torch.stack(((1 - g - t) / (1 - 2 * g), (t - g) / (1 - 2 * g)), dim=1))
    difference = torch.zeros(6, device='cuda', dtype=torch.float64)
    reference = torch.zeros_like(difference)
    for a in range(2):
        for b in range(2):
            for c in range(2):
                interpolated = torch.einsum('zyxijkq,xi,yj,zk->zyxq', parent, weights[a], weights[b], weights[c])
                actual = fine[:, :, :, a, b, c, :]
                difference += ((interpolated - actual) ** 2).sum(dim=(0, 1, 2))
                reference += (actual ** 2).sum(dim=(0, 1, 2))
    torch.cuda.synchronize()
    seconds = time.perf_counter() - start
    return difference.cpu().numpy(), reference.cpu().numpy(), transfer_seconds, seconds


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    if args.output.exists():
        raise ValueError('DESTINATION_EXISTS')
    if not torch.cuda.is_available():
        raise RuntimeError('CUDA_UNAVAILABLE')
    prior = json.loads(diagnostic.PRIOR.read_bytes())
    if prior['script_sha256'] != diagnostic.sha(diagnostic.SOURCE):
        raise ValueError('PRIOR_SCRIPT_IDENTITY')
    fields = {}
    for n in (24, 48):
        fields[n], identity = diagnostic.prior_module.read(n)
        if prior['bundle_manifest_sha256'][str(n)] != identity:
            raise ValueError('BUNDLE_IDENTITY')
    results = {}
    for name in ('strain', 'stress'):
        start = time.perf_counter()
        cpu_d, cpu_r, _ = diagnostic.compare(fields[24][name], fields[48][name], 24)
        cpu_seconds = time.perf_counter() - start
        gpu_d, gpu_r, transfer_seconds, gpu_seconds = cuda_compare(fields[24][name], fields[48][name], 24)
        if not (np.allclose(cpu_d, gpu_d, rtol=1e-10, atol=1e-25) and np.allclose(cpu_r, gpu_r, rtol=1e-10, atol=1e-25)):
            raise ValueError('CUDA_CPU_MISMATCH')
        results[name] = {'cpu_difference_squared_sums': cpu_d.tolist(), 'cuda_difference_squared_sums': gpu_d.tolist(),
                         'cpu_reference_squared_sums': cpu_r.tolist(), 'cuda_reference_squared_sums': gpu_r.tolist(),
                         'cpu_compute_seconds': cpu_seconds, 'cuda_transfer_seconds': transfer_seconds,
                         'cuda_compute_seconds': gpu_seconds}
    report = {'status': 'passed', 'device': torch.cuda.get_device_name(0), 'torch_version': torch.__version__,
              'torch_cuda_version': torch.version.cuda, 'script_sha256': diagnostic.sha(Path(__file__)),
              'cpu_script_sha256': diagnostic.sha(SOURCE), 'prior_sha256': diagnostic.sha(diagnostic.PRIOR),
              'bundle_manifest_sha256': prior['bundle_manifest_sha256'], 'rtol': 1e-10, 'atol': 1e-25,
              'results': results, 'limitations': ['one run with uncontrolled system load and CUDA initialization effects',
              'CPU and CUDA use the same inputs and interpolation formulation', 'diagnostic only; solver remains CPU and unqualified']}
    with args.output.open('x') as out:
        json.dump(report, out, indent=2, allow_nan=False)
        out.write('\n')
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
