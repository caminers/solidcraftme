#!/usr/bin/env python3
"""Compare exported Hex8 energy and fields with independent affine tensors."""
import hashlib
import json
import math
import subprocess
import tempfile
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[1]
WORKER = Path("/tmp/gendesign-stage2-fresh-20261026/release/examples/experimental_multicase_direct")
sha = lambda b: hashlib.sha256(b).hexdigest()
angle = math.pi / 6
rotation = np.array([[math.cos(angle), -math.sin(angle), 0],
                     [math.sin(angle), math.cos(angle), 0], [0, 0, 1]])
nodes = [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.],
         [0., 0., 1.], [1., 0., 1.], [1., 1., 1.], [0., 1., 1.]]
material = {"young_moduli_pa": [10e9, 5e9, 3e9], "shear_moduli_pa": [2e9, 1.2e9, 1.5e9],
            "poisson_ratios": [0.2, 0.15, 0.1], "material_to_part": rotation.tolist()}
strains = [[0.0001, -0.0002, 0.00005, 0.0003, 0.0001, -0.0001],
           [-0.00015, 0.00012, 0.00008, -0.0002, 0.00017, 0.00009]]


def tensor(v):
    return np.array([[v[0], v[3]/2, v[5]/2], [v[3]/2, v[1], v[4]/2],
                     [v[5]/2, v[4]/2, v[2]]])


def reference(v):
    local = rotation.T @ tensor(v) @ rotation
    e1, e2, e3 = material["young_moduli_pa"]
    n12, n23, n31 = material["poisson_ratios"]
    compliance = np.array([[1/e1, -n12/e1, -n31/e3],
                           [-n12/e1, 1/e2, -n23/e2],
                           [-n31/e3, -n23/e2, 1/e3]])
    normal = np.linalg.solve(compliance, np.diag(local))
    g12, g23, g31 = material["shear_moduli_pa"]
    stress = np.diag(normal)
    for a, b, modulus in [(0, 1, g12), (1, 2, g23), (2, 0, g31)]:
        stress[a, b] = stress[b, a] = 2 * modulus * local[a, b]
    part = rotation @ stress @ rotation.T
    return np.array([part[0, 0], part[1, 1], part[2, 2], part[0, 1], part[1, 2], part[2, 0]])


cases = []
for i, v in enumerate(strains):
    constraints = [{"node": n, "axis": a, "displacement_m": float((tensor(v) @ p)[a])}
                   for n, p in enumerate(nodes) for a in range(3)]
    cases.append({"name": f"affine-{i}", "constraints": constraints, "forces": [] if i == 0 else [{"node":1,"force_n":[50.,-30.,20.]}]})
request = {"schema_version": 1, "revision_id": "synthetic-affine-field-check",
           "source_surface_sha256": "1"*64, "process_sha256": "2"*64,
           "experimental_unqualified": True,
           "study": {"schema_version": 1, "mesh": {"nodes_m": nodes, "cells": [[0,1,2,3,4,5,6,7]]},
                     "material": material, "cases": cases}}
