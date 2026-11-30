#!/usr/bin/env python3
"""Verify retained image ZIP bytes and compare filenames with workbook image indices."""
import argparse,hashlib,json,zipfile
from pathlib import Path
import openpyxl
ROOT=Path(__file__).resolve().parents[1];DATA=ROOT/'data/measurements/abs-prime-aon3d-reference'
def sha(path):
 h=hashlib.sha256()
 with path.open('rb') as f:
  while chunk:=f.read(1024*1024):h.update(chunk)
 return h.hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--images',type=Path,default=DATA/'db-i-1-converted-images.zip');p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 receipt=json.loads((DATA/'db-i-1-images-receipt.json').read_bytes());source=json.loads((DATA/'source.json').read_bytes());workbook=DATA/'dogbone-tensile-results-summary.xlsx'
 if sha(a.images)!=receipt['image_zip_sha256'] or sha(workbook)!=source['stored_files']['dogbone-tensile-results-summary.xlsx']:raise ValueError('SOURCE_DIGEST')
 with zipfile.ZipFile(a.images) as z:
  infos=[i for i in z.infolist() if not i.is_dir()];names=[i.filename for i in infos]
  if len(names)!=receipt['zip_member_count'] or len(set(names))!=len(names) or any(not n.startswith('DB-I-1/B') or not n.endswith('.tif') for n in names):raise ValueError('IMAGE_NAME_SCOPE')
  names=set(names)
 w=openpyxl.load_workbook(workbook,read_only=True,data_only=True);sheet=w['DB-I-1']
 if sheet.cell(1,3).value!='Image index (Image index)':raise ValueError('IMAGE_COLUMN')
 indices=[]
 for row in sheet.iter_rows(min_row=3,min_col=3,max_col=3,values_only=True):
  v=row[0]
  if isinstance(v,(int,float)) and not isinstance(v,bool):
   if v!=int(v) or v<1:raise ValueError('IMAGE_INDEX_INVALID')
   indices.append(int(v))
 if not indices or len(set(indices))!=len(indices):raise ValueError('IMAGE_INDEX_DUPLICATE')
 expected={f'DB-I-1/B{i:05d}.tif' for i in indices};missing=expected-names
 if missing:raise ValueError('REFERENCED_IMAGE_MISSING')
 result={'status':'passed','specimen_label':'DB-I-1','workbook_sha256':sha(workbook),'image_zip_sha256':receipt['image_zip_sha256'],'workbook_image_indices':len(indices),'minimum_index':min(indices),'maximum_index':max(indices),'referenced_filenames_found':len(expected),'zip_image_count':len(names),'unreferenced_image_count':len(names-expected),'image_payloads_decoded':False,'script_sha256':sha(Path(__file__)),'limitations':['matching labels and image indices are not proof of identity, synchronization, or correct DIC calculations','image contents and calibration not evaluated','provided TIFF images converted from acquisition format','one specimen and one orientation; not material qualification']}
 with a.output.open('x') as f:json.dump(result,f,indent=2,allow_nan=False);f.write('\n')
 print(json.dumps(result,indent=2))
if __name__=='__main__':main()
