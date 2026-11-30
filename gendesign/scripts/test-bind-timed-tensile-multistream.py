#!/usr/bin/env python3
"""Check synthetic timed tensile source, calibration and material-claim linkage."""
import argparse,csv,hashlib,json,os,shutil,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];CLI=ROOT/'target/debug/gendesign';EXAMPLE=ROOT/'target/debug/examples/calibration_prepared_intake';CAPTURE=ROOT/'outputs/stage1-acceptance-host/exact-export';BIND=ROOT/'scripts/bind-timed-tensile-to-calibration.py'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run(args,**kw):return subprocess.run(list(map(str,args)),capture_output=True,text=True,timeout=120,**kw)
def must(args,**kw):
 p=run(args,**kw)
 if p.returncode:raise ValueError(p.stderr[-2000:])
 return p
def main():
 parser=argparse.ArgumentParser();parser.add_argument('--output',type=Path,required=True);a=parser.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 with tempfile.TemporaryDirectory(prefix='timed-tensile-binding-',dir=ROOT/'.work') as d:
  p=Path(d);force=p/'force.csv';axial=p/'axial.csv';lateral=p/'lateral.csv';force.write_text('time_s,force_n\n0,0\n1,200\n2,400\n3,600\n');axial.write_text('time_s,axial_strain\n0,0\n1,.001\n2,.002\n3,.003\n');lateral.write_text('time_s,lateral_strain\n0,0\n1,-.00025\n2,-.0005\n3,-.00075\n');pair=p/'pairing';must(['python3',ROOT/'scripts/pair-timed-tensile-series.py','--force',force,'--axial-strain',axial,'--lateral-strain',lateral,'--same-clock-evidence','synthetic','--output',pair])
  mapping=p/'mapping.json';mapping.write_text(json.dumps({'specimen_id':'coupon','delimiter':',','axial_strain_column':'axial_strain','axial_strain_to_fraction':1,'force_column':'force_n','force_to_n':1,'transverse_strain_column':'lateral_strain','transverse_strain_to_fraction':1,'cross_section_m2':.0001,'sample_start':0,'sample_end':4,'normalization_notes':'synthetic'}));fit=p/'fit';must(['python3',ROOT/'scripts/timed-tensile-fit-package.py','prepare','--pairing',pair,'--mapping',mapping,'--cli',CLI,'--output',fit])
  process=p/'process.json';must([CLI,'calibration-process',CAPTURE,process]);metadata=p/'metadata.csv'
  with (ROOT/'calibration/starter/specimen-metadata-template.csv').open(newline='') as f:headers=next(csv.reader(f))
  row=dict.fromkeys(headers,'');row.update({'specimen_id':'coupon','test_status':'measured','test_method':'synthetic','raw_file_relative_path':'paired.csv','raw_file_sha256':sha(pair/'paired.csv')})
  with metadata.open('w',newline='') as f:w=csv.DictWriter(f,fieldnames=headers);w.writeheader();w.writerow(row)
  entries=[{'specimen_label':'coupon','channel':channel,'raw_file_relative_path':name,'sha256':sha(pair/name),'origin':'converted_measurement_file','original_sha256':None} for channel,name in [('tensile_force','force.csv'),('tensile_axial_strain','axial-strain.csv'),('tensile_lateral_strain','lateral-strain.csv')]];streams=p/'streams.json';provenance=p/'provenance.json';provenance.write_text('{"status":"synthetic"}')
  def prepare(name,items):
   streams.write_text(json.dumps(items));intake=p/(name+'-intake');must(['python3',ROOT/'scripts/prepare-calibration-intake.py','--provenance-json',provenance,'--streams-json',streams,'--metadata',metadata,'--raw-root',pair,'--process',process,'--origin','converted_measurement_file','--source-title','synthetic','--output',intake]);specimen=json.loads((intake/'dataset.json').read_bytes())['specimens'][0]['specimen_id'];export=p/(name+'-export');must([EXAMPLE,CAPTURE,intake],env=dict(os.environ,GENDESIGN_TEST_CALIBRATION_EXPORT_COPY=str(export)));return specimen,export
  specimen,export=prepare('good',entries);binding=p/'binding.json';base=['python3',BIND,'--calibration-export',export,'--timed-package',fit,'--cli',CLI,'--specimen-id',specimen];must(base+['--output',binding]);must(base+['--verify',binding]);data=json.loads(binding.read_bytes());assert data['calibration_ready'] is False and len(data['stream_evidence'])==3
  m=json.loads((export/'manifest.json').read_bytes());dataset_hash=m['record']['receipt']['dataset']['digest'];dataset=json.loads((export/'blobs'/dataset_hash).read_bytes());ref={'specimen_id':specimen,'measurement_sha256':sha(pair/'paired.csv'),'fit_sha256':sha(fit/'fit/fit.json')};names=['e1','e2','e3','g12','g23','g31','nu12','nu23','nu31'];claims=[{'constant':name,'value':None,'basis':{'kind':'unknown'}} for name in names]
  for index,value in [(0,2e9),(6,.25)]:claims[index]={'constant':names[index],'value':value,'basis':{'kind':'measured','fits':[ref]}}
  draft=p/'draft.json';doc={'schema_version':1,'dataset_id':dataset['dataset_id'],'dataset_sha256':dataset_hash,'process_sha256':dataset['process']['digest'],'constants':claims};draft.write_text(json.dumps(doc));index=p/'index.json';index.write_text(json.dumps({'schema_version':1,'fits':[{'fit_sha256':ref['fit_sha256'],'package':str(fit),'binding':str(binding),'package_kind':'timed_tensile'}]}));report=p/'claims.json';check=['python3',ROOT/'scripts/check-material-evidence-fits.py','--export',export,'--draft',draft,'--index',index,'--cli',CLI,'--output',report];must(check);checked=json.loads(report.read_bytes());assert len(checked['verified_claims'])==2 and all(c['references'][0]['package_kind']=='timed_tensile' and len(c['references'][0]['timed_stream_evidence'])==3 for c in checked['verified_claims'])
  claims[6]['value']=.3;draft.write_text(json.dumps(doc));bad=run(check[:-1]+[p/'wrong-value.json']);assert bad.returncode!=0 and 'CLAIM_FIT_MEAN_MISMATCH' in bad.stderr;claims[6]['value']=.25;draft.write_text(json.dumps(doc))
  bad_id,bad_export=prepare('missing',entries[:2]);bad=run(['python3',BIND,'--calibration-export',bad_export,'--timed-package',fit,'--cli',CLI,'--specimen-id',bad_id,'--output',p/'missing.json']);assert bad.returncode!=0 and 'TIMED_STREAM_ASSOCIATION_MISMATCH' in bad.stderr
  corrupt=p/'corrupt';shutil.copytree(export,corrupt);blob=corrupt/'blobs'/sha(force);blob.write_bytes(blob.read_bytes()+b' ');bad=run(['python3',BIND,'--calibration-export',corrupt,'--timed-package',fit,'--cli',CLI,'--specimen-id',specimen,'--output',p/'corrupt.json']);assert bad.returncode!=0
  receipt={'status':'passed','synthetic':True,'three_stream_binding_replayed':True,'e1_and_nu12_claims_replayed':True,'wrong_claim_missing_stream_and_corruption_refused':True,'binding':data,'claim_report_sha256':sha(report),'script_sha256':sha(Path(__file__)),'binder_sha256':sha(BIND),'checker_sha256':sha(ROOT/'scripts/check-material-evidence-fits.py'),'limitations':['synthetic caller-declared clock, specimen association and conversion','same-tool replay, not independent material or physical validation','no socket or desktop']}
  with a.output.open('x') as f:json.dump(receipt,f,indent=2,allow_nan=False);f.write('\n')
  print('Timed tensile binding and material-claim replay passed.')
if __name__=='__main__':main()
