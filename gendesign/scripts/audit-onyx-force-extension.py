#!/usr/bin/env python3
"""Describe recorded machine force/extension without claiming local strain or modulus."""
import csv, hashlib, json, math
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];DERIVED=ROOT/'data/measurements/onyx-reference-derived';SOURCE=ROOT/'data/measurements/onyx-reference';VERIFY=ROOT/'outputs/stage2-benchmarks/onyx-machine-series-verification.json';OUT=ROOT/'outputs/stage2-benchmarks/onyx-force-extension-screen-20261027.json'
def sha(b):return hashlib.sha256(b).hexdigest()
def main():
 if OUT.exists():raise ValueError('DESTINATION_EXISTS')
 manifest_raw=(DERIVED/'manifest.json').read_bytes();manifest=json.loads(manifest_raw);verify_raw=VERIFY.read_bytes();verified=json.loads(verify_raw)
 if not verified['passed'] or verified['manifest_sha256']!=sha(manifest_raw):raise ValueError('MANIFEST_VERIFICATION_MISMATCH')
 if sha((SOURCE/'source-manifest.json').read_bytes())!=manifest['source_manifest_sha256']:raise ValueError('SOURCE_MANIFEST_MISMATCH')
 findings=[]
 for s in manifest['specimens']:
  source=SOURCE/s['publisher_filename'];path=DERIVED/s['output_file'];raw=path.read_bytes()
  if sha(raw)!=s['output_sha256'] or sha(source.read_bytes())!=s['publisher_sha256']:raise ValueError('INPUT_HASH_MISMATCH')
  with path.open(newline='') as f:rows=list(csv.DictReader(f))
  if len(rows)!=s['rows']:raise ValueError('ROW_COUNT')
  t=np.array([float(r['time_s']) for r in rows]);x=np.array([float(r['machine_extension_mm']) for r in rows]);force=np.array([float(r['force_n']) for r in rows])
  if not (np.isfinite(t).all() and np.isfinite(x).all() and np.isfinite(force).all()) or not (np.diff(t)>0).all():raise ValueError('INPUT_VALUES')
  peak=int(np.argmax(force));fmax=float(force[peak]);rec={'label':s['specimen_label'],'group':s['specimen_label'].split('_')[0],'publisher_sha256':s['publisher_sha256'],'series_sha256':s['output_sha256'],'rows':len(rows),'peak_index':peak,'peak_force_n':fmax,'peak_extension_mm':float(x[peak]),'crossings':{},'windows':{}}
  crossings={}
  for threshold in (.1,.3,.6):
   hits=np.flatnonzero(force[:peak+1]>=threshold*fmax) if fmax>0 else []
   if len(hits):
    i=int(hits[0]);crossings[threshold]=i;rec['crossings'][str(threshold)]={'index':i,'time_s':float(t[i]),'machine_extension_mm':float(x[i]),'force_n':float(force[i])}
   else:rec['crossings'][str(threshold)]=None
  for low,high in ((.1,.3),(.3,.6)):
   label=f'{int(low*100)}-{int(high*100)}%'
   if low not in crossings or high not in crossings or crossings[high]<=crossings[low]:rec['windows'][label]={'status':'unavailable'};continue
   left,right=crossings[low],crossings[high];xx=x[left:right+1];yy=force[left:right+1];count=len(xx);xc=xx-xx.mean();denom=float(xc@xc)
   if count<2 or not math.isfinite(denom) or denom<=0:rec['windows'][label]={'status':'unavailable','rows':count};continue
   slope=float(xc@(yy-yy.mean())/denom);intercept=float(yy.mean()-slope*xx.mean());rms=float(np.sqrt(np.mean((yy-(intercept+slope*xx))**2)))
   rec['windows'][label]={'status':'descriptive_only','rows':count,'machine_slope_n_per_mm':slope,'force_residual_rms_n':rms,'extension_decreases':int(np.count_nonzero(np.diff(xx)<0)),'force_decreases':int(np.count_nonzero(np.diff(yy)<0))}
  findings.append(rec)
 groups={}
 for group in ('0','45','90'):
  group_items=[r for r in findings if r['group']==group];groups[group]={'count':len(group_items),'peak_force_n_range':[min(r['peak_force_n'] for r in group_items),max(r['peak_force_n'] for r in group_items)]}
  for label in ('10-30%','30-60%'):
   values=[r['windows'][label]['machine_slope_n_per_mm'] for r in group_items if r['windows'][label]['status']=='descriptive_only'];groups[group][label]={'available':len(values),'slope_n_per_mm_range':[min(values),max(values)] if values else None}
 report={'dataset_doi':manifest['dataset_doi'],'derived_manifest_sha256':sha(manifest_raw),'source_manifest_sha256':manifest['source_manifest_sha256'],'verification_sha256':sha(verify_raw),'script_sha256':sha(Path(__file__).read_bytes()),'crossing_rule':'first crossing before first peak; contiguous rows retained','specimens':findings,'group_descriptions':groups,'calibration_ready':False,'limitations':['machine extension is not local gauge strain; slopes are not elastic moduli','first-crossing windows may include slack, grip slip, nonlinearity, noise, damage or post-peak behavior','groups have different wall patterns and unverified detailed recipes','publisher acquisition and specimen provenance not independently authenticated','no DIC strain, shear identification or physical applicability established']}
 OUT.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({'specimens':len(findings),'group_descriptions':groups,'calibration_ready':False},indent=2))
if __name__=='__main__':main()
