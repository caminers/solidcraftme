#!/usr/bin/env python3
"""Replay referenced pilot fits and compare their mean to an unverified material draft."""
import argparse,csv,hashlib,io,json,math,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
BIND={'tensile':ROOT/'scripts/bind-tensile-fit-to-calibration.py','shear':ROOT/'scripts/bind-shear-fit-to-calibration.py'}
TIMED_BIND=ROOT/'scripts/bind-timed-shear-to-calibration.py'
TIMED_TENSILE_BIND=ROOT/'scripts/bind-timed-tensile-to-calibration.py'
INTERPOLATED_TENSILE_BIND=ROOT/'scripts/bind-interpolated-tensile-to-calibration.py'
sha=lambda b:hashlib.sha256(b).hexdigest()
def read(path,limit):
    if path.is_symlink() or not path.is_file():raise ValueError('INPUT_NOT_REGULAR_FILE')
    with path.open('rb') as f: data=f.read(limit+1)
    if not data or len(data)>limit:raise ValueError('INPUT_SIZE_INVALID')
    return data
def command(args):
    result=subprocess.run(list(map(str,args)),capture_output=True,text=True,timeout=180)
    if result.returncode:raise ValueError('VERIFICATION_FAILED: '+result.stderr[-1000:])
    return result.stdout
def direction(value):
    if value is None:return None
    if not isinstance(value,list) or len(value)!=3 or any(not isinstance(x,(int,float)) or isinstance(x,bool) or not math.isfinite(x) for x in value):raise ValueError('DIRECTION_INVALID')
    if abs(math.hypot(*value)-1)>1e-8:raise ValueError('DIRECTION_NOT_UNIT')
    return value
def direction_status(constant,entry,specimen):
    axial=direction(entry.get('axial_direction_specimen'));lateral=direction(entry.get('lateral_direction_specimen'))
    if axial is not None and lateral is not None and abs(sum(x*y for x,y in zip(axial,lateral)))>1e-8:raise ValueError('TENSILE_DIRECTIONS_NOT_ORTHOGONAL')
    shear=direction(entry.get('shear_direction_specimen'));normal=direction(entry.get('shear_normal_specimen'))
    if shear is not None and normal is not None and abs(sum(x*y for x,y in zip(shear,normal)))>1e-8:raise ValueError('SHEAR_DIRECTIONS_NOT_ORTHOGONAL')
    frame=specimen['specimen_to_material']
    if constant.startswith('g'):
        if frame is None or shear is None or normal is None:return {'status':'shear_direction_unknown'}
        def transformed_shear(vector):return [sum(frame[i][j]*vector[j] for j in range(3)) for i in range(3)]
        s=transformed_shear(shear);n=transformed_shear(normal);axes=[int(constant[1])-1,int(constant[2])-1]
        def aligned_shear(vector,axis):return all(abs(abs(x)-1.0)<=1e-8 if i==axis else abs(x)<=1e-8 for i,x in enumerate(vector))
        if not ((aligned_shear(s,axes[0]) and aligned_shear(n,axes[1])) or (aligned_shear(s,axes[1]) and aligned_shear(n,axes[0]))):raise ValueError('SHEAR_DIRECTION_MISMATCH: '+constant)
        return {'status':'declared_shear_directions_aligned','shear_direction_material':s,'shear_normal_material':n}
    if frame is None or axial is None or (constant.startswith('nu') and lateral is None):return {'status':'direction_unknown'}
    def transformed(vector):return [sum(frame[i][j]*vector[j] for j in range(3)) for i in range(3)]
    def aligned(vector,axis):return all(abs(abs(x)-1.0)<=1e-8 if i==axis else abs(x)<=1e-8 for i,x in enumerate(vector))
    axial_material=transformed(axial);axial_axis=int(constant[2] if constant.startswith('nu') else constant[1])-1
    if not aligned(axial_material,axial_axis):raise ValueError('TENSILE_AXIAL_DIRECTION_MISMATCH: '+constant)
    lateral_material=None
    if constant.startswith('nu'):
        lateral_material=transformed(lateral);lateral_axis=int(constant[3])-1
        if not aligned(lateral_material,lateral_axis):raise ValueError('TENSILE_LATERAL_DIRECTION_MISMATCH: '+constant)
    return {'status':'declared_directions_aligned','axial_direction_material':axial_material,'lateral_direction_material':lateral_material}
