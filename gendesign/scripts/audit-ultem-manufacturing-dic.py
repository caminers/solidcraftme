#!/usr/bin/env python3
"""Preserve and screen published manufacturing and DIC file identities."""
import argparse,hashlib,io,json,math,re,zipfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'data/measurements/ultem-fortus-reference'
def sha(b):return hashlib.sha256(b).hexdigest()
def lines(b):
 encoding='utf-16' if b.startswith((b'\xff\xfe',b'\xfe\xff')) else 'utf-8-sig'
 return [v.split() for v in b.decode(encoding).splitlines() if v.strip()]
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 metadata=json.loads((BASE/'publisher-files.json').read_bytes());archives=[]
 for i in range(1,4):
  name=f'CMB ASTM D638_{i}of3.zip';pub=next(x for x in metadata if x['filename']==name);raw=(BASE/f'cmb-d638-{i}of3.zip').read_bytes()
  if len(raw)!=pub['size'] or sha(raw)!=pub['content_details']['sha256_hash']:raise ValueError('HASH_MISMATCH')
  with zipfile.ZipFile(io.BytesIO(raw)) as z:
   if z.testzip() is not None or len(z.namelist())!=len(set(z.namelist())):raise ValueError('ARCHIVE_INVALID')
   members=[n for n in z.namelist() if re.fullmatch(r'\d+_Solid_ASTM D638/\d+_Solid_ASTM D638\.cmb',n)]
   archives.append({'publisher_filename':name,'sha256':sha(raw),'solid_cmb_members':[{'name':n,'sha256':sha(z.read(n)),'bytes':len(z.read(n))} for n in sorted(members)]})
   if i==1:
    prefix='1_Solid_ASTM D638/';names=['1_Solid_ASTM D638.cmb','sliceParams.cur','toolpathParams.cur','1_Solid_ASTM D638.sbs'];sample={n:{'sha256':sha(z.read(prefix+n)),'bytes':len(z.read(prefix+n))} for n in names}
    settings={}
    for name in names[1:]:
     text=z.read(prefix+name).decode('utf8',errors='replace');matches=[]
     for line in text.splitlines():
      if re.search(r'setVersionVar\s+(sliceHeight|modelMaterial|rasterAngle|custom:1:rasterAngle|main:part:rasterAngle)\s',line):matches.append(line.strip())
     settings[name]=matches
 with zipfile.ZipFile(BASE/'astm-d5379.zip') as z:
  base='ASTM D5379/Solid configurations/';shear=[]
  for i in range(1,19):
   load=z.read(base+f'Test data/{i}.txt');dic=z.read(base+f'DIC post-process/{i}.txt');l,d=lines(load),lines(dic)
   if not l or not d or any(len(x)!=1 or not math.isfinite(float(x[0])) for x in l+d):raise ValueError('SHEAR_SERIES_INVALID')
   shear.append({'specimen':i,'load_rows':len(l),'dic_rows':len(d),'equal_row_counts':len(l)==len(d),'load_sha256':sha(load),'dic_sha256':sha(dic)})
 report={'status':'screen_only_unverified','archives':archives,'sample_1_manufacturing_files':sample,'sample_1_literal_settings':settings,'shear_series':shear,'shear_equal_row_count':sum(r['equal_row_counts'] for r in shear),'publisher_metadata_sha256':sha((BASE/'publisher-files.json').read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['archive names link files to specimen labels but not authenticated executed print jobs','literal parameter values are not interpreted as active settings or units','build-style code was not executed and toolpath has not been decoded','row counts do not establish synchronized shear load and DIC measurements','no calibrated tensor or physical applicability']}
 with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps({'solid_cmb_files':sum(len(x['solid_cmb_members']) for x in archives),'shear_equal_row_count':report['shear_equal_row_count'],'status':report['status']},indent=2))
if __name__=='__main__':main()
