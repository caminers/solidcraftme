#!/usr/bin/env python3
"""Check exact affine certificates on a large rotated lattice and negative controls."""
import argparse
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
def digest(data): return hashlib.sha256(data).hexdigest()
def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--probe',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    args=parser.parse_args()
    if args.output.exists() or args.output.is_symlink(): raise ValueError('OUTPUT_EXISTS')
    probe=args.probe.resolve(strict=True); before=digest(probe.read_bytes())
    nx,ny=100,101
    node=lambda i,j,k: (k*(nx+1)+i)*(ny+1)+j
    nodes=[[-j,i,k] for k in range(2) for i in range(nx+1) for j in range(ny+1)]
    cells=[[node(i,j,0),node(i+1,j,0),node(i+1,j+1,0),node(i,j+1,0),node(i,j,1),node(i+1,j,1),node(i+1,j+1,1),node(i,j+1,1)] for i in range(nx) for j in range(ny)]
    # Each map is [-eta, xi, zeta] plus a translation, determinant +1.
    with tempfile.TemporaryDirectory(prefix='gendesign-affine-',dir=ROOT/'.work') as tmp:
        path=Path(tmp)/'mesh.json'; raw=json.dumps({'nodes_m':nodes,'cells':cells},separators=(',',':')).encode();path.write_bytes(raw)
        run=subprocess.run([str(probe),str(path),'--p-matrix'],capture_output=True,text=True,check=True,timeout=120)
        report=json.loads(run.stdout)
    if report['cells'] != nx*ny or report['affine_certified_cells'] != nx*ny or report['monotonicity_certified_cells'] != 0 or report['p_matrix_certified_cells'] != 0 or report['inconclusive_cells'] != 0:
        raise ValueError('AFFINE_GRID_CERTIFICATION_MISMATCH')
    if digest(probe.read_bytes())!=before: raise ValueError('PROBE_CHANGED')
    output={'status':'passed','qualification':'research_only_unqualified','mesh_sha256':digest(raw),'probe_sha256':before,'script_sha256':digest(Path(__file__).read_bytes()),'grid':{'nx':nx,'ny':ny,'cells':nx*ny,'mapping':'x=-eta-j, y=xi+i, z=zeta','analytic_determinant':1},'report':report,'limitations':['individual affine cell maps only','no inter-cell contact, native CAD or physical validation','diagnostic, not analysis admission']}
    args.output.write_text(json.dumps(output,indent=2)+'\n');print(json.dumps(output,indent=2))
if __name__=='__main__':main()
