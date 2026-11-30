#!/usr/bin/env python3
"""Run bounded, explicitly unqualified sensitivity on inferred elastic constants."""
import argparse,hashlib,json,math,resource,struct,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];CHAIN=ROOT/'scripts/check-material-analysis-chain.py';sha=lambda b:hashlib.sha256(b).hexdigest()
FIELDS={'e1':('young_moduli_pa',0),'e2':('young_moduli_pa',1),'e3':('young_moduli_pa',2),'g12':('shear_moduli_pa',0),'g23':('shear_moduli_pa',1),'g31':('shear_moduli_pa',2),'nu12':('poisson_ratios',0),'nu23':('poisson_ratios',1),'nu31':('poisson_ratios',2)}
def read(path,limit):
    if path.is_symlink() or not path.is_file():raise ValueError('NOT_REGULAR_FILE')
    with path.open('rb') as f:b=f.read(limit+1)
    if not b or len(b)>limit:raise ValueError('INPUT_SIZE_INVALID')
    return b
def command(args,timeout=300,preexec_fn=None):
    p=subprocess.run(list(map(str,args)),capture_output=True,text=True,timeout=timeout,preexec_fn=preexec_fn)
    if p.returncode:raise ValueError('CHECK_FAILED: '+p.stderr[-1200:])
    return p.stdout
