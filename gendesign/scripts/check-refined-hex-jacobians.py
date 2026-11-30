#!/usr/bin/env python3
"""Floating-point Jacobian and Bernstein diagnostics on refined Hex8 cases."""
import hashlib
import importlib.util
import itertools
import json
import math
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT/"outputs/stage2-benchmarks"
CASES = [OUT/"native-six-nested2-uniform-case.json", OUT/"native-six-nested3-uniform-case.json"]
SIGNS = np.array([[-1,-1,-1],[1,-1,-1],[1,1,-1],[-1,1,-1],[-1,-1,1],[1,-1,1],[1,1,1],[-1,1,1]],dtype=float)
TRANSFORM = np.array([[1.,0.,0.],[-.5,2.,-.5],[0.,0.,1.]])
SCALAR = ROOT/"scripts/inspect-hex-jacobians.py"
spec = importlib.util.spec_from_file_location("scalar_jacobian",SCALAR)
scalar = importlib.util.module_from_spec(spec)
spec.loader.exec_module(scalar)
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()


def jacobians(points, location):
    r,s,t = location
    a,b,c = SIGNS.T
    grad = np.stack((a*(1+b*s)*(1+c*t)/8, b*(1+a*r)*(1+c*t)/8, c*(1+a*r)*(1+b*s)/8),axis=1)
    matrix = np.einsum("npi,pj->nij",points-points[:,:1,:],grad)
    col0,col1,col2 = matrix[:,:,0],matrix[:,:,1],matrix[:,:,2]
    det = np.einsum("ni,ni->n",col0,np.cross(col1,col2))
    scale = np.linalg.norm(col0,axis=1)*np.linalg.norm(col1,axis=1)*np.linalg.norm(col2,axis=1)
    if not np.isfinite(det).all() or not np.isfinite(scale).all() or np.any(scale<=0):
        raise ValueError("degenerate Jacobian")
    return det, det/scale


def bernstein(values):
    tmp = np.einsum("ai,nijk->najk",TRANSFORM,values)
    tmp = np.einsum("bj,najk->nabk",TRANSFORM,tmp)
    return np.einsum("ck,nabk->nabc",TRANSFORM,tmp)


def inspect(path):
    case = json.loads(path.read_bytes())
    nodes = np.asarray(case["mesh"]["nodes_m"],dtype=float)*1000
    cells = np.asarray(case["mesh"]["cells"],dtype=np.int64)
    if nodes.ndim != 2 or nodes.shape[1] != 3 or not np.isfinite(nodes).all() or cells.ndim != 2 or cells.shape[1] != 8 or np.any(cells<0) or np.any(cells>=len(nodes)):
        raise ValueError("invalid mesh")
    g = 1/math.sqrt(3)
    locations = {"corners":list(itertools.product((-1.,1.),repeat=3)),
                 "gauss":list(itertools.product((-g,g),repeat=3)),"center":[(0.,0.,0.)]}
    selected = np.unique(np.linspace(0,len(cells)-1,min(100,len(cells)),dtype=int))
    max_det_error = max_scaled_error = 0.
    for index in selected:
        points = nodes[cells[index]]
        for location in itertools.chain.from_iterable(locations.values()):
            vector_det, vector_scaled = jacobians(points[None,:,:],location)
            scalar_det, scalar_scaled = scalar.jacobian(points.tolist(),location)
            max_det_error = max(max_det_error,abs(vector_det[0]-scalar_det)/max(abs(scalar_det),1e-30))
            max_scaled_error = max(max_scaled_error,abs(vector_scaled[0]-scalar_scaled)/max(abs(scalar_scaled),1e-30))
    if max_det_error > 1e-9 or max_scaled_error > 1e-9:
        raise ValueError("scalar/vector Jacobian discrepancy")
    summaries = {name:{"min_det_mm3":float("inf"),"min_normalized":float("inf"),"nonpositive_elements":0,"below_0_3_elements":0} for name in locations}
    min_coefficient = float("inf")
    nonpositive_coefficients = 0
    for start in range(0,len(cells),4096):
        pts = nodes[cells[start:start+4096]]
        for name, samples in locations.items():
            pairs = [jacobians(pts,at) for at in samples]
            det = np.stack([p[0] for p in pairs],axis=1)
            scaled = np.stack([p[1] for p in pairs],axis=1)
            entry = summaries[name]
            entry["min_det_mm3"] = min(entry["min_det_mm3"],float(det.min()))
            entry["min_normalized"] = min(entry["min_normalized"],float(scaled.min()))
            entry["nonpositive_elements"] += int(np.any(det<=0,axis=1).sum())
            entry["below_0_3_elements"] += int(np.any(scaled<.3,axis=1).sum())
        grid = np.empty((len(pts),3,3,3))
        for i,j,k in itertools.product(range(3),repeat=3):
            grid[:,i,j,k] = jacobians(pts,(-1.+i,-1.+j,-1.+k))[0]
        coeff = bernstein(grid)
        min_coefficient = min(min_coefficient,float(coeff.min()))
        nonpositive_coefficients += int(np.any(coeff<=0,axis=(1,2,3)).sum())
    return {"case_sha256":sha(path),"nodes":len(nodes),"elements":len(cells),"samples":summaries,
            "minimum_bernstein_coefficient_mm3":min_coefficient,"elements_with_nonpositive_coefficient":nonpositive_coefficients,
            "scalar_crosscheck_cells":len(selected),"scalar_max_relative_det_difference":max_det_error,
            "scalar_max_relative_normalized_difference":max_scaled_error}


def main():
    records = [inspect(p) for p in CASES]
    report = {"cases":records,"script_sha256":sha(Path(__file__)),"scalar_script_sha256":sha(SCALAR),"numpy_version":np.__version__,
              "qualification":"research_diagnostic_only",
              "limitations":["floating-point coefficients are not rigorous interval bounds",
                             "sampled normalized Jacobians do not establish all element quality",
                             "no full mesh nonintersection or CAD fidelity assessment"]}
    (OUT/"refined-hex-jacobians.json").write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps(report,indent=2))


if __name__ == "__main__":
    main()
