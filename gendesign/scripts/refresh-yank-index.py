#!/usr/bin/env python3
"""Refresh unresolved registry records directly from the crates.io sparse index."""
import argparse,datetime,hashlib,importlib.util,json,tomllib
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('index_screen',ROOT/'scripts/screen-cargo-index-yanks.py');helper=importlib.util.module_from_spec(spec);spec.loader.exec_module(helper)
def fetch(name, snapshot):
 path=snapshot/(name+'.jsonl')
 if path.is_symlink() or not path.is_file():return {'error':'snapshot_missing'}
 data=path.read_bytes()
 if not data or len(data)>8000000:return {'error':'snapshot_size_invalid'}
 try:records=[json.loads(line) for line in data.splitlines() if line]
 except (UnicodeError,json.JSONDecodeError):return {'error':'invalid_jsonl'}
 return {'records':records,'response_sha256':hashlib.sha256(data).hexdigest(),'retrieved_utc':datetime.datetime.fromtimestamp(path.stat().st_mtime,datetime.timezone.utc).isoformat()}
def main():
 p=argparse.ArgumentParser();p.add_argument('--lock',type=Path,required=True);p.add_argument('--cache-screen',type=Path,required=True);p.add_argument('--output',type=Path,required=True);p.add_argument('--snapshot',type=Path,required=True);p.add_argument('--all',action='store_true');a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 lock_bytes=a.lock.read_bytes();screen=json.loads(a.cache_screen.read_bytes())
 if screen['lock_sha256']!=hashlib.sha256(lock_bytes).hexdigest():raise ValueError('LOCK_CHANGED')
 wanted={(x['name'],x['version']) for x in screen['packages'] if a.all or x['status']=='unknown'};locked={(x['name'],x['version']):x for x in tomllib.loads(lock_bytes.decode())['package'] if x.get('source')=='registry+https://github.com/rust-lang/crates.io-index'}
 if not wanted.issubset(locked):raise ValueError('LOCK_MISMATCH')
 names=sorted({name for name,_ in wanted})
 records={name:fetch(name,a.snapshot) for name in names}
 out=[]
 for name,version in sorted(wanted):
  index=records[name];item={'name':name,'version':version}
  if 'error' in index:item.update(status='unknown',reason=index['error'])
  else:
   matches=[x for x in index['records'] if x.get('vers')==version]
   if len(matches)!=1 or matches[0].get('name')!=name or matches[0].get('cksum')!=locked[(name,version)]['checksum'] or not isinstance(matches[0].get('yanked'),bool):item.update(status='unknown',reason='version_or_checksum_mismatch')
   else:item.update(status='yanked' if matches[0]['yanked'] else 'not_yanked',response_sha256=index['response_sha256'],retrieved_utc=index['retrieved_utc'])
  out.append(item)
 summary={s:sum(x['status']==s for x in out) for s in ('not_yanked','yanked','unknown')}
 report={'status':'all_registry_entries' if a.all else 'previously_unknown_registry_entries_only','lock_sha256':hashlib.sha256(lock_bytes).hexdigest(),'cache_screen_sha256':hashlib.sha256(a.cache_screen.read_bytes()).hexdigest(),'script_sha256':hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),'summary':summary,'entries':out,'limitations':['snapshot is point-in-time and does not cover path/git dependencies','snapshot files may change or be unavailable and timestamps reflect filesystem metadata','not an advisory, reachability, path dependency or native-code audit']}
 with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps(summary))
if __name__=='__main__':
 try:main()
 except (OSError,ValueError,KeyError,tomllib.TOMLDecodeError,json.JSONDecodeError) as e:raise SystemExit(f'Refresh failed: {e}')
