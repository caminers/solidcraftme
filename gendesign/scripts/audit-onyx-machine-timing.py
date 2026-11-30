#!/usr/bin/env python3
"""Compare published Onyx machine timestamps and extension to stated test settings."""
import csv,hashlib,json
from pathlib import Path
import numpy as np
root=Path(__file__).resolve().parents[1];derived=root/'data/measurements/onyx-reference-derived';original=root/'data/measurements/onyx-reference';verify=root/'outputs/stage2-benchmarks/onyx-machine-series-verification.json';sha=lambda b:hashlib.sha256(b).hexdigest()
manifest_raw=(derived/'manifest.json').read_bytes();manifest=json.loads(manifest_raw);checked=json.loads(verify.read_bytes())
if not checked['passed'] or checked['manifest_sha256']!=sha(manifest_raw):raise ValueError('verified manifest mismatch')
records=[]
for s in manifest['specimens']:
 path=derived/s['output_file'];raw=path.read_bytes();source=(original/s['publisher_filename']).read_bytes()
 if sha(raw)!=s['output_sha256'] or sha(source)!=s['publisher_sha256']:raise ValueError('file identity mismatch')
 with path.open(newline='') as f:rows=list(csv.DictReader(f))
 if len(rows)!=s['rows']:raise ValueError('row count mismatch')
 t=np.array([float(r['time_s']) for r in rows]);x=np.array([float(r['machine_extension_mm']) for r in rows]);dt=np.diff(t)
 if not np.isfinite(t).all() or not np.isfinite(x).all() or not (dt>0).all():raise ValueError('nonfinite or nonmonotonic data')
 centered=t-t.mean();denom=float(centered@centered)
 if denom<=0:raise ValueError('no duration')
 slope=float(centered@(x-x.mean())/denom)
 q=np.quantile(dt,[.05,.5,.95]);records.append({'label':s['specimen_label'],'rows':len(rows),'first_time_s':float(t[0]),'last_time_s':float(t[-1]),'interval_p05_s':float(q[0]),'interval_median_s':float(q[1]),'interval_p95_s':float(q[2]),'extension_ols_rate_mm_per_min':slope*60})
report={'dataset_doi':manifest['dataset_doi'],'derived_manifest_sha256':sha(manifest_raw),'verified_receipt_sha256':sha(verify.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'article_url':'https://pmc.ncbi.nlm.nih.gov/articles/PMC11647152/','article_reported_machine_samples_per_second':0.1,'article_reported_crosshead_speed_mm_per_min':5,'article_reported_camera_interval_s':5,'specimens':records,'limitations':['observed timestamp spacing is not proof of acquisition rate or timestamp validity','OLS extension rate is descriptive and not local strain or modulus','no DIC images or image-to-force synchronization','raw dataset, method and physical applicability remain unverified']}
(root/'outputs/stage2-benchmarks/onyx-machine-timing-audit.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps({'specimen_count':len(records),'median_interval_range_s':[min(r['interval_median_s'] for r in records),max(r['interval_median_s'] for r in records)],'extension_rate_range_mm_per_min':[min(r['extension_ols_rate_mm_per_min'] for r in records),max(r['extension_ols_rate_mm_per_min'] for r in records)],'article_reported_samples_per_second':0.1},indent=2))
