#!/usr/bin/env python3
"""Inventory resolved Cargo license metadata for one declared target.

This is a preliminary inventory, not license, bundled-code, notice or security audit.
Requires a Cargo home with the project's locked dependencies available offline.
"""
import hashlib
import json
import os
import platform
import re
import subprocess
from pathlib import Path

root=Path(__file__).resolve().parents[1]
target='x86_64-unknown-linux-gnu'
cmd=['cargo','metadata','--locked','--offline','--format-version','1','--filter-platform',target]
meta=json.loads(subprocess.run(cmd,cwd=root,check=True,capture_output=True,text=True).stdout)
packages={p['id']:p for p in meta['packages']};nodes=meta['resolve']['nodes']
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
entries=[]
for node in nodes:
    p=packages[node['id']];license_name=p.get('license');license_file=p.get('license_file')
    record={'name':p['name'],'version':p['version'],'id':p['id'],'source':p['source'],
        'license_expression':license_name,'license_file':license_file,'resolved_features':sorted(node['features']),
        'outgoing_dependency_kinds':sorted({(kind['kind'] or 'normal') for dep in node['deps'] for kind in dep['dep_kinds']})}
    if license_file:
        f=Path(p['manifest_path']).parent/license_file
        record['license_file_sha256']=sha(f) if f.is_file() else None
    flags=[]
    if not license_name:flags.append('license_expression_missing')
    if license_name and re.search(r'(?<![A-Za-z])(?:A?GPL|LGPL)(?:-|\b)',license_name,re.I):flags.append('gpl_family_expression_requires_review')
    if license_name and ' WITH ' in license_name:flags.append('exception_expression_requires_review')
    if license_name and (' OR ' in license_name or '/' in license_name):flags.append('license_choice_requires_review')
    if license_name and ' AND ' in license_name:flags.append('combined_license_requires_review')
    record['review_flags']=flags;entries.append(record)
entries.sort(key=lambda p:(p['name'],p['version'],p['id']))
report={'scope':'Cargo resolved metadata for workspace including test/dev nodes, filtered to declared Linux target','target':target,
 'cargo_version':subprocess.run(['cargo','--version'],check=True,capture_output=True,text=True).stdout.strip(),
 'rustc_version':subprocess.run(['rustc','--version'],check=True,capture_output=True,text=True).stdout.strip(),
 'host_platform':platform.platform(),'cargo_lock_sha256':sha(root/'Cargo.lock'),'inventory_script_sha256':sha(Path(__file__)),
 'packages':entries,'package_count':len(entries),'flagged_count':sum(bool(p['review_flags']) for p in entries),
 'gpl_expression_count':sum('gpl_family_expression_requires_review' in p['review_flags'] for p in entries),
 'limitations':['Cargo-declared license metadata is not a legal or source-content review','includes dev dependencies; does not classify binary distribution or transitive bundled C source','no license choice, notices, obligations, vulnerability advisory or source origin has been independently verified','excludes external FieldCraft, SolidCraft host, MFEM and OS packages']}
(root/'outputs/stage2-benchmarks/rust-dependency-inventory.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps({k:report[k] for k in ('target','package_count','flagged_count','gpl_expression_count','cargo_lock_sha256')},indent=2))
