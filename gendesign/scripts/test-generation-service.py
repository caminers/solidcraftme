#!/usr/bin/env python3
"""M4 acceptance: a service generation run against the CLI, and cancel/resume.

Starts `gendesign serve STATE`, captures the fixture written by
`crates/topopt/examples/capture_fixture.rs`, submits its generation request and
compares the candidate STL with a CLI `generate` run of the fixture's spec.
Then submits the same request again, cancels it mid-run, checks that a resume
with a tampered grid identity is refused, and resumes it to completion.

usage: test-generation-service.py --cli target/release/gendesign --fixture DIR
       --reference CLI_OUT_DIR --state NEW_DIR --output RESULT_JSON [--threads 8]
"""
import argparse, hashlib, json, os, shutil, socket, subprocess, sys, time
from pathlib import Path


def call(sock_path, req, timeout=600):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout)
    s.connect(str(sock_path))
    s.sendall(json.dumps(req, separators=(",", ":")).encode() + b"\n")
    data = bytearray()
    while not data.endswith(b"\n"):
        chunk = s.recv(1 << 20)
        if not chunk:
            break
        data += chunk
    s.close()
    reply = json.loads(data)
    if not reply["ok"]:
        raise RuntimeError(reply["error"])
    return reply["result"]


def sha(b):
    return hashlib.sha256(b).hexdigest()


