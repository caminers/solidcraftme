#!/usr/bin/env python3
"""Screen lockfile versions against locally cached sparse-index metadata."""
import argparse,datetime,hashlib,json,re,tomllib
from pathlib import Path

def index_path(name):
 if not re.fullmatch(r'[A-Za-z0-9_-]+',name):raise ValueError('INVALID_CRATE_NAME')
 lower=name.lower();n=len(lower)
 if n==1:return '1/'+lower
 if n==2:return '2/'+lower
 if n==3:return '3/'+lower[0]+'/'+lower
 return lower[:2]+'/'+lower[2:4]+'/'+lower

def lookup(cache,name,version,checksum):
 path=cache/index_path(name)
 if not path.is_file() or path.is_symlink():return {'status':'unknown','reason':'cache_missing'}
 data=path.read_bytes()
 if len(data)>20*1024*1024 or not data.startswith(b'\x03\x02\x00\x00\x00'):return {'status':'unknown','reason':'cache_format_or_size'}
 parts=data[5:].split(b'\0');matches=[]
 try:
  for i in range(1,len(parts)-1,2):
   if parts[i].decode('utf-8')==version:
    obj=json.loads(parts[i+1]);matches.append(obj)
 except (UnicodeError,json.JSONDecodeError):return {'status':'unknown','reason':'cache_parse'}
 if len(matches)!=1:return {'status':'unknown','reason':'version_missing_or_ambiguous'}
 record=matches[0]
 if record.get('name','').lower()!=name.lower() or record.get('vers')!=version or record.get('cksum')!=checksum or not isinstance(record.get('yanked'),bool):return {'status':'unknown','reason':'record_identity_mismatch'}
 return {'status':'yanked' if record['yanked'] else 'not_yanked','cache_sha256':hashlib.sha256(data).hexdigest(),'cache_mtime_utc':datetime.datetime.fromtimestamp(path.stat().st_mtime,datetime.timezone.utc).isoformat()}

def main():
 p=argparse.ArgumentParser();p.add_argument('--lock',type=Path,required=True);p.add_argument('--cache',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 raw=a.lock.read_bytes();lock=tomllib.loads(raw.decode());results=[]
 for item in lock['package']:
  if item.get('source')!='registry+https://github.com/rust-lang/crates.io-index':continue
  name,version,checksum=item['name'],item['version'],item['checksum'];results.append({'name':name,'version':version,**lookup(a.cache,name,version,checksum)})
 if not results:raise ValueError('NO_REGISTRY_PACKAGES')
 summary={x:sum(r['status']==x for r in results) for x in ('not_yanked','yanked','unknown')}
 report={'status':'local_cache_screen_only','lock_sha256':hashlib.sha256(raw).hexdigest(),'script_sha256':hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),'summary':summary,'packages':results,'limitations':['local cache is not a fresh registry query and may be stale','registry metadata and lockfile provenance are not authenticated','path/git packages and non-Rust components are not covered','yank status is not a vulnerability or license audit']}
 with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps(summary))
if __name__=='__main__':
 try:main()
 except (OSError,ValueError,KeyError,tomllib.TOMLDecodeError) as e:raise SystemExit(f'Screen failed: {e}')
