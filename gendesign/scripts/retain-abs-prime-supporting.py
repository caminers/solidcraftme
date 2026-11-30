#!/usr/bin/env python3
"""Verify and retain four selected archive members previously downloaded by byte range."""
import argparse,hashlib,json,re,struct,zlib
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];DATA=ROOT/'data/measurements/abs-prime-aon3d-reference';WORK=ROOT/'.work'
SPECS=[('dic-notes','5-2-Notes.txt','abs-dic-notes',5417650908,5417651327),('calibration-notes','5-2-1-Notes.txt','abs-calibration-notes',1763700909,1763701300),('temperature-logger','Logger_Dog-bone tensile.xlsx','abs-logger',1763676390,1763700908),('calibration-image','B00001.tif','abs-calibration-image',1763701279,1767098733)]
def sha(data):return hashlib.sha256(data).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 info=json.loads((DATA/'source.json').read_bytes());central=(DATA/'archive-central-directory.bin').read_bytes()
 if sha(central)!=info['stored_files']['archive-central-directory.bin']:raise ValueError('CENTRAL_DIGEST')
 pos=0;entries={}
 for _ in range(info['central_entry_count']):
  h=struct.unpack_from('<4s6H3L5H2L',central,pos)
  if h[0]!=b'PK\x01\x02':raise ValueError('CENTRAL_INVALID')
  name=central[pos+46:pos+46+h[10]].decode();pos+=46+h[10]+h[11]+h[12]
  for label,suffix,_,_,_ in SPECS:
   if name.endswith('/'+suffix):
    if label in entries:raise ValueError('DUPLICATE_NAME')
    entries[label]=(name,h)
 if pos!=len(central) or len(entries)!=len(SPECS):raise ValueError('CENTRAL_ENTRY_MISSING')
 verified=[]
 for label,suffix,stem,start,end in SPECS:
  header=(WORK/(stem+'.headers')).read_text().lower();pattern=f'content-range: bytes {start}-{end}/{info["publisher_archive_bytes"]}'
  if pattern not in header or info['archive_etag'] not in header:raise ValueError('RANGE_HEADER_INVALID')
  name,h=entries[label];payload=(WORK/(stem+('.deflate' if label=='calibration-image' else '-range.bin'))).read_bytes()
  if len(payload)!=end-start+1:raise ValueError('RANGE_LENGTH')
  if label!='calibration-image':
   local=struct.unpack_from('<4s5H3L2H',payload)
   if local[0]!=b'PK\x03\x04' or local[3]!=h[4] or local[6]!=h[7] or local[7]!=h[8] or local[8]!=h[9] or payload[30:30+local[9]].decode()!=name:raise ValueError('LOCAL_IDENTITY')
   off=30+local[9]+local[10];compressed=payload[off:off+h[8]]
  else:compressed=payload
  if len(compressed)!=h[8]:raise ValueError('COMPRESSED_LENGTH')
  raw=zlib.decompress(compressed,-15)
  if len(raw)!=h[9] or zlib.crc32(raw)!=h[7]:raise ValueError('MEMBER_CRC')
  verified.append((label,suffix,compressed,raw,{'label':label,'member':name,'range':[start,end],'compressed_bytes':len(compressed),'uncompressed_bytes':len(raw),'crc32':f'{h[7]:08x}','compressed_sha256':sha(compressed),'content_sha256':sha(raw)}))
 a.output.mkdir()
 for label,suffix,compressed,raw,_ in verified:
  (a.output/(label+'.deflate')).write_bytes(compressed);(a.output/suffix).write_bytes(raw)
 report={'status':'verified_selected_ranges','members':[v[4] for v in verified],'central_directory_sha256':sha(central),'script_sha256':sha(Path(__file__).read_bytes()),'publisher_archive_sha256_verified':False,'limitations':['selected ranges and CRC do not verify publisher archive digest or authenticity','calibration image and notes are source artifacts, not an independently calibrated DIC system','individual specimen data linkage remains unverified']}
 (a.output/'receipt.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if __name__=='__main__':main()
