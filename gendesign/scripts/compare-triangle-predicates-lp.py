#!/usr/bin/env python3
"""Compare exact triangle predicates against independent barycentric LPs."""
import hashlib
import importlib.util
import json
import random
from pathlib import Path

import numpy as np
import scipy
from scipy.optimize import linprog

ROOT = Path(__file__).resolve().parents[1]
NONSHARED = ROOT / "scripts/check-nonshared-exact.py"
SHARED = ROOT / "scripts/check-all-shared-exact.py"
spec = importlib.util.spec_from_file_location("nonshared", NONSHARED)
predicate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(predicate)
SEED = 20261026
PER_GROUP = 600


def nondegenerate(points):
    a, b, c = points
    v, w = [b[i]-a[i] for i in range(3)], [c[i]-a[i] for i in range(3)]
    return any(predicate.cross(v, w))


def barycentric_lp(points, ta, tb, shared):
    a, b = np.array([points[i] for i in ta], dtype=float), np.array([points[i] for i in tb], dtype=float)
    eq = np.zeros((5, 6))
    eq[:3, :3] = a.T
    eq[:3, 3:] = -b.T
    eq[3, :3] = 1
    eq[4, 3:] = 1
    objective = np.zeros(6)
    if shared:
        objective[:3] = [-float(i not in shared) for i in ta]
        objective[3:] = [-float(i not in shared) for i in tb]
    result = linprog(objective, A_eq=eq, b_eq=[0,0,0,1,1], bounds=(0, None), method="highs")
    if result.status == 2:
        return False, "infeasible"
    if result.status != 0:
        raise RuntimeError(f"unexpected HiGHS status {result.status}: {result.message}")
    if np.max(np.abs(eq @ result.x - [0,0,0,1,1])) > 1e-7 or np.min(result.x) < -1e-7:
        raise RuntimeError("LP solution violates constraints")
    if not shared:
        return True, "feasible"
    score = -result.fun
    if 1e-8 < score < 1e-7:
        return None, "ambiguous"
    return score >= 1e-7, "beyond_contact" if score >= 1e-7 else "contact_only"


def main():
    rng = random.Random(SEED)
    groups = []
    mismatches = []
    for planar in (False, True):
        for count in (0, 1, 2):
            group = {"mode": "coplanar" if planar else "3d", "shared_indices": count,
                     "cases": 0, "predicate_intersections": 0, "lp_intersections": 0,
                     "ambiguous": 0, "mismatches": 0}
            while group["cases"] < PER_GROUP:
                points = []
                while len(points) < 6-count:
                    p = [rng.randint(-4,4), rng.randint(-4,4), 0 if planar else rng.randint(-4,4)]
                    if p not in points:
                        points.append(p)
                ta = [0,1,2]
                tb = [*range(count), *range(3, 6-count)]
                if not nondegenerate([points[i] for i in ta]) or not nondegenerate([points[i] for i in tb]):
                    continue
                rng.shuffle(ta)
                rng.shuffle(tb)
                shared = set(ta) & set(tb)
                if count:
                    actual = predicate.helper.intersects(points, ta, tb)
                else:
                    actual = predicate.intersect([points[i] for i in ta], [points[i] for i in tb])
                expected, status = barycentric_lp(points, ta, tb, shared)
                group["cases"] += 1
                group["predicate_intersections"] += int(actual)
                if expected is None:
                    group["ambiguous"] += 1
                else:
                    group["lp_intersections"] += int(expected)
                    if actual != expected:
                        group["mismatches"] += 1
                        if len(mismatches) < 25:
                            mismatches.append({"points": points, "triangle_a": ta, "triangle_b": tb,
                                               "predicate": actual, "lp": expected, "lp_status": status})
            groups.append(group)
    sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
    report = {"seed": SEED, "cases_per_group": PER_GROUP, "groups": groups, "mismatches": mismatches,
              "mismatch_count": sum(g["mismatches"] for g in groups),
              "ambiguous_count": sum(g["ambiguous"] for g in groups),
              "passed": all(g["mismatches"] == 0 and g["ambiguous"] == 0 for g in groups),
              "script_sha256": sha(Path(__file__)), "nonshared_predicate_sha256": sha(NONSHARED),
              "shared_predicate_sha256": sha(SHARED), "scipy_version": scipy.__version__,
              "numpy_version": np.__version__, "qualification": "synthetic_crosscheck_only",
              "limitations": ["HiGHS is floating-point and may misclassify numerically ambiguous cases",
                              "small integer fixtures do not prove correctness on arbitrary geometries",
                              "does not verify bracket parser, CAD fidelity, or near contacts"]}
    (ROOT / "outputs/stage2-benchmarks/triangle-predicate-lp-comparison.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))
    if not report["passed"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