def wait_state(sock, project, job, states, timeout, on_tick=None, poll_s=1.0):
    t0 = time.time()
    while time.time() - t0 < timeout:
        st = call(sock, {"op": "status", "project_id": project, "job_id": job})
        if st["state"] in states:
            return st
        if on_tick:
            on_tick(st)
        time.sleep(poll_s)
    raise RuntimeError(f"timeout waiting for {states}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--fixture", required=True)
    ap.add_argument("--reference", required=True)
    ap.add_argument("--state", required=True)
    ap.add_argument("--output", required=True)
    ap.add_argument("--threads", type=int, default=8)
    ap.add_argument("--cancel-at", type=int, default=25)
    ap.add_argument("--identity-field", choices=("grid", "backend"), default="grid")
    ap.add_argument("--require-cuda", action="store_true", help="Require actual GPU solves without CPU fallback")
    ap.add_argument("--poll-s", type=float, default=1.0, help="Status polling interval for short release-build jobs")
    a = ap.parse_args()
    if not 0.02 <= a.poll_s <= 5.0:
        ap.error("--poll-s must be between 0.02 and 5 seconds")
    fixture, state = Path(a.fixture), Path(a.state)
    if state.exists():
        sys.exit("state dir must be new")
    result = {"checks": {}}
    server = subprocess.Popen([a.cli, "serve", str(state)], stderr=open(f"{a.output}.serve.log", "w"))
    sock = state / "service.sock"
    try:
        for _ in range(200):
            if sock.exists():
                break
            time.sleep(0.05)
        caps = call(sock, {"op": "capabilities"})
        result["capabilities"] = {k: caps[k] for k in ("generation_available", "generation_backend")}
        revision = call(sock, json.loads((fixture / "capture-request.json").read_text()))
        project, rev = revision["study"]["project_id"], revision["revision_id"]
        request = json.loads((fixture / "generation-request.json").read_text())
        limits = {"threads": a.threads, "wall_s": 3600, "virtual_bytes": 16 << 30, "file_bytes": 1 << 30}

        # 1. Same STL as the CLI.
        t0 = time.time()
        sub = call(sock, {"op": "generation_submit", "project_id": project, "revision_id": rev,
                          "idempotency_key": "m4-acceptance-1", "request": request, "limits": limits})
        job = sub["job_id"]
        result["submit"] = sub
        st = wait_state(sock, project, job, {"completed", "failed", "cancelled"}, 3600, poll_s=a.poll_s)
        result["run_s"] = time.time() - t0
        if st["state"] != "completed":
            raise RuntimeError(f"generation failed: {st}")
        res = call(sock, {"op": "results", "project_id": project, "job_id": job})
        cand = res["candidate"]
        stl = bytes(call(sock, {"op": "artifact", "project_id": project, "digest": cand["generation"]["stl"]["digest"]})["bytes"])
        geo = bytes(call(sock, {"op": "artifact", "project_id": project, "digest": cand["geometry"]["digest"]})["bytes"])
        ref = Path(a.reference)
        result["service_stl_sha256"] = sha(stl)
        result["cli_stl_sha256"] = sha((ref / "part.stl").read_bytes())
        result["service_3mf_sha256"] = sha(geo)
        result["cli_3mf_sha256"] = sha((ref / "part.3mf").read_bytes())
        result["checks"]["stl_identical"] = result["service_stl_sha256"] == result["cli_stl_sha256"]
        # The service imports a design-frame copy; CLI part.3mf is placed on
        # the print bed. Compare each artifact against its intended frame.
        work = state / "generations" / job / "work"
        print_3mf = (work / "out/part.3mf").read_bytes()
        design_3mf = work / "part-design.3mf"
        result["service_print_3mf_sha256"] = sha(print_3mf)
        result["checks"]["print_3mf_identical"] = sha(print_3mf) == result["cli_3mf_sha256"]
        result["checks"]["candidate_uses_design_frame_3mf"] = (
            geo == (design_3mf.read_bytes() if design_3mf.exists() else print_3mf))
        work = state / "generations" / job / "work"
        result["checks"]["worker_spec_equals_fixture_spec"] = (
            json.loads((work / "spec.json").read_text()) == json.loads((fixture / "spec.json").read_text()))
        result["candidate"] = {k: cand["generation"][k] for k in
                               ("strength_verdict", "sf_achieved", "target_sf", "mass_g",
                                "max_displacement_mm", "volume_fraction", "iterations", "qualification")}
        result["candidate"]["evidence"] = cand["evidence"]
        prog = call(sock, {"op": "generation_progress", "project_id": project, "job_id": job})
        result["previews_run1"] = len(prog["previews"])
        rows = [json.loads(l) for l in (work / "history.jsonl").read_text().splitlines()]
        result["history_rows_run1"] = len(rows)

        # 2. Cancel and resume.
        sub2 = call(sock, {"op": "generation_submit", "project_id": project, "revision_id": rev,
                           "idempotency_key": "m4-acceptance-2", "request": request, "limits": limits})
        job2 = sub2["job_id"]
        work2 = state / "generations" / job2 / "work"
        seen = {}

        def tick(st):
            p = call(sock, {"op": "generation_progress", "project_id": project, "job_id": job2})["progress"]
            if p and p.get("rows", 0) >= a.cancel_at and "cancel" not in seen:
                seen["cancel"] = p["rows"]
                call(sock, {"op": "cancel", "project_id": project, "job_id": job2})

        st = wait_state(sock, project, job2, {"cancelled", "completed", "failed"}, 3600, tick, poll_s=a.poll_s)
        result["cancel"] = {"requested_after_rows": seen.get("cancel"), "state": st["state"],
                            "checkpoint": json.loads((work2 / "resume/resume.json").read_text())
                            if (work2 / "resume/resume.json").exists() else None,
                            "worker_status": json.loads((work2 / "status.json").read_text())}
        result["checks"]["cancelled_with_checkpoint"] = (
            st["state"] == "cancelled" and result["cancel"]["checkpoint"] is not None
            and result["cancel"]["worker_status"]["state"] == "stopped")
        ck = result["cancel"]["checkpoint"]

        # Identity guard: a different grid or execution identity is refused.
        rec_path = work2 / "resume/resume.json"
        original = rec_path.read_bytes()
        tampered = json.loads(original)
        tampered["identities"][a.identity_field] += " tampered"
        rec_path.write_text(json.dumps(tampered))
        call(sock, {"op": "generation_resume", "project_id": project, "job_id": job2})
        st = wait_state(sock, project, job2, {"failed", "completed", "cancelled"}, 600, poll_s=a.poll_s)
        result["identity_guard"] = {"state": st["state"], "error": st["error"]}
        result["checks"]["identity_mismatch_refused"] = (
            st["state"] == "failed" and f"GENERATION_RESUME_IDENTITY_MISMATCH: {a.identity_field}" in (st["error"] or ""))
        rec_path.write_bytes(original)

        t1 = time.time()
        call(sock, {"op": "generation_resume", "project_id": project, "job_id": job2})
        st = wait_state(sock, project, job2, {"completed", "failed", "cancelled"}, 3600, poll_s=a.poll_s)
        result["resume_s"] = time.time() - t1
        result["resumed"] = {"state": st["state"], "error": st["error"]}
        res2 = call(sock, {"op": "results", "project_id": project, "job_id": job2})
        cand2 = res2["candidate"]
        rows2 = [json.loads(l) for l in (work2 / "history.jsonl").read_text().splitlines()]
        keys = [(r["attempt"], r["iteration"]) for r in rows2]
        report2 = json.loads((work2 / "out/report.json").read_text())
        if a.require_cuda:
            report1 = json.loads((work / "out/report.json").read_text())
            result["cuda_solver_info"] = [r["solver_info"] for r in (report1, report2)]
            result["checks"]["cuda_used_without_fallback"] = all(
                r["solver_info"]["gpu_rhs_solved"] > 0
                and r["solver_info"]["cpu_rhs_solved"] == 0
                and r["solver_info"]["fallback_reason"] is None
                for r in (report1, report2))
        result["resumed"].update({
            "history_rows": len(rows2),
            "history_unique_and_ordered": keys == sorted(set(keys)),
            "resumed_warning": [w for w in report2["warnings"] if w.startswith("GENERATION_RESUMED")],
            "candidate": None if cand2 is None else {k: cand2["generation"][k] for k in
                                                      ("strength_verdict", "sf_achieved", "mass_g", "iterations")},
            "stl_sha256": None if cand2 is None else cand2["generation"]["stl"]["digest"],
        })
        first_iteration_after = [r["iteration"] for r in rows2 if r["attempt"] == ck["attempt"]]
        result["checks"]["resume_completed_with_candidate"] = st["state"] == "completed" and cand2 is not None
        result["checks"]["history_continuous"] = (
            result["resumed"]["history_unique_and_ordered"]
            and first_iteration_after == list(range(len(first_iteration_after))))
        result["checks"]["resume_marked_in_report"] = len(result["resumed"]["resumed_warning"]) == 1
        result["passed"] = all(result["checks"].values())
    finally:
        server.terminate()
        server.wait()
        Path(a.output).write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result["checks"], indent=2))
    sys.exit(0 if result.get("passed") else 1)


if __name__ == "__main__":
    main()