def reported_batches(dataset,export):
    if not dataset.get('mapping_scheme'):return {}
    docs={d['role']:d for d in dataset.get('supporting_documents',[])}
    if not {'specimen_metadata_csv','specimen_label_mapping'}.issubset(docs):raise ValueError('BATCH_METADATA_MISSING')
    def doc(role):
        d=docs[role];b=read(export/'blobs'/d['digest'],2*1024*1024)
        if sha(b)!=d['digest'] or len(b)!=d['bytes']:raise ValueError('BATCH_METADATA_DIGEST')
        return b
    mapping=json.loads(doc('specimen_label_mapping'));raw=doc('specimen_metadata_csv')
    reader=csv.DictReader(io.StringIO(raw.decode('utf-8-sig'),newline=''))
    if not reader.fieldnames or len(reader.fieldnames)!=len(set(reader.fieldnames)) or 'specimen_id' not in reader.fieldnames:raise ValueError('BATCH_METADATA_INVALID')
    rows={}
    for row in reader:
        if None in row or any(v is None for v in row.values()):raise ValueError('BATCH_METADATA_INVALID')
        label=row['specimen_id'].strip()
        if label in rows:raise ValueError('BATCH_METADATA_INVALID')
        batch=row.get('print_batch','').strip()
        if len(batch)>256 or any(ord(c)<32 for c in batch):raise ValueError('BATCH_METADATA_INVALID')
        rows[label]=batch or None
    result={}
    for entry in mapping['specimens']:
        if entry['label'] not in rows or entry['specimen_id'] in result:raise ValueError('BATCH_METADATA_INVALID')
        result[entry['specimen_id']]=rows[entry['label']]
    return result
