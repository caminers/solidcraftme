#!/usr/bin/env python3
"""Screen embedded slice-file labels without interpreting proprietary toolpaths."""
import argparse,gzip,hashlib,io,json,re,zipfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'data/measurements/ultem-fortus-reference'
def sha(b):return hashlib.sha256(b).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 metadata=json.loads((BASE/'publisher-files.json').read_bytes());rows=[]
 for part in range(1,4):
  raw=(BASE/f'cmb-d638-{part}of3.zip').read_bytes();publisher=next(x for x in metadata if x['filename']==f'CMB ASTM D638_{part}of3.zip')
  if sha(raw)!=publisher['content_details']['sha256_hash'] or len(raw)!=publisher['size']:raise ValueError('PUBLISHER_MISMATCH')
  with zipfile.ZipFile(io.BytesIO(raw)) as z:
   for name in z.namelist():
    match=re.fullmatch(r'(\d+)_Solid_ASTM D638/(\d+)_Solid_ASTM D638\.sgm\.gz',name)
    if not match:continue
    if match[1]!=match[2]:raise ValueError('ARCHIVE_MEMBER_LABEL_MISMATCH')
    specimen=int(match[1]);compressed=z.read(name)
    with gzip.GzipFile(fileobj=io.BytesIO(compressed)) as f:uncompressed=f.read(1024*1024+1)
    if len(uncompressed)>1024*1024:raise ValueError('SLICE_SIZE_LIMIT')
    text=uncompressed.decode('utf8');file_records=[line for line in text.splitlines() if line.startswith('FILE(')]
    labels=[]
    for line in file_records:labels.extend(int(x) for x in re.findall(r'(\d+)_Solid_ASTM D638',line))
    distinct=sorted(set(labels));folder=f'{specimen}_Solid_ASTM D638/'
    cmb=z.read(folder+f'{specimen}_Solid_ASTM D638.cmb');sjb=z.read(folder+f'{specimen}_Solid_ASTM D638.sjb')
    own=str(specimen).encode()+b'_Solid_ASTM D638'
    rows.append({'specimen_folder_label':specimen,'slice_member':name,'compressed_sha256':sha(compressed),'uncompressed_sha256':sha(uncompressed),'embedded_file_record_count':len(file_records),'embedded_source_numeric_labels':distinct,'source_labels_match_folder':distinct==[specimen],'cmb_contains_folder_label':own in cmb,'job_contains_folder_label':own in sjb,'cmb_sha256':sha(cmb),'job_sha256':sha(sjb)})
 rows.sort(key=lambda x:x['specimen_folder_label'])
 if [r['specimen_folder_label'] for r in rows]!=list(range(1,19)):raise ValueError('SPECIMEN_SET_INCOMPLETE')
 report={'status':'lineage_discrepancy_unresolved','specimens':rows,'folder_source_label_matches':sum(r['source_labels_match_folder'] for r in rows),'archive_metadata_sha256':sha((BASE/'publisher-files.json').read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['embedded FILE paths may refer to reused or copied source geometry, not specimen or execution identity','numeric filename references alone do not prove a mismatch in physical samples','CMB toolpath not decoded and build files not executed','no authentic executed-job record, recipe qualification or material-axis calibration']}
 with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps({'specimens':len(rows),'folder_source_label_matches':report['folder_source_label_matches'],'status':report['status']},indent=2))
if __name__=='__main__':main()
