#!/usr/bin/env python3
"""List nested license-like paths, without reading nested license or source contents."""
import argparse,hashlib,json,os,re,subprocess
from pathlib import Path
root=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--inventory',type=Path,default=root/'outputs/stage2-benchmarks/release-dependency-inventory-boundary-replay-20261026.json')
p.add_argument('--output',type=Path,required=True)
a=p.parse_args();raw=a.inventory.read_bytes();inventory=json.loads(raw);sha=lambda b:hashlib.sha256(b).hexdigest()
metadata=json.loads(subprocess.run(['cargo','metadata','--locked','--offline','--format-version','1','--filter-platform',inventory['target']],cwd=root,check=True,capture_output=True,text=True).stdout)
packages={(p['name'],p['version']):p for p in metadata['packages']}
if len(packages)!=len(metadata['packages']):raise ValueError('ambiguous name/version')
found=[];examined=0
for p in inventory['packages']:
 if not p['source']:continue
 meta=packages[(p['name'],p['version'])]
 if meta['source']!=p['source'] or meta['license']!=p['license_expression'] or p['prohibited_expression']:raise ValueError('package identity or license declaration changed')
 base=Path(meta['manifest_path']).parent;examined+=1
 for directory,dirs,files in os.walk(base,followlinks=False):
  dirs[:]=[d for d in dirs if not (Path(directory)/d).is_symlink()]
  for name in files:
   path=Path(directory)/name;rel=path.relative_to(base)
   if len(rel.parts)>1 and re.match(r'(?i)^(license|copying|notice)(?:$|[._-])',name):
    found.append({'package':p['name'],'version':p['version'],'path':rel.as_posix(),'is_symlink':path.is_symlink()})
features=subprocess.run(['cargo','tree','--locked','--offline','-p','gendesign-cli','-e','features','-i','libsqlite3-sys'],cwd=root,check=True,capture_output=True,text=True).stdout
if 'feature "bundled"' not in features:raise ValueError('expected bundled feature absent')
report={'inventory_sha256':sha(raw),'script_sha256':sha(Path(__file__).read_bytes()),'package_count':examined,'nested_license_like_paths':sorted(found,key=lambda x:(x['package'],x['path'])),
        'libsqlite3_sys_feature_tree_sha256':sha(features.encode()),'libsqlite3_sys_feature_tree':features,
        'sqlcipher_feature_in_cli_tree':any(f'feature "{x}"' in features for x in ('sqlcipher','bundled-sqlcipher','bundled-sqlcipher-vendored-openssl')),
        'limitations':['filename scan only; no nested file contents, provenance or license obligations evaluated',
                       'license files can use other names or appear in generated/system sources',
                       'feature tree is package-level and not a linker or distribution inventory',
                       'excludes host, external solver and operating system dependencies']}
a.output.write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps({k:v for k,v in report.items() if k!='libsqlite3_sys_feature_tree'},indent=2))
