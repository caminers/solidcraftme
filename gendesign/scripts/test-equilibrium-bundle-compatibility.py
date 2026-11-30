#!/usr/bin/env python3
"""Verify older and current research bundles without ignoring recorded balances."""
import hashlib,json,shutil,subprocess,tempfile
from pathlib import Path
root=Path(__file__).resolve().parents[1];cli=root/'target/debug/gendesign';old=root/'outputs/stage2-benchmarks/translated-prism-input-refusal-verifier-final-20261027/bundle';new=root/'outputs/stage2-benchmarks/translated-prism-global-equilibrium-final-20261027/bundle'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
def check(path):return subprocess.run([str(cli),'inspect-research-jacobian',str(path)],capture_output=True,text=True,timeout=120)
with tempfile.TemporaryDirectory(dir=root/'.work') as td:
 path=Path(td);shutil.copytree(old,path/'old');shutil.copytree(new,path/'new')
 om=json.loads((path/'old/manifest.json').read_bytes());nm=json.loads((path/'new/manifest.json').read_bytes());assert 'global_equilibrium' not in om['result']['receipt']['cases'][0] and 'global_equilibrium' in nm['result']['receipt']['cases'][0]
 a=check(path/'old');b=check(path/'new');assert a.returncode==0,a.stderr;assert b.returncode==0,b.stderr
 nm['result']['receipt']['cases'][0]['global_equilibrium']['relative_force_imbalance']=0.5;(path/'new/manifest.json').write_text(json.dumps(nm,separators=(',',':')))
 c=check(path/'new');assert c.returncode!=0 and 'MULTI_EXPORT_RECEIPT_MISMATCH' in c.stderr,c.stderr
 om['result']['receipt']['cases'][0]['receipt']['status']='tampered';(path/'old/manifest.json').write_text(json.dumps(om,separators=(',',':')))
 d=check(path/'old');assert d.returncode!=0 and 'MULTI_EXPORT_RECEIPT_MISMATCH' in d.stderr,d.stderr
 report={'status':'passed','old_receipt_without_balance_passed_current_verification':True,'new_receipt_passed':True,'altered_balance_refused':True,'altered_legacy_receipt_refused':True,'old_manifest_sha256':sha(old/'manifest.json'),'new_manifest_sha256':sha(new/'manifest.json'),'cli_sha256':sha(cli),'script_sha256':sha(Path(__file__)),'limitations':['two historical synthetic in-process captures','current numerical screens re-run; legacy stored receipt is not amended','does not prove CAD identity, physical applicability or live desktop']}
 with (root/'outputs/stage2-benchmarks/global-equilibrium-bundle-compatibility-20261027.json').open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps(report,indent=2))