def cap():resource.setrlimit(resource.RLIMIT_AS,(2*1024**3,2*1024**3))
def finite(x):return isinstance(x,(int,float)) and not isinstance(x,bool) and math.isfinite(x)
def main():
    p=argparse.ArgumentParser(description=__doc__)
    for n in ('export','draft','index','bundle','cli','probe','ranges','output'):p.add_argument('--'+n,type=Path,required=True)
    p.add_argument('--case',required=True);a=p.parse_args();cli=a.cli.resolve(strict=True);probe=a.probe.resolve(strict=True)
    if a.output.exists():raise ValueError('DESTINATION_EXISTS')
    ranges_bytes=read(a.ranges,65536);config=json.loads(ranges_bytes)
    if set(config)!={'schema_version','ranges'} or config['schema_version']!=1 or not isinstance(config['ranges'],list) or not 1<=len(config['ranges'])<=9:raise ValueError('RANGES_INVALID')
    draft_bytes=read(a.draft,2*1024*1024);draft=json.loads(draft_bytes);claims={v['constant']:v for v in draft['constants']}
    with tempfile.TemporaryDirectory(prefix='gendesign-sensitivity-') as td:
        chain_path=Path(td)/'chain.json';command(['python3',CHAIN,'--export',a.export,'--draft',a.draft,'--index',a.index,'--bundle',a.bundle,'--cli',cli,'--output',chain_path]);chain_bytes=read(chain_path,2*1024*1024);chain=json.loads(chain_bytes)
    manifest_bytes=read(a.bundle/'manifest.json',32*1024*1024);manifest=json.loads(manifest_bytes);input_hash=manifest['base_input_sha256'];input_bytes=read(a.bundle/'blobs'/input_hash,32*1024*1024)
    if sha(input_bytes)!=input_hash or chain['research_input_sha256']!=input_hash:raise ValueError('INPUT_IDENTITY_MISMATCH')
    study=json.loads(input_bytes)['study'];matches=[(i,c) for i,c in enumerate(study['cases']) if c['name']==a.case]
    if len(matches)!=1:raise ValueError('CASE_NOT_UNIQUE')
    index,case=matches[0];worker=a.bundle/'worker'/f'case-{index:03}';field=json.loads(read(worker/'displacement.manifest.json',2*1024*1024));old=[]
    for i,c in enumerate(field['chunks']):
        b=read(worker/f'displacement-{i:06}.bin',32*1024*1024)
        if sha(b)!=c['sha256'] or len(b)!=c['bytes'] or c['start_record']*3!=len(old):raise ValueError('FIELD_CORRUPT')
        old.extend(v[0] for v in struct.iter_unpack('<d',b))
    summary=json.loads(read(worker/'summary.json',2*1024*1024));old_work=summary['applied_work_j'];scale=math.hypot(*old)
    if not all(map(math.isfinite,old)) or not finite(old_work) or abs(old_work)<=1e-20 or not math.isfinite(scale) or scale<=1e-20:raise ValueError('BASELINE_SCALE_INVALID')
    seen=set();scenarios=[('baseline',None,None)]
    for item in config['ranges']:
        if set(item)!={'constant','low','high'}:raise ValueError('RANGE_INVALID')
        name=item['constant'];lo=item['low'];hi=item['high']
        if name not in FIELDS or name in seen or name not in claims or claims[name]['basis']['kind']!='inferred' or not finite(lo) or not finite(hi) or not lo<claims[name]['value']<hi:raise ValueError('RANGE_INVALID')
        seen.add(name);scenarios.extend([(name+'-low',name,lo),(name+'-high',name,hi)])
    a.output.mkdir();runs=[]
    for name,constant,value in scenarios:
        material=json.loads(json.dumps(study['material']))
        if constant is not None:
            key,pos=FIELDS[constant];material[key][pos]=value
        request={'mesh':study['mesh'],'material':material,'constraints':case['constraints'],'forces':case['forces']};request_bytes=(json.dumps(request,separators=(',',':'),allow_nan=False)+'\n').encode();inp=a.output/(name+'-input.json');out=a.output/(name+'-result.json');inp.write_bytes(request_bytes)
        try:command([probe,inp,out],timeout=180,preexec_fn=cap)
        except (ValueError,subprocess.TimeoutExpired) as e:
            (a.output/'failure.json').write_text(json.dumps({'status':'failed_or_refused','scenario':name,'error':str(e),'input_sha256':sha(request_bytes)},indent=2)+'\n');raise
        result_bytes=read(out,128*1024*1024);result=json.loads(result_bytes);u=[x for row in result['displacement_m'] for x in row];work=result['applied_work_j'];residual=result['free_relative_residual']
        if len(u)!=len(old) or not all(map(math.isfinite,u)) or not finite(work) or not finite(residual) or not 0<=residual<=1e-8:raise ValueError('SOLUTION_INVALID')
        change=math.hypot(*(x-y for x,y in zip(u,old)))/scale;work_change=(work-old_work)/abs(old_work)
        if not math.isfinite(change) or not math.isfinite(work_change):raise ValueError('RESPONSE_NONFINITE')
        if name=='baseline' and (change>1e-6 or abs(work_change)>1e-6 or not 0<=summary['free_relative_residual']<=1e-8):raise ValueError('BASELINE_MISMATCH')
        runs.append({'scenario':name,'constant':constant,'value':value,'input_sha256':sha(request_bytes),'result_sha256':sha(result_bytes),'displacement_relative_l2_change':change,'applied_work_relative_signed_change':work_change,'free_relative_residual':residual})
    report={'status':'completed_research_only','analysis_admitted':False,'case':a.case,'revision_id':chain['revision_id'],'research_bundle_manifest_sha256':sha(manifest_bytes),'research_input_sha256':input_hash,'material_chain_sha256':sha(chain_bytes),'ranges_sha256':sha(ranges_bytes),'probe_sha256':sha(read(probe,128*1024*1024)),'cli_sha256':sha(read(cli,128*1024*1024)),'script_sha256':sha(Path(__file__).read_bytes()),'process_address_space_limit_bytes':2*1024**3,'per_solve_timeout_seconds':180,'runs':runs,'limitations':['user-supplied ranges are not measured uncertainty bounds','same solver and unqualified mesh, boundary and material','one-at-a-time variations do not bound interactions or nonlinear effects','probe build provenance, physical axes and actual applicability not established']}
    (a.output/'receipt.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n');print(json.dumps(report,indent=2))
if __name__=='__main__':
    try:main()
    except (OSError,ValueError,KeyError,TypeError,OverflowError,subprocess.TimeoutExpired,json.JSONDecodeError) as e:raise SystemExit(f'Sensitivity failed: {e}')
