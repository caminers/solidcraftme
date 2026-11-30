#!/usr/bin/env python3
"""Collect recorded root license files for manual distribution review, not legal clearance."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess

root=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--inventory',type=Path,default=root/'outputs/stage2-benchmarks/release-dependency-inventory-boundary-replay-20261026.json')
p.add_argument('--output',type=Path,required=True)
a=p.parse_args();sha=lambda data:hashlib.sha256(data).hexdigest()
raw=a.inventory.read_bytes();inventory=json.loads(raw)
feature_args=['--features',','.join(inventory['requested_features'])] if inventory.get('requested_features') else []
metadata=json.loads(subprocess.run(['cargo','metadata','--locked','--offline','--format-version','1','--filter-platform',inventory['target'],*feature_args],cwd=root,check=True,capture_output=True,text=True).stdout)
packages={(p['name'],p['version']):p for p in metadata['packages']}
if len(packages)!=len(metadata['packages']):raise ValueError('ambiguous name/version')
if a.output.exists():raise ValueError('output already exists')
entries=[];files=[]
for p in inventory['packages']:
 if not p['source']:continue
 if p['prohibited_expression'] or re.search(r'(?<![A-Za-z])(?:A?GPL|LGPL)(?:-|\b)',p.get('license_expression') or '',re.I):raise ValueError('prohibited license declaration')
 package=packages[(p['name'],p['version'])]
 if package['source']!=p['source'] or package['license']!=p['license_expression']:raise ValueError('metadata changed')
 base=Path(package['manifest_path']).parent
 if not p['root_license_notice_files']:raise ValueError('no recorded root license files')
 collected=[]
 for f in p['root_license_notice_files']:
  name=f['name']
  if Path(name).name!=name:raise ValueError('unexpected name')
  src=base/name
  if src.is_symlink() or not src.is_file():raise ValueError('license is not a regular file')
  content=src.read_bytes()
  if sha(content)!=f['sha256'] or len(content)!=f['bytes']:raise ValueError('license content changed')
  relative=f"{p['name']}-{p['version']}/{name}";files.append((relative,content));collected.append({'path':relative,'sha256':sha(content),'bytes':len(content)})
 entries.append({'name':p['name'],'version':p['version'],'source':p['source'],'declared_license':p['license_expression'],'files':collected})
a.output.mkdir()
for relative,content in files:
 dest=a.output/relative;dest.parent.mkdir(exist_ok=True);dest.write_bytes(content)
manifest={'schema_version':1,'status':'manual_review_candidate_not_distribution_approved','inventory_sha256':sha(raw),'cargo_lock_sha256':sha((root/'Cargo.lock').read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'packages':entries,'limitations':['collects root files only; subdirectory and bundled-source licensing remain unaudited','does not select license alternatives or determine obligations','includes package-level build dependencies, not a binary link inventory','excludes application notices, SolidCraft, external solvers and OS libraries','not legal or distribution approval']}
(a.output/'manifest.json').write_text(json.dumps(manifest,indent=2)+'\n')
print(json.dumps({'packages':len(entries),'files':len(files),'status':manifest['status']},indent=2))
