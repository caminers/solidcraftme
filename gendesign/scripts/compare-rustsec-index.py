#!/usr/bin/env python3
"""Compare a retained rendered package index to a locked dependency inventory."""
import collections
import hashlib
import json
from pathlib import Path

root=Path(__file__).resolve().parents[1]
out=root/'outputs/stage2-benchmarks'
paths=[out/'rustsec-package-index-20261026.json',out/'release-dependency-inventory-boundary-replay-20261026.json',out/'cached-rustsec-review-20261026.json']
raw=[p.read_bytes() for p in paths]
index,inventory,cached=map(json.loads,raw)
counts=collections.Counter(r['package'] for r in cached['records'])
third_party=[p for p in inventory['packages'] if p['source']]
rows=[{'package':p['name'],'locked_version':p['version'],'index_count':index['packages'].get(p['name'],0),'cached_count':counts[p['name']]} for p in third_party]
sha=lambda b:hashlib.sha256(b).hexdigest()
report={'source':index['source'],'observed_date':index['observed_date'],'package_count':len(rows),'packages_in_index':sum(r['index_count']>0 for r in rows),
        'count_differences':[r for r in rows if r['index_count']!=r['cached_count']],
        'rows':rows,'input_sha256':{p.name:sha(b) for p,b in zip(paths,raw)},'script_sha256':sha(Path(__file__).read_bytes()),
        'limitations':['counts can match while advisory identities or affected ranges have changed',
                       'rendered index may lag upstream database and absence from index is not proof of safety',
                       'no dependency reachability, bundled source, OS package or distribution review']}
(out/'rustsec-index-inventory-comparison-20261026.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps({k:v for k,v in report.items() if k not in ('rows','input_sha256')},indent=2))