def require_replication(constant, references, minimum_specimens, minimum_batches, unique_measurements):
    # These are declared-data screens. Distinct bytes or batch labels do not prove independence.
    if minimum_specimens is not None and len(references) < minimum_specimens:
        raise ValueError('MEASURED_SPECIMEN_COUNT_INSUFFICIENT: '+constant)
    batches=[ref['reported_print_batch'] for ref in references]
    if minimum_batches is not None:
        if any(batch is None for batch in batches):raise ValueError('MEASURED_BATCH_UNKNOWN: '+constant)
        if len(set(batches)) < minimum_batches:raise ValueError('MEASURED_BATCH_COUNT_INSUFFICIENT: '+constant)
    digests=[ref['measurement_sha256'] for ref in references]
    if unique_measurements and len(set(digests)) != len(digests):
        raise ValueError('MEASURED_PRIMARY_DIGEST_REUSED: '+constant)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ('export','draft','index','cli','output'):parser.add_argument('--'+name,type=Path,required=True)
    parser.add_argument('--require-declared-directions',action='store_true',help='refuse measured claims with unknown specimen-to-material directions')
    parser.add_argument('--minimum-specimens',type=int,help='minimum declared specimens per measured constant')
    parser.add_argument('--minimum-print-batches',type=int,help='minimum distinct declared batches per measured constant; unknown batches are refused')
    parser.add_argument('--require-unique-primary-measurements',action='store_true',help='refuse repeated primary measurement hashes within a measured constant')
    a=parser.parse_args();cli=a.cli.resolve(strict=True)
    if any(value is not None and not 1<=value<=128 for value in (a.minimum_specimens,a.minimum_print_batches)):raise ValueError('REPLICATION_POLICY_INVALID')

    if a.output.exists():raise ValueError('DESTINATION_EXISTS')
    draft_bytes=read(a.draft,2*1024*1024);index_bytes=read(a.index,2*1024*1024)
    draft=json.loads(draft_bytes);index=json.loads(index_bytes)
    if set(index)!={'schema_version','fits'} or index['schema_version']!=1 or not isinstance(index['fits'],list) or len(index['fits'])>1152:raise ValueError('INDEX_INVALID')
    entries={}
    for item in index['fits']:
        required={'fit_sha256','package','binding'};optional={'axial_direction_specimen','lateral_direction_specimen','shear_direction_specimen','shear_normal_specimen','package_kind'}
        if not required.issubset(item) or not set(item).issubset(required|optional) or not all(isinstance(item[k],str) and item[k] for k in required):raise ValueError('INDEX_ENTRY_INVALID')
        if item.get('package_kind','standard') not in ('standard','timed_shear','timed_tensile','interpolated_tensile'):raise ValueError('INDEX_PACKAGE_KIND_INVALID')
        direction(item.get('axial_direction_specimen'));direction(item.get('lateral_direction_specimen'))
        direction(item.get('shear_direction_specimen'));direction(item.get('shear_normal_specimen'))
        key=item['fit_sha256']
        if key in entries:raise ValueError('DUPLICATE_INDEX_FIT')
        entries[key]=item
    checked=json.loads(command([cli,'calibration-check-material-claims',a.export,a.draft]))
    if checked['analysis_admitted'] is not False or checked['calibration_ready'] is not False:raise ValueError('DRAFT_SCOPE_INVALID')
    dataset_bytes=read(a.export/'blobs'/checked['dataset_sha256'],2*1024*1024)
    if sha(dataset_bytes)!=checked['dataset_sha256']:raise ValueError('DATASET_DIGEST_MISMATCH')
    dataset=json.loads(dataset_bytes);specimens={s['specimen_id']:s for s in dataset['specimens']};batches=reported_batches(dataset,a.export)
    used=set();summaries=[]
    for claim in draft['constants']:
        if claim['basis']['kind']!='measured':continue
        constant=claim['constant'];kind='shear' if constant.startswith('g') else 'tensile';values=[];references=[]
        for ref in claim['basis']['fits']:
            entry=entries.get(ref['fit_sha256'])
            if entry is None:raise ValueError('FIT_PACKAGE_MISSING')
            used.add(ref['fit_sha256']);package=Path(entry['package']);binding=Path(entry['binding'])
            package_kind=entry.get('package_kind','standard');streams=None;interpolation=None
            if package_kind in ('timed_shear','timed_tensile','interpolated_tensile'):
                if kind!=('shear' if package_kind=='timed_shear' else 'tensile') or dataset['schema_version']!=3:raise ValueError('TIMED_DATASET_OR_CLAIM_INVALID')
                timed_tool={'timed_shear':TIMED_BIND,'timed_tensile':TIMED_TENSILE_BIND,'interpolated_tensile':INTERPOLATED_TENSILE_BIND}[package_kind]
                command(['python3',timed_tool,'--calibration-export',a.export,'--timed-package',package,'--cli',cli,'--specimen-id',ref['specimen_id'],'--verify',binding])
                timed_binding=json.loads(read(binding,65536))
                if timed_binding['schema_version']!=(2 if package_kind=='timed_shear' else 1) or timed_binding['calibration_ready'] is not False:raise ValueError('TIMED_BINDING_SCOPE_INVALID')
                streams=timed_binding['stream_evidence'];fit_path=package/'fit'/'fit.json'
                if package_kind=='interpolated_tensile':interpolation={'maximum_gap_s':timed_binding['maximum_gap_s'],'interpolation_stats':timed_binding['interpolation_stats']}
            else:
                command(['python3',BIND[kind],'--calibration-export',a.export,'--fit-package',package,'--cli',cli,'--specimen-id',ref['specimen_id'],'--verify',binding]);fit_path=package/'fit.json'
            fit_bytes=read(fit_path,2*1024*1024);fit=json.loads(fit_bytes)
            if sha(fit_bytes)!=ref['fit_sha256'] or fit['source_sha256']!=ref['measurement_sha256'] or fit['qualification']!='unverified_pilot_fit':raise ValueError('FIT_IDENTITY_MISMATCH')
            if kind=='shear':
                if fit['mode']!=constant:raise ValueError('SHEAR_MODE_MISMATCH')
                value=fit['shear_modulus_pa']
            elif constant.startswith('e'):value=fit['young_modulus_pa']
            else:value=fit['poisson_ratio']
            if not isinstance(value,(int,float)) or isinstance(value,bool) or not math.isfinite(value):raise ValueError('FIT_VALUE_UNAVAILABLE')
            direction_result=direction_status(constant,entry,specimens[ref['specimen_id']])
            if a.require_declared_directions and direction_result['status'] in ('direction_unknown','shear_direction_unknown'):raise ValueError('MEASURED_DIRECTION_REQUIRED: '+constant)
            values.append(value);references.append({'specimen_id':ref['specimen_id'],'measurement_sha256':ref['measurement_sha256'],'reported_print_batch':batches.get(ref['specimen_id']),'fit_sha256':ref['fit_sha256'],'binding_sha256':sha(read(binding,65536)),'package_kind':package_kind,'timed_stream_evidence':streams,'interpolation':interpolation,'direction_check':direction_result})
        require_replication(constant,references,a.minimum_specimens,a.minimum_print_batches,a.require_unique_primary_measurements)
        mean=math.fsum(values)/len(values);actual=claim['value'];absolute=1e-12 if constant.startswith('nu') else 1e-6
        if not math.isfinite(mean) or abs(actual-mean)>absolute+1e-9*max(abs(actual),abs(mean)):raise ValueError('CLAIM_FIT_MEAN_MISMATCH: '+constant)
        deviation=math.hypot(*(v-mean for v in values))/math.sqrt(len(values)-1) if len(values)>1 else None
        if deviation is not None and not math.isfinite(deviation):raise ValueError('REPLICATE_VARIATION_OVERFLOW')
        batch_set=sorted({r['reported_print_batch'] for r in references if r['reported_print_batch'] is not None})
        raw_hashes=[r['measurement_sha256'] for r in references]
        summaries.append({'constant':constant,'sample_count':len(values),'mean':mean,'sample_standard_deviation':deviation,'standard_error_iid_assumption':deviation/math.sqrt(len(values)) if deviation is not None else None,'reported_print_batches':batch_set,'unknown_batch_count':sum(r['reported_print_batch'] is None for r in references),'unique_measurement_digests':len(set(raw_hashes)),'shared_measurement_digest':len(set(raw_hashes))<len(raw_hashes),'individual_values':values,'references':references})
    if not summaries:raise ValueError('NO_MEASURED_CLAIMS')
    if used!=set(entries):raise ValueError('INDEX_UNUSED_FITS')
    report={'schema_version':1,'status':'fit_replay_consistent_unverified','analysis_admitted':False,'calibration_ready':False,'draft_sha256':sha(draft_bytes),'index_sha256':sha(index_bytes),'dataset_sha256':draft['dataset_sha256'],'cli_sha256':sha(read(cli,128*1024*1024)),'script_sha256':sha(Path(__file__).read_bytes()),'verified_claims':summaries,'require_declared_directions':a.require_declared_directions,'replication_policy':{'minimum_specimens':a.minimum_specimens,'minimum_print_batches':a.minimum_print_batches,'require_unique_primary_measurements':a.require_unique_primary_measurements},'tolerance':{'relative':1e-9,'absolute_modulus_pa':1e-6,'absolute_poisson':1e-12,'direction_component':1e-8},'limitations':['same-tool replay is not independent validation or authentication','direction checks compare caller-supplied vectors and recorded frame; neither is physically verified','shear mode and direction vectors are caller-declared, not verified physically','interpolation may correlate fit samples, invalidating ordinary fit standard errors','batch labels are reported metadata; shared or different hashes do not establish independence','sample standard deviation and standard error exclude instrument, conversion, model and batch uncertainty','no inferred-value, process applicability, strength or physical calibration decision']}
    with a.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
    print('Fit packages replayed and claimed means match; physical evidence remains unverified.')
if __name__=='__main__':
    try:main()
    except (OSError,ValueError,KeyError,TypeError,OverflowError,UnicodeError,csv.Error,subprocess.TimeoutExpired,json.JSONDecodeError) as e:raise SystemExit(f'Material fit check failed: {e}')
