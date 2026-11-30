#!/usr/bin/env python3
"""Locate exact excess-area changes in retained support projection."""
import contextlib,hashlib,io,json,runpy
from fractions import Fraction as F
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks';audit_path=out/'support-projection-exact-area-audit.json';script=root/'scripts/audit-support-area-exact.py'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()): a=runpy.run_path(str(script))
prior=json.loads(audit_path.read_bytes());source=a['triangles'];sb=list(map(a['box'],source));faces=a['faces'];baseline=a['bmesh'];candidate=a['cmesh'];old=a['base_case']['mesh']['nodes_m'];new=a['new_case']['mesh']['nodes_m'];changed={i for i,(x,y) in enumerate(zip(old,new,strict=True)) if x!=y}
def areas(mesh):
 out=[]
 for q in mesh:
  bounds=a['box'](q);covered=sum((a['area_intersection'](t,q) for t,b in zip(source,sb,strict=True) if a['boxes_overlap'](bounds,b)),F(0)); excess=abs(a['signed'](q))-covered
  if excess<0:raise ValueError('negative excess')
  out.append(excess)
 return out
b=areas(baseline);c=areas(candidate)
if sum(b)!=F(prior['baseline']['excess_area_mm2']) or sum(c)!=F(prior['candidate']['excess_area_mm2']):raise ValueError('exact sums disagree')
items=[]
for i,(x,y) in enumerate(zip(b,c,strict=True)):
 if x!=y:
  items.append({'face_index':i,'nodes':faces[i],'changed_nodes':[j for j in faces[i] if j in changed],'baseline_excess_mm2':str(x),'candidate_excess_mm2':str(y),'delta_mm2':str(y-x),'centroid_mm':[sum(new[n][axis]*1000 for n in faces[i])/4 for axis in (0,2)]})
inc=sorted(items,key=lambda x:F(x['delta_mm2']),reverse=True);dec=sorted(items,key=lambda x:F(x['delta_mm2']))
report={'script_sha256':sha(Path(__file__)),'exact_audit_script_sha256':sha(script),'exact_audit_receipt_sha256':sha(audit_path),'faces':len(faces),'changed_nodes':len(changed),'faces_with_changed_excess':len(items),'faces_with_changed_nodes_and_excess':sum(bool(x['changed_nodes']) for x in items),'increased_faces':sum(F(x['delta_mm2'])>0 for x in items),'decreased_faces':sum(F(x['delta_mm2'])<0 for x in items),'positive_delta_sum_mm2':str(sum((F(x['delta_mm2']) for x in items if F(x['delta_mm2'])>0),F(0))),'negative_delta_sum_mm2':str(sum((F(x['delta_mm2']) for x in items if F(x['delta_mm2'])<0),F(0))),'largest_increases':inc[:10],'largest_decreases':dec[:10],'exact_total_checks_passed':True,'qualification':'research_only_unqualified','limitations':['shares exact clipping implementation and selected source and mesh faces with prior audit','locations are parsed tessellation coordinates, not exact CAD','no global volume validity or physical validation']}
(out/'support-excess-localization-20261027.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({k:v for k,v in report.items() if k not in ('largest_increases','largest_decreases')},indent=2));print('largest increases',[(x['face_index'],float(F(x['delta_mm2'])),x['centroid_mm'],x['changed_nodes']) for x in inc[:5]])
