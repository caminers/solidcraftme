#!/usr/bin/env python3
"""Compare Rust exact sufficient monotonicity screen with Python reference."""
import argparse,hashlib,json,random,runpy,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]; REF=ROOT/'scripts/screen-bracket-cell-injectivity.py'
def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--probe',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    if a.output.exists():raise ValueError('OUTPUT_EXISTS')
    m=runpy.run_path(str(REF));rng=random.Random(20261027);bits=m['BITS'];cases=[]
    for i in range(200):
        points=[]
        for x,y,z in bits:
            base=[x*16,y*20,z*24]
            if i%4==1:base[0]=-base[0]
            if i%4==2:base[2]=0
            if i%4==3:base[0]+=24*z
            points.append([v+rng.randrange(-2,3) for v in base])
        cases.append(points)
    mismatch=[];truth=[];reports=[]
    with tempfile.TemporaryDirectory(prefix='gendesign-cell-screen-') as tmp:
        for start in range(0,len(cases),20):
            chunk=cases[start:start+20];nodes=[p for cell in chunk for p in cell];cells=[list(range(i*8,(i+1)*8)) for i in range(len(chunk))];mesh={'nodes_m':nodes,'cells':cells};path=Path(tmp)/'mesh.json';path.write_text(json.dumps(mesh,separators=(',',':')))
            run=subprocess.run([str(a.probe),str(path)],capture_output=True,text=True,check=True,timeout=30);result=json.loads(run.stdout)
            if result['qualification']!='research_only_unqualified' or result['cells']!=len(chunk):raise ValueError('REPORT_SCOPE')
            actual=set(result['first_inconclusive_cells']);expected={i for i,cell in enumerate(chunk) if m['screen'](cell) is None}
            if actual!=expected or result['inconclusive_cells']!=len(expected):mismatch.append({'start':start,'actual':sorted(actual),'expected':sorted(expected)})
            truth.extend(i not in expected for i in range(len(chunk)));reports.append({'input_sha256':sha(path),'report_sha256':hashlib.sha256(run.stdout.encode()).hexdigest()})
    if mismatch:raise ValueError('SCREEN_MISMATCH '+str(mismatch))
    out={'status':'matched_synthetic_exact_reference','seed':20261027,'cells':len(cases),'certified':sum(truth),'inconclusive':len(truth)-sum(truth),'probe_sha256':sha(a.probe),'reference_sha256':sha(REF),'script_sha256':sha(Path(__file__)),'batches':reports,'limitations':['synthetic integer-coordinate cells only','shared method and Hex8 ordering; not an independent mathematical proof','does not test CAD or physical behavior']}
    with a.output.open('x') as f:json.dump(out,f,indent=2);f.write('\n')
    print(json.dumps({k:v for k,v in out.items() if k!='batches'},indent=2))
if __name__=='__main__':main()
