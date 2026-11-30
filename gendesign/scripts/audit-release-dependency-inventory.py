#!/usr/bin/env python3
"""Inventory production dependency metadata and root license-file hashes, not a legal audit."""
import hashlib
import argparse
import json
import re
import subprocess
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
TARGET='x86_64-unknown-linux-gnu'
OUT=ROOT/'outputs/stage2-benchmarks/release-dependency-inventory.json'
# docs/decisions/stage-3-mvp-dependencies.md: these must stay pinned, and a binary
# containing boolmesh must carry the MPL-2.0 text and say where its source is.
RECORDED_DEPENDENCIES={
    'boolmesh':{'version':'0.2.2','license':'MPL-2.0','notice':'Distributions must include the MPL-2.0 text and state that the source is available: https://github.com/komietty/boolmesh, crate boolmesh 0.2.2 on crates.io. Unmodified, used through its public API from gendesign-meshops.'},
    'glam':{'version':'0.32.1','license':'MIT OR Apache-2.0','notice':'Required by boolmesh.'},
}

def run(*args):return subprocess.run(args,cwd=ROOT,check=True,capture_output=True,text=True).stdout
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=OUT)
    parser.add_argument('--features', default='', help='explicit Cargo features for both selected package trees')
    args=parser.parse_args()
    output_path=args.output
    if output_path.exists():raise ValueError('output exists')
    feature_args=('--features',args.features) if args.features else ()
    metadata=json.loads(run('cargo','metadata','--locked','--offline','--format-version','1','--filter-platform',TARGET,*feature_args))
    packages={(p['name'],p['version']):p for p in metadata['packages']}
    if len(packages) != len(metadata['packages']):
        raise ValueError('ambiguous package name and version across sources')
    nodes={n['id']:n for n in metadata['resolve']['nodes']}
    trees={}
    for name in ('gendesign-cli','gendesign-analysis'):
        output=run('cargo','tree','--locked','--offline','--target',TARGET,'-p',name,'--edges','normal,build','--no-dedupe','--prefix','none','--format','{p}',*feature_args)
        found=set()
        for line in output.splitlines():
            match=re.match(r'^([^ ]+) v([^ ]+)',line)
            if not match:raise ValueError('unexpected cargo tree line')
            key=match.groups()
            if key not in packages:raise ValueError('package missing from metadata')
            found.add(key)
        trees[name]=found
    entries=[]
    for key in sorted(trees['gendesign-cli']|trees['gendesign-analysis']):
        p=packages[key];license_name=p.get('license') or '';path=Path(p['manifest_path']).parent
        # Respect the host policy: do not open source or license contents of a
        # package whose declaration includes a prohibited GPL-family license.
        forbidden=bool(re.search(r'(?<![A-Za-z])(?:A?GPL|LGPL)(?:-|\b)',license_name,re.I))
        files=[]
        if not forbidden:
            for item in sorted(path.iterdir()):
                if item.is_file() and not item.is_symlink() and re.match(r'^(license|copying|notice)(?:$|[._-])',item.name,re.I):
                    files.append({'name':item.name,'sha256':sha(item),'bytes':item.stat().st_size})
        entries.append({'name':p['name'],'version':p['version'],'source':p['source'],'license_expression':license_name or None,'prohibited_expression':forbidden,'root_license_notice_files':files,'features':sorted(nodes[p['id']]['features']),'in_cli_tree':key in trees['gendesign-cli'],'in_analysis_package_tree':key in trees['gendesign-analysis'],'has_custom_build_script':any('custom-build' in t['kind'] for t in p['targets'])})
    recorded=[]
    for name,want in RECORDED_DEPENDENCIES.items():
        found=[e for e in entries if e['name']==name]
        if len(found)!=1 or found[0]['version']!=want['version'] or found[0]['license_expression']!=want['license']:
            raise ValueError('recorded dependency changed: '+name)
        recorded.append({'name':name,'version':want['version'],'license_expression':want['license'],'notice':want['notice'],'in_cli_tree':found[0]['in_cli_tree']})
    report={'target':TARGET,'recorded_dependencies':recorded,'requested_features':args.features.split(',') if args.features else [],'cargo_version':run('cargo','--version').strip(),'rustc_version':run('rustc','--version').strip(),'cargo_lock_sha256':sha(ROOT/'Cargo.lock'),'script_sha256':sha(Path(__file__).resolve()),'scope':'package-level Cargo normal and build trees; analysis package includes all normal targets, not a linker-level binary inventory','features_note':'metadata feature sets are workspace-resolved and may be a superset of each separate build','packages':entries,'package_count':len(entries),'prohibited_expression_count':sum(e['prohibited_expression'] for e in entries),'missing_license_expression_count':sum(e['license_expression'] is None for e in entries),'third_party_without_root_license_files':[e['name']+'@'+e['version'] for e in entries if e['source'] and not e['root_license_notice_files']],'limitations':['license declarations and root-file hashes are not a license or bundled-source content audit','build scripts, generated sources and system libraries need separate review','no distribution notices, vulnerability advisories or legal conclusions','excludes SolidCraft host, FieldCraft, MFEM and OS packages']}
    output_path.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({k:v for k,v in report.items() if k not in ('packages','limitations','recorded_dependencies')},indent=2))
if __name__=='__main__':main()
