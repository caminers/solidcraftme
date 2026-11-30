#!/usr/bin/env python3
"""Cross-check Rust monotonic/P-matrix diagnostics against exact Python screens."""
import argparse,hashlib,json,random,runpy,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];MONO=ROOT/'scripts/screen-bracket-cell-injectivity.py';PMAT=ROOT/'scripts/screen-bracket-p-matrix-injectivity.py'
def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--probe',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    if a.output.exists():raise ValueError('OUTPUT_EXISTS')
    mono=runpy.run_path(str(MONO));pcheck=runpy.run_path(str(PMAT));rng=random.Random(20261027);bits=mono['BITS'];cases=[]
    for i in range(200):
        points=[]
        for x,y,z in bits:
            base=[x*16,y*20,z*24]
            if i%4==1:base[0]=-base[0]
            if i%4==2:base[2]=z*(16-24*x)
            if i%4==3:base[0]+=24*z
            points.append([v+rng.randrange(-2,3) for v in base])
        cases.append(points)
    counts={'monotonicity':0,'p_matrix':0,'inconclusive':0};batches=[]
    with tempfile.TemporaryDirectory(prefix='gendesign-p-matrix-') as tmp:
        for start in range(0,len(cases),20):
            chunk=cases[start:start+20];nodes=[p for cell in chunk for p in cell];cells=[list(range(i*8,(i+1)*8)) for i in range(len(chunk))];path=Path(tmp)/'mesh.json';path.write_text(json.dumps({'nodes_m':nodes,'cells':cells},separators=(',',':')))
            run=subprocess.run([str(a.probe),str(path),'--p-matrix'],capture_output=True,text=True,check=True,timeout=60);actual=json.loads(run.stdout);m=p=0;unresolved=[]
            for i,cell in enumerate(chunk):
                if mono['screen'](cell) is not None:m+=1
                elif pcheck['screen'](cell):p+=1
                else:unresolved.append(i)
            if (actual['monotonicity_certified_cells']!=m or actual['p_matrix_certified_cells']!=p or actual['inconclusive_cells']!=len(unresolved) or actual['first_inconclusive_cells']!=unresolved or actual['qualification']!='research_only_unqualified'):raise ValueError('CLASSIFICATION_MISMATCH')
            counts['monotonicity']+=m;counts['p_matrix']+=p;counts['inconclusive']+=len(unresolved);batches.append({'input_sha256':sha(path),'report_sha256':hashlib.sha256(run.stdout.encode()).hexdigest()})
    result={'status':'matched_exact_python_screens','cells':len(cases),'seed':20261027,'counts':counts,'probe_sha256':sha(a.probe),'monotonicity_reference_sha256':sha(MONO),'p_matrix_reference_sha256':sha(PMAT),'script_sha256':sha(Path(__file__)),'batches':batches,
      'limitations':['same criterion and Hex8 ordering; not independent proof','synthetic dyadic cells and nonadmitting diagnostics only','no inter-cell, CAD or physical qualification']}
    with a.output.open('x') as f:json.dump(result,f,indent=2);f.write('\n')
    print(json.dumps({k:v for k,v in result.items() if k!='batches'},indent=2))
if __name__=='__main__':main()
