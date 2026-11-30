#!/usr/bin/env python3
"""Compare current research Hex8 worker to an external MFEM field reference."""
import argparse,hashlib,json,math,platform,statistics,subprocess,tempfile,time
from pathlib import Path
import numpy as np

ROOT=Path(__file__).resolve().parents[1]
RUN=ROOT/'outputs/stage2-benchmarks/current-cuboid-single-revision-20261027'
WORKER=ROOT/'target/release/gendesign-research-worker'
VERIFY=ROOT/'target/release/examples/verify_multicase'
MFEM=Path('/tmp/gendesign-mfem-cuboid-fields')
OUT=ROOT/'outputs/stage2-benchmarks/current-hex-backend-resources-with-work-20261027.json'
sha=lambda b:hashlib.sha256(b).hexdigest()
file_sha=lambda p:sha(p.read_bytes())
def line(v):return ' '.join(format(x,'.17g') if isinstance(x,float) else str(x) for x in v)+'\n'
def dynlibs(p):
    r=subprocess.run(['ldd',str(p)],capture_output=True,text=True,timeout=30)
    if r.returncode:raise RuntimeError('LDD_FAILED '+r.stderr)
    return sorted(line.strip().split(' => ')[0] for line in r.stdout.splitlines() if ' => ' in line)
def timed(argv,stamp):
    start=time.perf_counter();r=subprocess.run(['/usr/bin/time','-f','%M','-o',str(stamp),*map(str,argv)],capture_output=True,text=True,timeout=600);elapsed=time.perf_counter()-start
    if r.returncode:raise RuntimeError('BACKEND_FAILED '+r.stderr[-2000:])
    return r.stdout,{'wall_seconds':elapsed,'peak_rss_kib':int(stamp.read_text().strip())}
def field(root,name,count,width):
    manifest=json.loads((root/f'{name}.manifest.json').read_bytes());chunks=[];offset=0
    for i,c in enumerate(manifest['chunks']):
        b=(root/f'{name}-{i:06}.bin').read_bytes()
        if sha(b)!=c['sha256'] or len(b)!=c['bytes'] or c['start_record']!=offset:raise ValueError('FIELD_CORRUPT')
        x=np.frombuffer(b,dtype='<f8').reshape(-1,width);chunks.append(x);offset+=len(x)
    if offset!=count:raise ValueError('FIELD_COUNT')
    return np.concatenate(chunks)
def relative(a,b):
    if a.shape!=b.shape or not np.isfinite(a).all() or not np.isfinite(b).all():raise ValueError('FIELD_INVALID')
    norm=float(np.linalg.norm(b))
    if not math.isfinite(norm) or norm<=1e-20:raise ValueError('REFERENCE_SCALE')
    return float(np.linalg.norm(a-b)/norm)
