#!/usr/bin/env python3
"""Describe force/stress and extensometer/strain ratios in preserved measured curves."""
import csv,hashlib,io,json,tarfile
from pathlib import Path
import numpy as np
root=Path(__file__).resolve().parents[1];raw=root/'data/measurements/huang-zhang-v2-original-material-tests.xlsx';archive=root/'data/measurements/bambu-reference-curves.tar.gz';comparison=root/'outputs/stage2-benchmarks/huang-zhang-curve-comparison.json';sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest();prior=json.loads(comparison.read_text())
if not prior['comparison_passed'] or prior['publisher_workbook_sha256']!=sha(raw) or prior['converted_archive_sha256']!=sha(archive):raise ValueError('source comparison identity mismatch')
records=[]
with tarfile.open(archive,'r:gz') as tar:
 manifest=list(csv.DictReader(io.TextIOWrapper(tar.extractfile('manifest.csv'),encoding='utf-8',newline='')))
 if len(manifest)!=22 or len({x['source_specimen_label'] for x in manifest})!=22:raise ValueError('unexpected manifest')
 for item in manifest:
  label=item['source_specimen_label'];areas=[];gauges=[];n=0
  if item['source_raw_sha256']!=sha(raw):raise ValueError('raw identity mismatch')
  stream=io.TextIOWrapper(tar.extractfile(item['file']),encoding='utf-8',newline='')
  for row in csv.DictReader(stream):
   n+=1;force=float(row['force_N']);stress=float(row['engineering_stress_MPa']);deformation=float(row['extensometer_deformation_mm']);strain=float(row['engineering_strain'])
   if not np.isfinite([force,stress,deformation,strain]).all():raise ValueError('nonfinite data')
   if force>5 and stress>.1:areas.append(force/stress)
   if deformation>.05 and strain>.001:gauges.append(deformation/strain)
  if n!=int(item['points']) or n!=prior['row_counts'][label]:raise ValueError('row identity mismatch')
  def stats(v):
   if not v:raise ValueError('no qualifying points')
   q=np.quantile(v,[.05,.5,.95]);return {'count':len(v),'p05':float(q[0]),'median':float(q[1]),'p95':float(q[2])}
  records.append({'literal_label':label,'total_rows':n,'force_over_stress_mm2':stats(areas),'deformation_over_strain_mm':stats(gauges)})
report={'dataset_doi':'10.17632/8jxw5533py.2','workbook_sha256':sha(raw),'archive_sha256':sha(archive),'prior_comparison_sha256':sha(comparison),'script_sha256':sha(Path(__file__)),'thresholds':{'force_n_gt':5,'stress_mpa_gt':.1,'deformation_mm_gt':.05,'strain_gt':.001},'blocks':records,'qualification':'recorded_unverified','limitations':['descriptive ratios of rounded reported columns, not measured specimen dimensions','the article reports 21 specimens while workbook has 22 literal blocks and identity discrepancies remain','thresholds are diagnostic, not a fit window or data-quality judgment','no orientation assignment, calibration applicability or engineering validation']}
(root/'outputs/stage2-benchmarks/huang-zhang-column-ratios.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps({'block_count':len(records),'area_median_range_mm2':[min(x['force_over_stress_mm2']['median'] for x in records),max(x['force_over_stress_mm2']['median'] for x in records)],'gauge_median_range_mm':[min(x['deformation_over_strain_mm']['median'] for x in records),max(x['deformation_over_strain_mm']['median'] for x in records)],'qualification':report['qualification']},indent=2))
