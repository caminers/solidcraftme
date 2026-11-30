#!/usr/bin/env python3
"""Synthetic single-revision material evidence and research analysis chain."""
import csv,hashlib,json,os,shutil,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];CLI=ROOT/'target/debug/gendesign';BRIDGE=ROOT/'target/debug/examples/calibration_existing_research';CHAIN=ROOT/'scripts/check-material-analysis-chain.py'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
def run(args,**kw):return subprocess.run(list(map(str,args)),capture_output=True,text=True,timeout=240,**kw)
def must(args,**kw):
    result=run(args,**kw);assert result.returncode==0,result.stderr;return result
with tempfile.TemporaryDirectory(prefix='material-analysis-chain-',dir=ROOT/'.work') as td:
    p=Path(td).resolve();state=p/'state';bundle=p/'bundle';receipt=p/'research.json';env=dict(os.environ,GENDESIGN_TEST_SHARED_STATE=str(state),GENDESIGN_TEST_CAPTURE_MATERIAL='match',GENDESIGN_TEST_SERVICE_PATH=str(ROOT/'target/debug/examples/research_boundaries_worker'))
    must(['python3',ROOT/'scripts/test-cuboid-boundary-lifecycle.py','--bundle',bundle,'--receipt',receipt],env=env)
    revision=json.loads((bundle/'manifest.json').read_bytes())['revision'];process=p/'process.json';process.write_text(json.dumps(revision['study']['process_profile'],sort_keys=True,separators=(',',':')))
    raw=p/'raw';raw.mkdir();source=raw/'sample.csv';source.write_text('strain,force\n0,0\n.001,200\n.002,400\n.003,600\n')
    mapping=p/'fit-mapping.json';mapping.write_text(json.dumps({'specimen_id':'synthetic','delimiter':',','axial_strain_column':'strain','axial_strain_to_fraction':1,'force_column':'force','force_to_n':1,'transverse_strain_column':None,'transverse_strain_to_fraction':None,'cross_section_m2':0.0001,'sample_start':0,'sample_end':4,'normalization_notes':'synthetic'}));fit=p/'fit'
    must(['python3',ROOT/'scripts/tensile-fit-package.py','prepare','--csv',source,'--mapping',mapping,'--output',fit,'--cli',CLI])
    with (ROOT/'calibration/starter/specimen-metadata-template.csv').open(newline='') as f:headers=next(csv.reader(f))
    row=dict.fromkeys(headers,'');row.update({'specimen_id':'synthetic','test_status':'measured','test_method':'synthetic','raw_file_relative_path':source.name,'raw_file_sha256':sha(source)});metadata=p/'metadata.csv'
    with metadata.open('w',newline='') as f:w=csv.DictWriter(f,fieldnames=headers);w.writeheader();w.writerow(row)
    intake=p/'intake';must(['python3',ROOT/'scripts/prepare-calibration-intake.py','--metadata',metadata,'--raw-root',raw,'--process',process,'--origin','converted_measurement_file','--source-title','synthetic','--output',intake])
    export=p/'export';must([BRIDGE,state,bundle,intake,export]);manifest=json.loads((export/'manifest.json').read_bytes());dataset_hash=manifest['record']['receipt']['dataset']['digest'];dataset=json.loads((export/'blobs'/dataset_hash).read_bytes());specimen=dataset['specimens'][0];binding=p/'binding.json'
    must(['python3',ROOT/'scripts/bind-tensile-fit-to-calibration.py','--calibration-export',export,'--fit-package',fit,'--cli',CLI,'--specimen-id',specimen['specimen_id'],'--output',binding]);ref={'specimen_id':specimen['specimen_id'],'measurement_sha256':specimen['measurement']['digest'],'fit_sha256':sha(fit/'fit.json')}
    names=['e1','e2','e3','g12','g23','g31','nu12','nu23','nu31'];values=[2e9,2e9,2e9,8e8,8e8,8e8,.25,.25,.25];claims=[{'constant':n,'value':v,'basis':{'kind':'inferred','rationale':'synthetic fixture'}} for n,v in zip(names,values)];claims[0]['basis']={'kind':'measured','fits':[ref]}
    draft={'schema_version':1,'dataset_id':dataset['dataset_id'],'dataset_sha256':dataset_hash,'process_sha256':dataset['process']['digest'],'constants':claims};draftfile=p/'draft.json';draftfile.write_text(json.dumps(draft));index=p/'index.json';index.write_text(json.dumps({'schema_version':1,'fits':[{'fit_sha256':ref['fit_sha256'],'package':str(fit),'binding':str(binding)}]}));output=p/'result.json';base=['python3',CHAIN,'--export',export,'--draft',draftfile,'--index',index,'--bundle',bundle,'--cli',CLI,'--output',output]
    must(base);result=json.loads(output.read_bytes());assert result['revision_id']==revision['revision_id'] and not result['analysis_admitted'] and len(result['inferred_claims'])==8 and result['frame_comparison']['aligned_within_1e_minus_8'] is True;assert run(base).returncode!=0
    ranges=p/'ranges.json';ranges.write_text(json.dumps({'schema_version':1,'ranges':[{'constant':'g23','low':6e8,'high':1e9}]}));sensitivity=p/'sensitivity';probe=ROOT/'target/release/examples/hex_block_probe'
    sensitivity_args=['python3',ROOT/'scripts/sensitivity-inferred-material.py','--export',export,'--draft',draftfile,'--index',index,'--bundle',bundle,'--cli',CLI,'--probe',probe,'--ranges',ranges,'--case','service','--output',sensitivity]
    must(sensitivity_args);sr=json.loads((sensitivity/'receipt.json').read_bytes());assert len(sr['runs'])==3 and sr['runs'][1]['applied_work_relative_signed_change']>0 and sr['runs'][2]['applied_work_relative_signed_change']<0;assert run(sensitivity_args).returncode!=0
    if os.environ.get('GENDESIGN_TEST_CHAIN_KEEP'):
        keep=Path(os.environ['GENDESIGN_TEST_CHAIN_KEEP']).resolve();shutil.copytree(p,keep)
        retained_index=json.loads((keep/'index.json').read_bytes())
        for item in retained_index['fits']:
            for key in ('package','binding'):item[key]=str(keep/Path(item[key]).relative_to(p))
        (keep/'index-retained.json').write_text(json.dumps(retained_index))
        must(['python3',CHAIN,'--export',keep/'export','--draft',keep/'draft.json','--index',keep/'index-retained.json','--bundle',keep/'bundle','--cli',CLI,'--output',keep/'review-chain.json'])
        must(['python3',ROOT/'scripts/sensitivity-inferred-material.py','--export',keep/'export','--draft',keep/'draft.json','--index',keep/'index-retained.json','--bundle',keep/'bundle','--cli',CLI,'--probe',probe,'--ranges',keep/'ranges.json','--case','service','--output',keep/'review-sensitivity'])
    ranges.write_text(json.dumps({'schema_version':1,'ranges':[{'constant':'e1','low':1e9,'high':3e9}]}));bad=p/'bad-sensitivity';bad_args=sensitivity_args.copy();bad_args[-1]=bad;assert run(bad_args).returncode!=0 and not bad.exists()
    ranges.write_text(json.dumps({'schema_version':1,'ranges':[{'constant':'g23','low':-1,'high':1e9}]}));invalid=p/'invalid-tensor';invalid_args=sensitivity_args.copy();invalid_args[-1]=invalid;assert run(invalid_args).returncode!=0 and (invalid/'failure.json').exists() and not (invalid/'receipt.json').exists()
    output.unlink();draft['constants'][1]['value']=3e9;draftfile.write_text(json.dumps(draft));assert run(base).returncode!=0 and not output.exists();draft['constants'][1]['value']=2e9;draftfile.write_text(json.dumps(draft))
    wrong=ROOT/'outputs/stage2-benchmarks/material-card-match-preflight-bundle-20261027';bad=base.copy();bad[bad.index('--bundle')+1]=str(wrong);assert run(bad).returncode!=0 and not output.exists()
    (fit/'fit.json').write_text((fit/'fit.json').read_text()+' ');assert run(base).returncode!=0 and not output.exists()
    print('Same-revision synthetic material chain passed; mismatches and tampering refused.')
