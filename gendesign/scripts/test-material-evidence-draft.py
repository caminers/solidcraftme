#!/usr/bin/env python3
"""Exercise material evidence claims with a synthetic calibration export."""
import csv,hashlib,json,os,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];CLI=ROOT/'target/debug/gendesign';EXAMPLE=ROOT/'target/debug/examples/calibration_prepared_intake';CAPTURE=ROOT/'outputs/stage1-acceptance-host/exact-export';PREP=ROOT/'scripts/prepare-calibration-intake.py'
def command(args,**kw):return subprocess.run([str(a) for a in args],capture_output=True,text=True,timeout=120,**kw)
with tempfile.TemporaryDirectory(prefix='material-claims-',dir=ROOT/'.work') as temp:
    root=Path(temp);(root/'raw').mkdir();raw=b'synthetic fixture, not a measurement\n';(root/'raw/sample.csv').write_bytes(raw)
    process=root/'process.json';p=command([CLI,'calibration-process',CAPTURE,process]);assert p.returncode==0,p.stderr
    with (ROOT/'calibration/starter/specimen-metadata-template.csv').open(newline='') as f:headers=next(csv.reader(f))
    row=dict.fromkeys(headers,'');row.update({'specimen_id':'synthetic','test_status':'measured','test_method':'synthetic fixture','raw_file_relative_path':'sample.csv','raw_file_sha256':hashlib.sha256(raw).hexdigest()})
    metadata=root/'metadata.csv'
    with metadata.open('w',newline='') as f:w=csv.DictWriter(f,fieldnames=headers);w.writeheader();w.writerow(row)
    package=root/'package';p=command(['python3',PREP,'--metadata',metadata,'--raw-root',root/'raw','--process',process,'--origin','converted_measurement_file','--source-title','synthetic','--output',package]);assert p.returncode==0,p.stderr
    export=root/'export';p=command([EXAMPLE,CAPTURE,package],env=dict(os.environ,GENDESIGN_TEST_CALIBRATION_EXPORT_COPY=str(export)));assert p.returncode==0,p.stderr
    manifest=json.loads((export/'manifest.json').read_bytes());digest=manifest['record']['receipt']['dataset']['digest'];dataset=json.loads((export/'blobs'/digest).read_bytes());specimen=dataset['specimens'][0]
    names=['e1','e2','e3','g12','g23','g31','nu12','nu23','nu31'];claims=[{'constant':name,'value':None,'basis':{'kind':'unknown'}} for name in names]
    draft={'schema_version':1,'dataset_id':dataset['dataset_id'],'dataset_sha256':digest,'process_sha256':dataset['process']['digest'],'constants':claims};path=root/'draft.json'
    def check(data):path.write_text(json.dumps(data));return command([CLI,'calibration-check-material-claims',export,path])
    p=check(draft);assert p.returncode==0,p.stderr;r=json.loads(p.stdout);assert r['tensor_status']=='incomplete_not_checked' and len(r['unknown_claims'])==9 and not r['analysis_admitted'] and r['captured_material_comparison']['status']=='captured_material_missing'
    measured={'kind':'measured','fits':[{'specimen_id':specimen['specimen_id'],'measurement_sha256':specimen['measurement']['digest'],'fit_sha256':'1'*64}]}
    draft['constants'][0]={'constant':'e1','value':2e9,'basis':measured};p=check(draft);assert p.returncode==0,p.stderr;r=json.loads(p.stdout);assert r['measured_claims']==['e1'] and len(r['unknown_claims'])==8
    for item in draft['constants'][1:]:item['value']=0.25 if item['constant'].startswith('nu') else (0.8e9 if item['constant'].startswith('g') else 2e9);item['basis']={'kind':'inferred','rationale':'synthetic assumption'}
    p=check(draft);assert p.returncode==0,p.stderr;assert json.loads(p.stdout)['tensor_status']=='positive_definite_checked'
    def rejected(change):
        value=json.loads(json.dumps(draft));change(value);p=check(value);assert p.returncode!=0,p.stdout
    rejected(lambda d:d.update(dataset_sha256='0'*64))
    rejected(lambda d:d['constants'][0]['basis']['fits'][0].update(measurement_sha256='0'*64))
    rejected(lambda d:d['constants'][0]['basis']['fits'].append(d['constants'][0]['basis']['fits'][0]))
    rejected(lambda d:d['constants'][1].update(constant='e1'))
    rejected(lambda d:d['constants'][1].update(basis={'kind':'unknown'}))
    rejected(lambda d:d['constants'][1].update(value=-1))
    rejected(lambda d:d['constants'][6].update(value=2.0))
    rejected(lambda d:d['constants'][1]['basis'].update(rationale=' '))
    print('Synthetic incomplete, measured/inferred, tensor and identity/refusal cases passed.')
