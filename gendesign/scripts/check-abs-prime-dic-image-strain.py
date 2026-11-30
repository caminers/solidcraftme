#!/usr/bin/env python3
"""Exploratory held-out frame-to-workbook axial-strain consistency check."""
import argparse,hashlib,io,json,math,platform,zipfile
from pathlib import Path
import numpy as np
import openpyxl
import skimage
from PIL import Image
from skimage.registration import phase_cross_correlation
ROOT=Path(__file__).resolve().parents[1];DATA=ROOT/'data/measurements/abs-prime-aon3d-reference';INDICES=(20,40,60,80,120);CENTERS=(590,1460);X=1232;HALF=64;TOLERANCE=0.0005
def sha(path):
 h=hashlib.sha256()
 with path.open('rb') as f:
  while chunk:=f.read(1024*1024):h.update(chunk)
 return h.hexdigest()
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--images',type=Path,default=DATA/'db-i-1-converted-images.zip');a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 receipt=json.loads((DATA/'db-i-1-images-receipt.json').read_bytes());source=json.loads((DATA/'source.json').read_bytes());book=DATA/'dogbone-tensile-results-summary.xlsx'
 if sha(a.images)!=receipt['image_zip_sha256'] or sha(book)!=source['stored_files']['dogbone-tensile-results-summary.xlsx']:raise ValueError('SOURCE_DIGEST')
 wb=openpyxl.load_workbook(book,read_only=True,data_only=True);sheet=wb['DB-I-1']
 if sheet.cell(1,3).value!='Image index (Image index)' or sheet.cell(1,6).value!='Strain (Extensometer ID: 1)':raise ValueError('COLUMN_IDENTITY')
 values={}
 for row in sheet.iter_rows(min_row=3,max_col=6,values_only=True):
  index,strain=row[2],row[5]
  if index in (1,*INDICES):
   if index in values or not isinstance(strain,(int,float)) or not math.isfinite(strain):raise ValueError('WORKBOOK_INDEX_OR_STRAIN')
   values[index]=float(strain)
 if set(values)!={1,*INDICES}:raise ValueError('WORKBOOK_INDEX_MISSING')
 def read_frame(z,index):
  name=f'DB-I-1/B{index:05d}.tif';raw=z.read(name)
  with Image.open(io.BytesIO(raw)) as im:
   if im.size!=(2464,2056) or im.mode!='L':raise ValueError('FRAME_SHAPE')
   arr=np.asarray(im,dtype=np.float64)
  return arr,hashlib.sha256(raw).hexdigest()
 with zipfile.ZipFile(a.images) as z:
  first,base_hash=read_frame(z,1);results=[]
  for index in INDICES:
   image,image_hash=read_frame(z,index);displacements=[];errors=[]
   for y in CENTERS:
    region=(slice(y-HALF,y+HALF),slice(X-HALF,X+HALF))
    shift,error,_=phase_cross_correlation(first[region],image[region],upsample_factor=20,normalization=None)
    if not np.isfinite(shift).all() or not math.isfinite(float(error)):raise ValueError('CORRELATION_NONFINITE')
    displacements.append((-shift).tolist());errors.append(float(error))
   estimated=(displacements[1][0]-displacements[0][0])/(CENTERS[1]-CENTERS[0]);recorded=values[index]-values[1];difference=abs(estimated-recorded)
   results.append({'frame':index,'frame_sha256':image_hash,'vertical_and_horizontal_displacements_px':displacements,'phase_correlation_error':errors,'estimated_axial_strain':estimated,'workbook_relative_strain':recorded,'absolute_difference':difference,'within_exploratory_tolerance':difference<=TOLERANCE})
 report={'status':'passed' if all(x['within_exploratory_tolerance'] for x in results) else 'failed','specimen':'DB-I-1','baseline_frame':1,'baseline_sha256':base_hash,'images_sha256':receipt['image_zip_sha256'],'workbook_sha256':sha(book),'patch_centers_xy':[[X,y] for y in CENTERS],'patch_width_px':2*HALF,'pixel_separation':CENTERS[1]-CENTERS[0],'algorithm':'skimage phase_cross_correlation; unnormalized; upsample_factor=20','versions':{'python':platform.python_version(),'numpy':np.__version__,'scikit_image':skimage.__version__,'openpyxl':openpyxl.__version__},'frames':results,'absolute_tolerance':TOLERANCE,'script_sha256':sha(Path(__file__)),'limitations':['locations and method selected after exploratory frames; holdout frames share same specimen','same images as source DIC, not independent specimen or instrument validation','patch translation and 870-pixel separation approximate reported gauge; no independently calibrated scale or uncertainty','partial archive source not authenticated and acquisition originals not retained','single orientation does not establish orthotropic material or physical safety']}
 with a.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
 print(json.dumps(report,indent=2))
 if report['status']!='passed':raise SystemExit(1)
if __name__=='__main__':main()