raw = json.dumps(request, separators=(",", ":"), allow_nan=False).encode()
reports = []
with tempfile.TemporaryDirectory(prefix="gendesign-field-check-") as td:
    temp = Path(td)
    inp, dest = temp / "input.json", temp / "results"
    inp.write_bytes(raw)
    subprocess.run([str(WORKER), str(inp), str(dest)], check=True, capture_output=True, text=True, timeout=30)
    subprocess.run([str(Path("/tmp/gendesign-stage2-fresh-20261026/release/examples/verify_multicase")), str(dest), str(inp), sha(raw)], check=True, capture_output=True, text=True, timeout=30)
    top = json.loads((dest / "manifest.json").read_bytes())
    assert top["input_sha256"] == sha(raw)
    for i, case in enumerate(cases):
        entry = top["cases"][i]
        child_dir = dest / entry["directory"]
        child_raw = (child_dir / "manifest.json").read_bytes()
        assert entry["name"] == case["name"] and entry["manifest_sha256"] == sha(child_raw)
        child = json.loads(child_raw)
        errors = {}
        for quantity, expected in [("strain", np.array(strains[i])), ("stress", reference(strains[i]))]:
            pointer = child["chunked_fields"][quantity]
            manifest_raw = (child_dir / pointer["file"]).read_bytes()
            assert sha(manifest_raw) == pointer["sha256"]
            manifest = json.loads(manifest_raw)
            assert manifest["case_id"] == case["name"] and manifest["record_count"] == 8
            assert manifest["quantity"] == quantity and manifest["location"] == "integration_point"
            records = []
            for j, chunk in enumerate(manifest["chunks"]):
                data = (child_dir / f"{quantity}-{j:06}.bin").read_bytes()
                assert len(data) == chunk["bytes"] and sha(data) == chunk["sha256"]
                assert chunk["start_record"] == len(records)
                records.extend(np.frombuffer(data, dtype="<f8").reshape(-1, 6))
            actual = np.asarray(records)
            assert actual.shape == (8, 6) and np.isfinite(actual).all() and np.linalg.norm(expected) > 0
            errors[quantity] = float(np.linalg.norm(actual - expected) / (math.sqrt(8) * np.linalg.norm(expected)))
        summary_raw = (child_dir / "summary.json").read_bytes()
        assert sha(summary_raw) == child["summary_sha256"]
        summary = json.loads(summary_raw)
        stress = reference(strains[i]); strain = np.array(strains[i])
        expected_energy = 0.5 * float(np.dot(stress, strain))
        displacements = np.array([tensor(strains[i]) @ p for p in nodes])
        force_work = sum(float(np.dot(f["force_n"], displacements[f["node"]])) for f in case["forces"])
        reaction_manifest_raw = (child_dir / child["chunked_fields"]["reaction"]["file"]).read_bytes()
        assert sha(reaction_manifest_raw) == child["chunked_fields"]["reaction"]["sha256"]
        reaction_manifest = json.loads(reaction_manifest_raw); reactions = []
        for j, chunk in enumerate(reaction_manifest["chunks"]):
            data = (child_dir / f"reaction-{j:06}.bin").read_bytes()
            assert len(data) == chunk["bytes"] and sha(data) == chunk["sha256"]
            reactions.extend(np.frombuffer(data, dtype="<f8").reshape(-1, 3))
        assert len(reactions) == len(nodes)
        support_work = float(np.sum(np.asarray(reactions) * displacements))
        scale = 2 * abs(expected_energy)
        assert scale > 1e-12
        energy_errors = {"energy": abs(summary["strain_energy_j"]-expected_energy)/scale,
                         "force_work": abs(summary["applied_work_j"]-force_work)/scale,
                         "support_work": abs(summary["constraint_work_j"]-support_work)/scale,
                         "balance_residual": abs(summary["energy_balance_error_j"])/scale,
                         "expected_support_work": abs(support_work-(2*expected_energy-force_work))/scale}
        reports.append({"case": case["name"], "strain_relative_l2": errors["strain"],
                        "stress_relative_l2": errors["stress"], "energy_errors_scaled_by_twice_energy": energy_errors,
                        "expected_energy_j": expected_energy, "force_dot_displacement_j": force_work,
                        "support_dot_displacement_j": support_work,
                        "passed": all(e <= 1e-6 for e in list(errors.values()) + list(energy_errors.values()))})
receipt = {"fixture": "two_rotated_orthotropic_affine_hex8_energy", "input_sha256": sha(raw),
           "worker_sha256": sha(WORKER.read_bytes()), "artifact_verifier_sha256": sha((Path("/tmp/gendesign-stage2-fresh-20261026/release/examples/verify_multicase")).read_bytes()), "script_sha256": sha(Path(__file__).read_bytes()),
           "numpy_version": np.__version__, "threshold_relative_l2": 1e-6, "cases": reports,
           "passed": all(r["passed"] for r in reports), "qualification": "research_only_unqualified",
           "limitations": ["one synthetic affine element", "prescribed displacements, not a load-driven solve",
                           "no geometry mapping, mesh convergence or material calibration"]}
out = ROOT / "outputs/stage2-benchmarks/affine-work-consistency-20261027.json"
out.write_text(json.dumps(receipt, indent=2) + "\n")
print(json.dumps(receipt, indent=2))
if not receipt["passed"]:
    raise SystemExit(1)
