#!/usr/bin/env python3
"""Exercise explicit unverified frame and strain-rate intake using synthetic data."""
import csv
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PREP = ROOT/'scripts/prepare-calibration-intake.py'
CLI = ROOT/'target/debug/gendesign'
with tempfile.TemporaryDirectory(prefix='structured-calibration-') as temp:
    root = Path(temp); (root/'raw').mkdir()
    raw = b'synthetic,not a measurement\n'; (root/'raw'/'raw.csv').write_bytes(raw)
    (root/'process.json').write_text('{}')
    with (ROOT/'calibration/starter/specimen-metadata-template.csv').open(newline='') as f:
        headers = next(csv.reader(f))
    row = dict.fromkeys(headers, '')
    row.update(specimen_id='synthetic-1', test_status='measured', test_method='synthetic',
               raw_file_relative_path='raw.csv', raw_file_sha256=hashlib.sha256(raw).hexdigest(),
               strain_rate_per_s='0.002')
    frame = [0,-1,0,1,0,0,0,0,1]
    names = [f'specimen_to_material_{i}{j}' for i in range(1,4) for j in range(1,4)]
    row.update(dict(zip(names, map(str, frame))))
    def attempt(name, values, columns=headers):
        metadata = root/(name+'.csv')
        with metadata.open('w',newline='') as f:
            writer=csv.DictWriter(f, fieldnames=columns, extrasaction='ignore'); writer.writeheader(); writer.writerow(values)
        output=root/name
        p=subprocess.run(['python3',str(PREP),'--metadata',str(metadata),'--raw-root',str(root/'raw'),
                          '--process',str(root/'process.json'),'--origin','converted_measurement_file',
                          '--source-title','synthetic','--output',str(output)],capture_output=True,text=True)
        return p, output
    result, package=attempt('valid',row)
    assert result.returncode == 0, result.stderr
    s=json.loads((package/'dataset.json').read_text())['specimens'][0]
    assert s['specimen_to_material']==[frame[:3],frame[3:6],frame[6:]] and s['strain_rate_per_s']==0.002
    subprocess.run([str(CLI),'calibration-check',str(package/'dataset.json'),str(package/'raw')],check=True,capture_output=True)
    dataset=json.loads((package/'dataset.json').read_text())
    assert dataset['schema_version']==2 and dataset['mapping_scheme']=='gendesign_specimen_mapping_v2'
    for key, changed in [('strain_rate_per_s',0.003),('specimen_to_material',[[1,0,0],[0,1,0],[0,0,1]])]:
        modified=json.loads(json.dumps(dataset)); modified['specimens'][0][key]=changed
        candidate=root/(key+'.json'); candidate.write_text(json.dumps(modified))
        result=subprocess.run([str(CLI),'calibration-check',str(candidate),str(package/'raw')],capture_output=True,text=True)
        assert result.returncode!=0 and 'CALIBRATION_MAPPING_INVALID' in result.stderr
    altered=json.loads(json.dumps(dataset))
    meta=next(x for x in altered['supporting_documents'] if x['role']=='specimen_metadata_csv')
    mapping=next(x for x in altered['supporting_documents'] if x['role']=='specimen_label_mapping')
    changed_csv=(package/'raw'/meta['digest']).read_bytes().replace(b'0.002',b'0.003')
    assert changed_csv != (package/'raw'/meta['digest']).read_bytes()
    meta['digest']=hashlib.sha256(changed_csv).hexdigest(); meta['bytes']=len(changed_csv)
    (package/'raw'/meta['digest']).write_bytes(changed_csv)
    mapping_data=json.loads((package/'raw'/mapping['digest']).read_bytes());mapping_data['metadata_sha256']=meta['digest']
    mapping_bytes=(json.dumps(mapping_data,indent=2)+'\n').encode()
    mapping['digest']=hashlib.sha256(mapping_bytes).hexdigest();mapping['bytes']=len(mapping_bytes)
    (package/'raw'/mapping['digest']).write_bytes(mapping_bytes)
    # calibration-check requires exactly the referenced raw set.
    raw2=root/'altered-raw';raw2.mkdir()
    for digest in {s['measurement']['digest'] for s in altered['specimens']} | {d['digest'] for d in altered['supporting_documents']}:
        (raw2/digest).write_bytes((package/'raw'/digest).read_bytes())
    candidate=root/'altered-metadata.json';candidate.write_text(json.dumps(altered))
    result=subprocess.run([str(CLI),'calibration-check',str(candidate),str(raw2)],capture_output=True,text=True)
    assert result.returncode!=0 and 'CALIBRATION_MAPPING_INVALID' in result.stderr
    for name, change in [('partial',{names[0]:''}),('reflection',{names[1]:'1'}),('nonfinite',{names[0]:'NaN'}),('bad_rate',{'strain_rate_per_s':'0'})]:
        modified=row | change; result, output=attempt(name,modified)
        assert result.returncode != 0 and not output.exists(), (name,result.stderr)
    result, output=attempt('partial_headers',row,[h for h in headers if h != names[0]])
    assert result.returncode != 0 and not output.exists()
    legacy=[h for h in headers if h not in names and h!='strain_rate_per_s']
    result, output=attempt('legacy',row,legacy); assert result.returncode==0,result.stderr
    s=json.loads((output/'dataset.json').read_text())['specimens'][0]
    assert s['specimen_to_material'] is None and s['strain_rate_per_s'] is None
    assert json.loads((output/'dataset.json').read_text())['mapping_scheme']=='gendesign_specimen_mapping_v1'
    print('Synthetic frame and strain-rate intake, rejection cases and legacy metadata passed.')
