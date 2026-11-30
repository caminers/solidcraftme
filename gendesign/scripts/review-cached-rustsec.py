#!/usr/bin/env python3
"""Record conservative patched-range matches in a local, potentially stale RustSec checkout."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tomllib

root = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--database',type=Path,required=True)
p.add_argument('--inventory',type=Path,default=root/'outputs/stage2-benchmarks/release-dependency-inventory-boundary-replay-20261026.json')
p.add_argument('--output',type=Path,required=True)
a = p.parse_args()
sha = lambda b:hashlib.sha256(b).hexdigest()
inventory_bytes=a.inventory.read_bytes(); inventory=json.loads(inventory_bytes)
commit=subprocess.run(['git','-C',str(a.database),'log','-1','--format=%H %cI'],check=True,capture_output=True,text=True).stdout.strip()
def version(v):
    if not re.fullmatch(r'\d+\.\d+\.\d+',v):raise ValueError(f'unsupported version {v}')
    return tuple(map(int,v.split('.')))
records=[]
for package in inventory['packages']:
    for file in sorted((a.database/'crates'/package['name']).glob('*.md')):
        raw=file.read_bytes(); data=tomllib.loads(raw.decode().split('```toml\n',1)[1].split('\n```',1)[0])
        advisory=data['advisory'];assert advisory['package']==package['name'] and advisory['id']==file.stem
        patched=data.get('versions',{}).get('patched',[]);matched=None
        for expression in patched:
            match=re.fullmatch(r'>=\s*(\d+\.\d+\.\d+)',expression)
            if match and version(package['version'])>=version(match.group(1)):
                matched=expression;break
        records.append({'package':package['name'],'locked_version':package['version'],'advisory':advisory['id'],
                        'type':advisory.get('informational','vulnerability'),'patched_expressions':patched,
                        'matched_simple_lower_bound':matched,'advisory_sha256':sha(raw)})
report={'database_commit_and_date':commit,'inventory_sha256':sha(inventory_bytes),'script_sha256':sha(Path(__file__).read_bytes()),
        'package_count':inventory['package_count'],'advisories_found':len(records),'advisories_with_unmatched_ranges':sum(x['matched_simple_lower_bound'] is None for x in records),
        'records':records,'limitations':['cached database may be stale; this is not a current advisory scan',
        'only simple patched lower bounds are evaluated; unmatched entries require manual review',
        'does not assess advisories outside the inventory, reachability, bundled sources, OS packages or distribution']}
a.output.write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps({k:v for k,v in report.items() if k!='records'},indent=2))
