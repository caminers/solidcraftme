#!/usr/bin/env python3
"""Retain the selected publisher DIC image ZIP after bounded streaming verification."""
import argparse,hashlib,json,os,struct,tempfile,zipfile,zlib
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];DATA=ROOT/'data/measurements/abs-prime-aon3d-reference';WORK=ROOT/'.work'
NAME='Data repository/5-Dog-bone tensile testing/2-DIC/2-DIC raw images/DB-I-1.zip'
START=1767098936;END=5417650907

def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--receipt',type=Path,required=True);a=p.parse_args()
 if a.output.exists() or a.receipt.exists():raise ValueError('DESTINATION_EXISTS')
 info=json.loads((DATA/'source.json').read_bytes());central=(DATA/'archive-central-directory.bin').read_bytes()
 if hashlib.sha256(central).hexdigest()!=info['stored_files']['archive-central-directory.bin']:raise ValueError('CENTRAL_DIGEST')
 pos=0;found=[]
 for _ in range(info['central_entry_count']):
  h=struct.unpack_from('<4s6H3L5H2L',central,pos)
  if h[0]!=b'PK\x01\x02':raise ValueError('CENTRAL_INVALID')
  name=central[pos+46:pos+46+h[10]].decode();pos+=46+h[10]+h[11]+h[12]
  if name==NAME:found.append(h)
 if pos!=len(central) or len(found)!=1:raise ValueError('CENTRAL_ENTRY_MISSING')
 h=found[0];head=(WORK/'abs-prime-images-head.bin').read_bytes();local=struct.unpack_from('<4s5H3L2H',head)
 if local[0]!=b'PK\x03\x04' or local[3]!=h[4] or local[6]!=h[7] or local[7]!=h[8] or local[8]!=h[9] or head[30:30+local[9]].decode()!=NAME or h[16]+30+local[9]+local[10]!=START or END-START+1!=h[8]:raise ValueError('LOCAL_HEADER_INVALID')
 response=(WORK/'abs-prime-images.headers').read_text().lower()
 if f'content-range: bytes {START}-{END}/{info["publisher_archive_bytes"]}' not in response or info['archive_etag'] not in response:raise ValueError('RANGE_RESPONSE_INVALID')
 compressed=WORK/'abs-prime-images.deflate'
 if compressed.stat().st_size!=h[8]:raise ValueError('COMPRESSED_LENGTH')
 digest_in=hashlib.sha256();digest_out=hashlib.sha256();crc=0;size=0;inflater=zlib.decompressobj(-15)
 with tempfile.NamedTemporaryFile(prefix='abs-dic-verified-',dir=WORK,delete=False) as f:
  tmp=Path(f.name)
  try:
   with compressed.open('rb') as src:
    while chunk:=src.read(1024*1024):
     digest_in.update(chunk);pending=chunk
     while pending:
      part=inflater.decompress(pending,1024*1024);pending=inflater.unconsumed_tail
      f.write(part);digest_out.update(part);crc=zlib.crc32(part,crc);size+=len(part)
      if size>h[9]:raise ValueError('IMAGE_ARCHIVE_SIZE_LIMIT')
      if inflater.unused_data:raise ValueError('COMPRESSED_TRAILING_DATA')
    part=inflater.flush();f.write(part);digest_out.update(part);crc=zlib.crc32(part,crc);size+=len(part)
   f.flush();os.fsync(f.fileno())
   if not inflater.eof or inflater.unused_data or size!=h[9] or crc!=h[7]:raise ValueError('IMAGE_ARCHIVE_CRC_OR_LENGTH')
   with zipfile.ZipFile(tmp) as nested:
    files=[i for i in nested.infolist() if not i.is_dir()]
    if not files:raise ValueError('IMAGE_ARCHIVE_EMPTY')
    extensions={Path(i.filename).suffix.lower() for i in files}
    counts={ext:sum(Path(i.filename).suffix.lower()==ext for i in files) for ext in sorted(extensions)}
   os.link(tmp,a.output)
  finally:tmp.unlink(missing_ok=True)
 report={'status':'retained','specimen_label_from_archive':'DB-I-1','archive_member':NAME,'compressed_bytes':h[8],'uncompressed_bytes':h[9],'compressed_sha256':digest_in.hexdigest(),'image_zip_sha256':digest_out.hexdigest(),'image_zip_crc32':f'{crc:08x}','zip_member_count':len(files),'zip_extension_counts':counts,'publisher_archive_sha256_verified':False,'script_sha256':hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),'limitations':['released TIFF images were converted from acquisition format according to authors notes','image ZIP bytes checked; individual image payloads not decoded or calibrated','specimen-to-workbook correspondence and synchronization not independently established','partial ranges do not verify full publisher archive digest or authenticity','single specimen, one orientation and recipe; no material qualification']}
 try:
  with a.receipt.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
 except Exception:
  a.output.unlink(missing_ok=True);raise
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
