#!/usr/bin/env python3
"""Exercise synthetic multi-stream calibration intake and portable export."""
import argparse
import csv
import hashlib
import json
import os
import subprocess
import tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
CLI=ROOT/'target/debug/gendesign';HELPER=ROOT/'target/debug/examples/calibration_reference_lifecycle';CAPTURE=ROOT/'outputs/stage1-acceptance-host/exact-export';PREP=ROOT/'scripts/prepare-calibration-intake.py'
def sha(b):return hashlib.sha256(b).hexdigest()
def run(cmd,**kw):return subprocess.run(list(map(str,cmd)),capture_output=True,text=True,timeout=60,**kw)
def must(cmd,**kw):
    p=run(cmd,**kw)
    if p.returncode:raise ValueError(p.stderr)
    return p
def main():
    parser=argparse.ArgumentParser();parser.add_argument('--output',type=Path,required=True);a=parser.parse_args()
    if a.output.exists():raise ValueError('DESTINATION_EXISTS')
    with tempfile.TemporaryDirectory(prefix='multistream-',dir=ROOT/'.work') as d:
        root=Path(d);raw=root/'raw';raw.mkdir();primary=b'force,extension\n1,0.1\n2,0.2\n';optical=b'time,strain\n0,0\n1,0.01\n';(raw/'load.csv').write_bytes(primary);(raw/'optical.csv').write_bytes(optical)
        process=root/'process.json';must([CLI,'calibration-process',CAPTURE,process]);metadata=root/'metadata.csv'
        fields=['specimen_id','test_status','raw_file_relative_path','raw_file_sha256','test_method','length_m','width_m','thickness_m','mass_kg','age_seconds','test_temperature_k','relative_humidity_fraction','instrument_and_calibration','force_uncertainty_n','displacement_uncertainty_m']
        with metadata.open('w',newline='') as f:
            w=csv.DictWriter(f,fieldnames=fields);w.writeheader();row=dict.fromkeys(fields,'');row.update({'specimen_id':'sample','test_status':'measured','raw_file_relative_path':'load.csv','raw_file_sha256':sha(primary),'test_method':'synthetic'});w.writerow(row)
        provenance=root/'provenance.json';provenance.write_text('{"status":"synthetic"}');streams=root/'streams.json';decl={'specimen_label':'sample','channel':'optical_strain','raw_file_relative_path':'optical.csv','sha256':sha(optical),'origin':'converted_measurement_file','original_sha256':None};streams.write_text(json.dumps([decl]));intake=root/'intake'
        must(['python3',PREP,'--metadata',metadata,'--raw-root',raw,'--process',process,'--origin','converted_measurement_file','--source-title','synthetic','--provenance-json',provenance,'--streams-json',streams,'--output',intake])
        dataset=json.loads((intake/'dataset.json').read_bytes());assert dataset['schema_version']==3 and len(dataset['additional_streams'])==1
        checked=json.loads(must([CLI,'calibration-check',intake/'dataset.json',intake/'raw']).stdout);assert checked['additional_stream_count']==1 and checked['unique_raw_files']==2 and not checked['calibration_ready']
        bundle=root/'bundle';env=os.environ.copy();env['GENDESIGN_REFERENCE_EXPORT_DEST']=str(bundle);result=json.loads(must([HELPER,CAPTURE,intake/'dataset.json',intake/'raw',process,root/'state'],env=env).stdout);assert result['retained_bundle_verified'] and not result['calibration_ready']
        inspected=json.loads(must([CLI,'inspect-calibration-export',bundle]).stdout);assert inspected['additional_stream_count']==1 and (bundle/'blobs'/sha(optical)).read_bytes()==optical
        original=(intake/'dataset.json').read_bytes()
        for name,mutate in [('old_version',lambda x:x.update(schema_version=2)),('unknown_specimen',lambda x:x['additional_streams'][0].update(specimen_id='00000000-0000-0000-0000-000000000000')),('duplicate_channel',lambda x:x['additional_streams'].append(x['additional_streams'][0]))]:
            bad=json.loads(original);mutate(bad);f=root/(name+'.json');f.write_text(json.dumps(bad));assert run([CLI,'calibration-check',f,intake/'raw']).returncode!=0,name
        file=intake/'raw'/sha(optical);file.write_bytes(optical+b' ');assert run([CLI,'calibration-check',intake/'dataset.json',intake/'raw']).returncode!=0
        blob=bundle/'blobs'/sha(optical);blob.write_bytes(optical+b' ');assert run([CLI,'inspect-calibration-export',bundle]).returncode!=0
        decl['specimen_label']='wrong';streams.write_text(json.dumps([decl]));assert run(['python3',PREP,'--metadata',metadata,'--raw-root',raw,'--process',process,'--origin','converted_measurement_file','--source-title','synthetic','--streams-json',streams,'--output',root/'wrong']).returncode!=0
        report={'status':'passed','synthetic':True,'additional_stream_count':1,'separate_primary_and_optical_bytes_retained':True,'registration_reopen_and_export_verified':True,'old_version_wrong_specimen_duplicate_channel_and_corruption_refused':True,'manifest_sha256':sha(original),'optical_sha256':sha(optical),'cli_sha256':sha(CLI.read_bytes()),'helper_sha256':sha(HELPER.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['caller-provided associations and stream origins are unverified','no time synchronization, physical calibration, socket or desktop validation']}
        with a.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
        print('Synthetic multistream registration, export and refusals passed.')
if __name__=='__main__':main()
