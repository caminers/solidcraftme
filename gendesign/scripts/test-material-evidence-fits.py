#!/usr/bin/env python3
"""Exercise material fit linkage using synthetic tensile and shear records."""
import csv,hashlib,json,os,subprocess,tempfile,importlib.util
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];CLI=ROOT/'target/debug/gendesign';EXAMPLE=ROOT/'target/debug/examples/calibration_prepared_intake';CAPTURE=ROOT/'outputs/stage1-acceptance-host/exact-export';CHECK=ROOT/'scripts/check-material-evidence-fits.py'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
def run(args,**kw):return subprocess.run(list(map(str,args)),capture_output=True,text=True,timeout=120,**kw)
def must(args,**kw):
    p=run(args,**kw);assert p.returncode==0,p.stderr;return p
spec=importlib.util.spec_from_file_location('fitcheck',CHECK);module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module)
rotated={'specimen_to_material':[[0,-1,0],[1,0,0],[0,0,1]]};directions={'axial_direction_specimen':[0,-1,0],'lateral_direction_specimen':[1,0,0]}
assert module.direction_status('nu12',directions,rotated)['status']=='declared_directions_aligned'
assert module.direction_status('e1',directions,{'specimen_to_material':None})['status']=='direction_unknown'
shear_directions={'shear_direction_specimen':[0,-1,0],'shear_normal_specimen':[1,0,0]}
assert module.direction_status('g12',shear_directions,rotated)['status']=='declared_shear_directions_aligned'
assert module.direction_status('g12',shear_directions,{'specimen_to_material':None})['status']=='shear_direction_unknown'
assert module.direction_status('g12',{},rotated)['status']=='shear_direction_unknown'
for wrong in ({'shear_direction_specimen':[0,0,1],'shear_normal_specimen':[1,0,0]}, {'shear_direction_specimen':[1,0,0],'shear_normal_specimen':[1,0,0]}):
    try:module.direction_status('g12',wrong,rotated)
    except ValueError:pass
    else:raise AssertionError('invalid shear axes accepted')
assert module.reported_batches({'mapping_scheme':None},ROOT)=={}
refs_for_screen=[{'reported_print_batch':'a','measurement_sha256':'a'*64},{'reported_print_batch':'b','measurement_sha256':'b'*64}]
module.require_replication('e1',refs_for_screen,2,2,True)
for refs, minimum, batches, unique, reason in [(refs_for_screen,3,None,False,'MEASURED_SPECIMEN_COUNT_INSUFFICIENT'), (refs_for_screen,None,3,False,'MEASURED_BATCH_COUNT_INSUFFICIENT'), ([refs_for_screen[0],{'reported_print_batch':None,'measurement_sha256':'b'*64}],None,1,False,'MEASURED_BATCH_UNKNOWN'), ([refs_for_screen[0],{'reported_print_batch':'b','measurement_sha256':'a'*64}],None,None,True,'MEASURED_PRIMARY_DIGEST_REUSED')]:
    try:module.require_replication('e1',refs,minimum,batches,unique)
    except ValueError as e:assert reason in str(e)
    else:raise AssertionError('replication policy accepted invalid declarations')

