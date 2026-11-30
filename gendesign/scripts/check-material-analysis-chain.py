#!/usr/bin/env python3
"""Check unverified fit claims, captured material and a research analysis share identities."""
import argparse,hashlib,json,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];FITS=ROOT/'scripts/check-material-evidence-fits.py';sha=lambda b:hashlib.sha256(b).hexdigest()
def read(path,limit):
    if path.is_symlink() or not path.is_file():raise ValueError('NOT_REGULAR_FILE')
    with path.open('rb') as f:b=f.read(limit+1)
    if not b or len(b)>limit:raise ValueError('INPUT_SIZE_INVALID')
    return b
def command(args):
    p=subprocess.run(list(map(str,args)),capture_output=True,text=True,timeout=300)
    if p.returncode:raise ValueError('CHECK_FAILED: '+p.stderr[-1200:])
    return p.stdout
def main():
    p=argparse.ArgumentParser(description=__doc__)
    for n in ('export','draft','index','bundle','cli','output'):p.add_argument('--'+n,type=Path,required=True)
    a=p.parse_args();cli=a.cli.resolve(strict=True)
    if a.output.exists():raise ValueError('DESTINATION_EXISTS')
    claims=json.loads(command([cli,'calibration-check-material-claims',a.export,a.draft]))
    if claims['analysis_admitted'] is not False or claims['captured_material_comparison']['status']!='values_match' or claims['tensor_status']!='positive_definite_checked':raise ValueError('DRAFT_OR_CAPTURED_CARD_NOT_MATCHED')
    research=json.loads(command([cli,'inspect-research-material',a.bundle]))
    if research['analysis_admitted'] is not False or research['qualification']!='research_only_unqualified' or research['material_comparison']['status']!='tensor_values_match':raise ValueError('RESEARCH_CARD_NOT_MATCHED')
    cal_bytes=read(a.export/'manifest.json',2*1024*1024);research_bytes=read(a.bundle/'manifest.json',32*1024*1024);cal=json.loads(cal_bytes);bundle=json.loads(research_bytes)
    if cal.get('schema_version',0)<2 or cal.get('revision')!=bundle.get('revision') or claims['revision_id']!=research['revision_id'] or claims['process_sha256']!=research['process_sha256'] or claims['captured_material_comparison']['captured_material_sha256']!=research['material_comparison']['captured_material_sha256']:
        raise ValueError('REVISION_PROCESS_OR_CARD_MISMATCH')
    with tempfile.TemporaryDirectory(prefix='gendesign-material-chain-') as td:
        result=Path(td)/'fit-check.json';command(['python3',FITS,'--export',a.export,'--draft',a.draft,'--index',a.index,'--cli',cli,'--output',result]);fit_bytes=read(result,2*1024*1024);fit=json.loads(fit_bytes)
    if fit['analysis_admitted'] is not False or fit['draft_sha256']!=claims['draft_sha256'] or fit['dataset_sha256']!=claims['dataset_sha256']:raise ValueError('FIT_REPORT_IDENTITY_MISMATCH')
    frame=research['frame_comparison']
    if frame['status']!='supplied_frame_comparison_only':raise ValueError('FRAME_COMPARISON_UNAVAILABLE')
    report={'status':'same_revision_material_values_and_fit_replay_consistent_unverified','analysis_admitted':False,'calibration_ready':False,'revision_id':research['revision_id'],'dataset_sha256':claims['dataset_sha256'],'process_sha256':claims['process_sha256'],'draft_sha256':claims['draft_sha256'],'captured_material_sha256':research['material_comparison']['captured_material_sha256'],'research_input_sha256':research['input_sha256'],'calibration_export_manifest_sha256':sha(cal_bytes),'research_bundle_manifest_sha256':sha(research_bytes),'fit_check_sha256':sha(fit_bytes),'fit_check':fit,'frame_comparison':frame,'inferred_claims':claims['inferred_claims'],'cli_sha256':sha(read(cli,128*1024*1024)),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['research-only; no production analysis admission','same-tool replay, no independent fit verification','frame comparison uses supplied matrices and does not verify physical axes','inferred constants, sample independence, uncertainty and physical applicability remain unverified','bundle hashes provide integrity not authentication; concurrent changes unsupported']}
    with a.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
    print('Research material, captured card and fitted claims agree for one revision; physical applicability remains unverified.')
if __name__=='__main__':
    try:main()
    except (OSError,ValueError,KeyError,TypeError,subprocess.TimeoutExpired,json.JSONDecodeError) as e:raise SystemExit(f'Material chain check failed: {e}')
