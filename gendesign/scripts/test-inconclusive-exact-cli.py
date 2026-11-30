#!/usr/bin/env python3
"""Exercise nonzero exit on verified Hex8 with inconclusive coefficients."""
import hashlib,json,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
HOST=ROOT/'.work/solidcraft/target/ci/examples/experimental_capture';EXAMPLE=ROOT/'target/release/examples/research_single_hex_export_cli';WORKER=ROOT/'target/release/examples/experimental_hex_worker';CLI=ROOT/'target/release/gendesign'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
material={'young_moduli_pa':[1e9]*3,'shear_moduli_pa':[4e8]*3,'poisson_ratios':[.2]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}
case={'mesh':{'nodes_m':[[-0.42426421333050424,-0.20930948545958628,-0.1122947583012931],[1.3879296361625064,-0.10778423616938926,0.32193815212854204],[0.7229509728642185,0.7205694924730538,-0.26960629767072575],[0.4937194630637377,1.459290381388393,0.27158966209615654],[-0.3639874515782048,0.39543868425503315,1.384902862445057],[0.6581077075976701,-0.39589120037426406,0.5288615454271055],[1.3971946480580657,0.6967749606430443,1.0935915128163223],[-0.06579507199163825,1.2769691049792529,1.3576179577577046]],'cells':[[0,1,2,3,4,5,6,7]]},'material':material,
      'constraints':[{'node':n,'axis':a,'displacement_m':0.} for n in (0,1,2,3) for a in range(3)],'forces':[{'node':6,'force_n':[0,-10,0]}]}
with tempfile.TemporaryDirectory(prefix='gendesign-inconclusive-cli-') as td:
    temp=Path(td);capture=temp/'capture';fixture=temp/'fixture.json';fixture.write_text(json.dumps(case,separators=(',',':')))
    subprocess.run([str(HOST),str(capture)],check=True,capture_output=True,text=True,timeout=90)
    run=subprocess.run([str(EXAMPLE),str(capture/'request.json'),str(fixture),str(WORKER),str(CLI),'inconclusive'],capture_output=True,text=True,timeout=90)
    if run.returncode:raise RuntimeError(run.stderr)
    result=json.loads(run.stdout);fixture_hash=sha(fixture)
report={'result':result,'script_sha256':sha(Path(__file__)),'fixture_sha256':fixture_hash,'cli_sha256':sha(CLI),'example_sha256':sha(EXAMPLE),'worker_sha256':sha(WORKER),
        'qualification':'research_only_unqualified','limitations':['synthetic fixture; inconclusive coefficients do not establish inversion']}
(OUT/'inconclusive-exact-cli.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