with tempfile.TemporaryDirectory(prefix='material-fits-',dir=ROOT/'.work') as td:
    p=Path(td);raw=p/'raw';raw.mkdir();tensile=raw/'tensile.csv';shear=raw/'shear.csv';tensile2=raw/'tensile2.csv'
    tensile.write_text('strain,force,lateral\n0,0,0\n.001,200,-.00025\n.002,400,-.0005\n.003,600,-.00075\n');shear.write_text('strain,stress\n0,0\n.001,1500000\n.002,3000000\n.003,4500000\n');tensile2.write_text('strain,force,lateral\n0,0,0\n.001,300,-.00025\n.002,600,-.0005\n.003,900,-.00075\n')
    maps=[{'specimen_id':'tensile','delimiter':',','axial_strain_column':'strain','axial_strain_to_fraction':1,'force_column':'force','force_to_n':1,'transverse_strain_column':'lateral','transverse_strain_to_fraction':1,'cross_section_m2':0.0001,'sample_start':0,'sample_end':4,'normalization_notes':'synthetic'}, {'specimen_id':'shear','mode':'g12','delimiter':',','shear_strain_column':'strain','shear_strain_to_fraction':1,'shear_stress_column':'stress','shear_stress_to_pa':1,'sample_start':0,'sample_end':4,'normalization_notes':'synthetic'}]
    maps.append(maps[0] | {'specimen_id':'tensile2'})
    packages=[]
    for i,(kind,source) in enumerate([('tensile',tensile),('shear',shear),('tensile',tensile2)]):
        mapping=p/f'mapping-{i}.json';mapping.write_text(json.dumps(maps[i]));package=p/f'fit-{i}';must(['python3',ROOT/f'scripts/{kind}-fit-package.py','prepare','--csv',source,'--mapping',mapping,'--output',package,'--cli',CLI]);packages.append(package)
    process=p/'process.json';must([CLI,'calibration-process',CAPTURE,process]);metadata=p/'metadata.csv'
    with (ROOT/'calibration/starter/specimen-metadata-template.csv').open(newline='') as f:headers=next(csv.reader(f))
    with metadata.open('w',newline='') as f:
        w=csv.DictWriter(f,fieldnames=headers);w.writeheader()
        for label,file in [('tensile',tensile),('shear',shear),('tensile2',tensile2)]:
            row=dict.fromkeys(headers,'');row.update({'specimen_id':label,'test_status':'measured','test_method':'synthetic','raw_file_relative_path':file.name,'raw_file_sha256':sha(file)})
            if label in ('tensile','tensile2'):row['print_batch']='batch-a' if label=='tensile' else 'batch-b'
            if label in ('tensile','shear'):
                for i in range(1,4):
                    for j in range(1,4):row[f'specimen_to_material_{i}{j}']='1' if i==j else '0'
            w.writerow(row)
    intake=p/'intake';must(['python3',ROOT/'scripts/prepare-calibration-intake.py','--metadata',metadata,'--raw-root',raw,'--process',process,'--origin','converted_measurement_file','--source-title','synthetic','--output',intake])
    export=p/'export';must([EXAMPLE,CAPTURE,intake],env=dict(os.environ,GENDESIGN_TEST_CALIBRATION_EXPORT_COPY=str(export)));manifest=json.loads((export/'manifest.json').read_bytes());dataset_hash=manifest['record']['receipt']['dataset']['digest'];dataset=json.loads((export/'blobs'/dataset_hash).read_bytes());bindings=[];refs=[]
    for i,kind in enumerate(('tensile','shear','tensile')):
        specimen=dataset['specimens'][i];binding=p/f'binding-{i}.json';must(['python3',ROOT/f'scripts/bind-{kind}-fit-to-calibration.py','--calibration-export',export,'--fit-package',packages[i],'--cli',CLI,'--specimen-id',specimen['specimen_id'],'--output',binding]);bindings.append(binding);refs.append({'specimen_id':specimen['specimen_id'],'measurement_sha256':specimen['measurement']['digest'],'fit_sha256':sha(packages[i]/'fit.json')})
    names=['e1','e2','e3','g12','g23','g31','nu12','nu23','nu31'];claims=[{'constant':n,'value':None,'basis':{'kind':'unknown'}} for n in names]
    for index,value,ref in [(0,2.5e9,[refs[0],refs[2]]),(3,1.5e9,[refs[1]]),(6,.25,[refs[0]])]:claims[index]={'constant':names[index],'value':value,'basis':{'kind':'measured','fits':ref}}
    draft={'schema_version':1,'dataset_id':dataset['dataset_id'],'dataset_sha256':dataset_hash,'process_sha256':dataset['process']['digest'],'constants':claims};draftfile=p/'draft.json';draftfile.write_text(json.dumps(draft));indexfile=p/'index.json';indexfile.write_text(json.dumps({'schema_version':1,'fits':[({'fit_sha256':refs[i]['fit_sha256'],'package':str(packages[i]),'binding':str(bindings[i])} | ({'axial_direction_specimen':[1,0,0],'lateral_direction_specimen':[0,1,0]} if i in (0,2) else {'shear_direction_specimen':[1,0,0],'shear_normal_specimen':[0,1,0]})) for i in range(3)]}));output=p/'result.json';base=['python3',CHECK,'--export',export,'--draft',draftfile,'--index',indexfile,'--cli',CLI,'--output',output]
    must(base);result=json.loads(output.read_bytes());assert len(result['verified_claims'])==3 and not result['calibration_ready'];summary=result['verified_claims'][0];assert summary['reported_print_batches']==['batch-a','batch-b'] and summary['unknown_batch_count']==0 and summary['unique_measurement_digests']==2 and not summary['shared_measurement_digest'];assert abs(summary['sample_standard_deviation']-707106781.1865475)<1 and abs(summary['standard_error_iid_assumption']-500000000)<1;assert result['verified_claims'][1]['sample_standard_deviation'] is None and result['verified_claims'][1]['unknown_batch_count']==1;assert result['verified_claims'][0]['references'][0]['direction_check']['status']=='declared_directions_aligned';assert result['verified_claims'][0]['references'][1]['direction_check']['status']=='direction_unknown';assert run(base).returncode!=0
    strict_output=p/'strict.json';strict=base[:-1]+[strict_output,'--require-declared-directions']
    unknown=run(strict);assert unknown.returncode!=0 and 'MEASURED_DIRECTION_REQUIRED: e1' in unknown.stderr and not strict_output.exists()
    original_draft=json.loads(draftfile.read_text());original_index=json.loads(indexfile.read_text())
    policy_draft=json.loads(json.dumps(original_draft));policy_index=json.loads(json.dumps(original_index))
    for i in (3,6):policy_draft['constants'][i]={'constant':names[i],'value':None,'basis':{'kind':'unknown'}}
    policy_index['fits']=[policy_index['fits'][0],policy_index['fits'][2]]
    draftfile.write_text(json.dumps(policy_draft));indexfile.write_text(json.dumps(policy_index))
    policy_output=p/'policy.json';policy=base[:-1]+[policy_output,'--minimum-specimens','2','--minimum-print-batches','2','--require-unique-primary-measurements']
    must(policy);pol=json.loads(policy_output.read_bytes());assert pol['replication_policy']=={'minimum_specimens':2,'minimum_print_batches':2,'require_unique_primary_measurements':True} and not pol['calibration_ready'] and not pol['analysis_admitted']
    policy_output.unlink()
    for extras,code in [(['--minimum-specimens','3'],'MEASURED_SPECIMEN_COUNT_INSUFFICIENT'),(['--minimum-print-batches','3'],'MEASURED_BATCH_COUNT_INSUFFICIENT'),(['--minimum-specimens','0'],'REPLICATION_POLICY_INVALID')]:
        result_policy=run(base[:-1]+[policy_output]+extras);assert result_policy.returncode and code in result_policy.stderr and not policy_output.exists()
    draftfile.write_text(json.dumps(original_draft));indexfile.write_text(json.dumps(original_index))

    strict_draft=json.loads(json.dumps(original_draft));strict_index=json.loads(json.dumps(original_index))
    strict_draft['constants'][0]['basis']['fits']=[refs[0]];strict_draft['constants'][0]['value']=2e9;strict_index['fits']=strict_index['fits'][:2]
    draftfile.write_text(json.dumps(strict_draft));indexfile.write_text(json.dumps(strict_index));must(strict)
    strict_result=json.loads(strict_output.read_bytes());assert strict_result['require_declared_directions'] is True and not strict_result['analysis_admitted'] and not strict_result['calibration_ready']
    draftfile.write_text(json.dumps(original_draft));indexfile.write_text(json.dumps(original_index))
    missing_batch=run(base[:-1]+[policy_output,'--minimum-print-batches','1']);assert missing_batch.returncode and 'MEASURED_BATCH_UNKNOWN: g12' in missing_batch.stderr and not policy_output.exists()
    assert result['verified_claims'][1]['references'][0]['direction_check']['status']=='declared_shear_directions_aligned'
    output.unlink();idx=json.loads(indexfile.read_text());idx['fits'][1]['shear_normal_specimen']=[0,0,1];indexfile.write_text(json.dumps(idx));bad=run(base);assert bad.returncode!=0 and 'SHEAR_DIRECTION_MISMATCH' in bad.stderr and not output.exists();idx['fits'][1]['shear_normal_specimen']=[0,1,0];idx['fits'][0]['axial_direction_specimen']=[0,1,0];idx['fits'][0]['lateral_direction_specimen']=[1,0,0];indexfile.write_text(json.dumps(idx));bad=run(base);assert bad.returncode!=0 and 'TENSILE_AXIAL_DIRECTION_MISMATCH' in bad.stderr and not output.exists();idx['fits'][0]['axial_direction_specimen']=[1,0,0];idx['fits'][0]['lateral_direction_specimen']=[0,0,1];indexfile.write_text(json.dumps(idx));bad=run(base);assert bad.returncode!=0 and 'TENSILE_LATERAL_DIRECTION_MISMATCH' in bad.stderr and not output.exists();idx['fits'][0]['lateral_direction_specimen']=[0,1,0];indexfile.write_text(json.dumps(idx));draft['constants'][0]['value']=4e9;draftfile.write_text(json.dumps(draft));assert run(base).returncode!=0 and not output.exists();draft['constants'][0]['value']=2.5e9
    draft['constants'][3]['constant']='g23';draft['constants'][4]['constant']='g12';draftfile.write_text(json.dumps(draft));assert run(base).returncode!=0 and not output.exists();draft['constants'][3]['constant']='g12';draft['constants'][4]['constant']='g23';draftfile.write_text(json.dumps(draft))
    fit=packages[0]/'fit.json';fit.write_text(fit.read_text()+' ');assert run(base).returncode!=0 and not output.exists()
    if os.environ.get('GENDESIGN_REPLICATION_TEST_RECEIPT'):
        report={'status':'passed','two_specimens_two_batches_and_unique_digests_passed':True,'insufficient_specimens_and_batches_refused':True,'unknown_batch_refused':True,'reused_primary_digest_refused':True,'invalid_policy_refused':True,'script_sha256':sha(Path(__file__)),'checker_sha256':sha(CHECK),'cli_sha256':sha(CLI),'analysis_admitted':False,'calibration_ready':False,'limitations':['synthetic measurements and caller-declared metadata','distinct labels and hashes do not prove independent manufacturing or measurements','no physical calibration or application qualification']}
        with Path(os.environ['GENDESIGN_REPLICATION_TEST_RECEIPT']).open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print('Synthetic fit replay, claimed means and mismatch/refusal checks passed.')
