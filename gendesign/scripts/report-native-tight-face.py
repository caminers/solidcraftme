#!/usr/bin/env python3
"""Summarize a saved native tight-face diagnostic against the analytic fixture."""
import hashlib,json,math,sys
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks'
if len(sys.argv)!=2:raise SystemExit('usage: report-native-tight-face.py RAW_JSON')
p=Path(sys.argv[1]);raw=json.loads(p.read_bytes());ref=out/'analytic-load-face-comparison.json';a=json.loads(ref.read_bytes())
if raw['face']!='F2:side:a' or raw['face_index']!=1 or len(raw['all_faces'])!=13:raise ValueError('face identity mismatch')
norm=lambda a:math.sqrt(sum(x*x for x in a));expected=a['analytic_moment_nm']
for x in raw['results']:
    c=x['centroid_mm'];moment=[0.01*c[2],0.,-0.01*c[0]];err=norm([v-w for v,w in zip(moment,expected)])/norm(expected)
    x['moment_nm']=moment;x['moment_relative_error']=err;x['moment_gate_pass']=err<=1e-6;x['area_relative_error']=abs(x['area_mm2']-a['analytic_area_mm2'])/a['analytic_area_mm2']
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
raw.update({'raw_output_sha256':sha(p),'source_sha256':sha(root/'outputs/stage1-acceptance-host/exact-export/source.solidcraft'),'probe_source_sha256':sha(root/'integrations/fieldcraft/examples/native_tight_face.rs'),'reference_sha256':sha(ref),'script_sha256':sha(Path(__file__)),'relative_moment_tolerance':1e-6,'limitations':['direct native tessellation only; no tagged 3MF or closure check','same host geometry kernel; analytic reference assumes recorded fixture features','not a verified volume mesh, nodal transfer or physical calibration']})
(out/'native-tight-face-comparison.json').write_text(json.dumps(raw,indent=2)+'\n');print(json.dumps(raw,indent=2))
