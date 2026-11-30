#!/usr/bin/env python3
"""Check analytic synthetic shear fits and refusal paths; no physical data."""
import copy,hashlib,json,math,os,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];binary=Path(os.environ.get('GENDESIGN_CLI','/tmp/gendesign-stage2-fresh-20261026/debug/gendesign'));sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
with tempfile.TemporaryDirectory(prefix='gendesign-shear-fit-') as d:
 root=Path(d);raw=root/'source.dat';raw.write_bytes(b'synthetic shear source');path=root/'normalized.json'; modes=[]
 data={'schema_version':1,'specimen_id':'synthetic','source_sha256':sha(raw),'normalization_description':'synthetic analytic example','mode':'g12','sample_start':0,'sample_end':4,'samples':[{'engineering_shear_strain':s,'shear_stress_pa':1.5e9*s+1000+n} for s,n in [(0.,-100),(.0005,100),(.001,100),(.0015,-100)]]}
 def run(value):
  path.write_text(json.dumps(value));return subprocess.run([binary,'calibration-fit-shear',path,raw],capture_output=True,text=True)
 for mode in ['g12','g23','g31']:
  data['mode']=mode;p=run(data);assert p.returncode==0,p.stderr;result=json.loads(p.stdout);assert result['mode']==mode and math.isclose(result['shear_modulus_pa'],1.5e9,rel_tol=1e-12) and math.isclose(result['slope_standard_error_pa'],126491.10640673518,rel_tol=1e-10) and result['qualification']=='unverified_pilot_fit';modes.append(mode)
 for changes in [{'mode':'g13'},{'sample_end':2},{'schema_version':2}]:
  bad=copy.deepcopy(data);bad.update(changes);assert run(bad).returncode!=0
 bad=copy.deepcopy(data)
 for sample in bad['samples']:sample['shear_stress_pa']=-sample['shear_stress_pa']
 assert run(bad).returncode!=0
 raw.write_bytes(b'changed');changed=run(data);assert changed.returncode!=0 and 'TENSILE_SOURCE_INVALID' in changed.stderr
 report={'synthetic_only':True,'modes':modes,'analytic_modulus_pa':1.5e9,'analytic_slope_standard_error_pa':126491.10640673518,'invalid_mode_window_schema_and_negative_slope_refused':True,'changed_source_refused':True,'cli_sha256':sha(binary),'script_sha256':sha(Path(__file__)),'qualification':'unverified_pilot_fit','limitations':['synthetic numerical test only','normalization, shear test method, axes and physical provenance are not verified','does not establish material applicability']}
 (ROOT/'outputs/stage2-benchmarks/synthetic-shear-fit.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
