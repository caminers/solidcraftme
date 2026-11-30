#!/usr/bin/env python3
"""Check retained RustSec index identities and simple patched ranges against the locked graph."""
import hashlib,json,re
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks'
files=['release-dependency-inventory-boundary-replay-20261026.json','rustsec-package-index-20261026.json','rustsec-package-identities-20261026.json','rustsec-advisory-ranges-20261026.json']
raw=[(out/f).read_bytes() for f in files];inventory,index,identities,ranges=map(json.loads,raw)
def ver(v):
 if not re.fullmatch(r'\d+\.\d+\.\d+',v):raise ValueError(f'unsupported version {v}')
 return tuple(map(int,v.split('.')))
rows=[];unresolved=[]
for p in inventory['packages']:
 if not p['source']:continue
 name=p['name'];count=index['packages'].get(name,0)
 if not count:continue
 info=identities['packages'].get(name,{})
 ids=info.get('advisories',[])
 if info.get('status') not in ('retrieved','derived_from_global_index') or len(set(ids))!=count:
  unresolved.append({'package':name,'reason':'advisory identities incomplete'});continue
 for advisory in ids:
  item=ranges['advisories'].get(advisory,{});matched=None
  for expr in item.get('patched',[]):
   m=re.fullmatch(r'>=\s*(\d+\.\d+\.\d+)',expr)
   if m and ver(p['version'])>=ver(m.group(1)):matched=expr;break
  if item.get('status')!='retrieved' or matched is None:unresolved.append({'package':name,'advisory':advisory,'reason':'current range not established'})
  rows.append({'package':name,'locked_version':p['version'],'advisory':advisory,'patched_lower_bound':matched})
sha=lambda b:hashlib.sha256(b).hexdigest()
report={'observed_date':'2026-10-26','third_party_packages':sum(bool(p['source']) for p in inventory['packages']),'advisory_records_checked':len(rows),'unresolved':unresolved,'records':rows,'input_sha256':dict(zip(files,map(sha,raw))),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['retained rendered RustSec pages may lag upstream and do not represent every vulnerability database','simple patched lower bounds only; no reachability or exploit tests','does not audit bundled sources, system libraries, host, notices or distribution']}
(out/'rustsec-current-range-review-20261026.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps({k:v for k,v in report.items() if k not in ('records','input_sha256')},indent=2))