def directory_bytes(path):return sum(p.stat().st_size for p in path.rglob('*') if p.is_file())

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--output',type=Path,default=OUT);args=parser.parse_args()
    if args.output.exists() or args.output.is_symlink():raise ValueError('OUTPUT_EXISTS')
    identities={str(p):file_sha(p) for p in (WORKER,VERIFY,MFEM)}
    records=[];ident=None
    with tempfile.TemporaryDirectory(dir=ROOT/'.work',prefix='hex-backend-') as temp:
        temp=Path(temp)
        for n in (8,32):
            bundle=RUN/f'bundle-{n}';manifest=json.loads((bundle/'manifest.json').read_bytes());revision=manifest['revision'];current=[revision['revision_id'],revision['source']['digest'],revision['surface']['digest'],revision['face_map']['digest']]
            if ident is None:ident=current
            if current!=ident:raise ValueError('REVISION_MISMATCH')
            inp=(bundle/'blobs'/manifest['base_input_sha256']).read_bytes()
            if sha(inp)!=manifest['base_input_sha256']:raise ValueError('INPUT_HASH')
            study=json.loads(inp)['study'];mesh=study['mesh'];cases=study['cases'];nodes=mesh['nodes_m'];cells=mesh['cells']
            if len(cases)!=1 or len(cells)!=n**3:raise ValueError('CASE_SCOPE')
            case=cases[0];constraints=case['constraints'];forces=case['forces']
            expected={'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[.8e9]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}
            if study['material']!=expected:raise ValueError('MATERIAL_MISMATCH')
            path=temp/f'{n}.json';path.write_bytes(inp);mfile=temp/f'{n}.in';mfile.write_text(''.join([f'{len(nodes)} {len(cells)} {len(constraints)} {len(forces)}\n']+[line(x) for x in nodes]+[line(x) for x in cells]+[line([x['node'],x['axis'],x['displacement_m']]) for x in constraints]+[line([x['node'],*x['force_n']]) for x in forces]))
            for i in range(3):
                out=temp/f'{n}-{i}-worker';disp=temp/f'{n}-{i}-mfem-displacement';fields=temp/f'{n}-{i}-mfem-fields';run={}
                entries=[('worker',[WORKER,path,out]),('mfem',[MFEM,mfile,disp,fields])]
                if i%2:entries.reverse()
                for name,command in entries:
                    stdout,measure=timed(command,temp/f'{n}-{i}-{name}.time');run[name]=measure
                    if name=='mfem':mfem_summary=json.loads(stdout)
                verified,verification=timed([VERIFY,out,path,sha(inp)],temp/f'{n}-{i}-verify.time')
                run['worker_verification']=verification
                run['worker_plus_verification_wall_seconds']=run['worker']['wall_seconds']+verification['wall_seconds']
                receipt=json.loads(verified)
                if receipt.get('status')!='verified_research_study_not_published' or receipt.get('qualification')!='research_only_unqualified':raise ValueError('VERIFY_SCOPE')
                child=out/'case-000';summary=json.loads((child/'summary.json').read_bytes());u=field(child,'displacement',len(nodes),3);strain=field(child,'strain',len(cells)*8,6);stress=field(child,'stress',len(cells)*8,6)
                ref_u=np.fromstring(disp.read_text(),sep=' ').reshape(-1,3);ref=np.fromstring(fields.read_text(),sep=' ').reshape(-1,12)
                mfem_work=mfem_summary['applied_work_j'];worker_work=summary['applied_work_j']
                if not math.isfinite(mfem_work) or not math.isfinite(worker_work) or abs(mfem_work)<=1e-20:raise ValueError('WORK_REFERENCE_SCALE')
                metrics={'displacement':relative(u,ref_u),'strain':relative(strain,ref[:,:6]),'stress':relative(stress,ref[:,6:]),'work':abs(worker_work-mfem_work)/abs(mfem_work),'worker_residual':summary['free_relative_residual'],'mfem_residual':mfem_summary['free_relative_residual']}
                if any(metrics[k]>1e-6 for k in ('displacement','strain','stress','work')) or any(not math.isfinite(metrics[k]) or metrics[k]>1e-8 for k in ('worker_residual','mfem_residual')):raise ValueError('NUMERICAL_COMPARISON_FAILED')
                run.update({'n':n,'trial':i,'order':[x[0] for x in entries],'metrics':metrics,'worker_output_bytes':directory_bytes(out),'mfem_output_bytes':disp.stat().st_size+fields.stat().st_size,'worker_input_sha256':sha(inp),'mfem_input_sha256':file_sha(mfile),'verified_case':receipt['cases'][0]['case_id']})
                records.append(run)
    summary={str(n):{name:{'median_wall_seconds':statistics.median(r[name]['wall_seconds'] for r in records if r['n']==n),'median_peak_rss_kib':statistics.median(r[name]['peak_rss_kib'] for r in records if r['n']==n)} for name in ('worker','mfem')} for n in (8,32)}
    if any(file_sha(Path(p))!=digest for p,digest in identities.items()):raise ValueError('EXECUTABLE_CHANGED')
    for n in (8,32):
        selected=[r for r in records if r['n']==n]
        summary[str(n)]['worker_verification']={'median_wall_seconds':statistics.median(r['worker_verification']['wall_seconds'] for r in selected),'median_peak_rss_kib':statistics.median(r['worker_verification']['peak_rss_kib'] for r in selected)}
        summary[str(n)]['worker_plus_verification_median_wall_seconds']=statistics.median(r['worker_plus_verification_wall_seconds'] for r in selected)
    report={'status':'passed','revision_id':ident[0],'runs':records,'summary':summary,'worker_sha256':file_sha(WORKER),'verifier_sha256':file_sha(VERIFY),'mfem_executable_sha256':file_sha(MFEM),'worker_bytes':WORKER.stat().st_size,'mfem_executable_bytes':MFEM.stat().st_size,'worker_dynamic_libraries':dynlibs(WORKER),'mfem_dynamic_libraries':dynlibs(MFEM),'mfem_library_sha256':file_sha(Path('/tmp/stage2-mfem-build/libmfem.a')),'mfem_archive_sha256':file_sha(Path('/tmp/stage2-mfem-4.10.tar.gz')),'mfem_reference_source_sha256':file_sha(ROOT/'benchmarks/mfem_cuboid_fields.cpp'),'script_sha256':file_sha(Path(__file__)),'platform':platform.platform(),'limitations':['same mesh, loads and synthetic isotropic material','worker binary artifacts and MFEM decimal output have different formats and I/O costs','worker verification is timed separately; MFEM has no comparable portable-result verifier in this experiment','single host, three runs per size and uncontrolled background load','MFEM binary build provenance is not independently established','no packaging, broad platform, CAD or physical qualification']}
    with args.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
    print(json.dumps(report,indent=2))
if __name__=='__main__':main()
