#!/usr/bin/env python3
"""Check the reusable box diagnostic against brute force and a retained exact audit."""
import argparse,hashlib,json,random,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def sha(b):return hashlib.sha256(b).hexdigest()
def brute(nodes,cells):
    boxes=[[(min(nodes[v][k] for v in c),max(nodes[v][k] for v in c)) for k in range(3)] for c in cells]
    x=overlap=shared=nonshared=0
    for i in range(len(cells)):
        for j in range(i+1,len(cells)):
            if boxes[i][0][0]>boxes[j][0][1] or boxes[j][0][0]>boxes[i][0][1]:continue
            x+=1
            if any(boxes[i][k][0]>boxes[j][k][1] or boxes[j][k][0]>boxes[i][k][1] for k in (1,2)):continue
            overlap+=1
            if set(cells[i]) & set(cells[j]):shared+=1
            else:nonshared+=1
    return (x,overlap,shared,nonshared)
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--cli',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    if a.output.exists():raise ValueError('OUTPUT_EXISTS')
    cli=a.cli.resolve(strict=True);rng=random.Random(20261027);keys=['x_overlap_candidates','closed_box_overlap_pairs','shared_node_box_overlap_pairs','nonshared_box_overlap_pairs'];cases=[]
    with tempfile.TemporaryDirectory(prefix='nonshared-box-check-',dir=ROOT/'.work') as tmp:
        path=Path(tmp)/'mesh.json'
        for trial in range(25):
            nodes=[[rng.randrange(-10,11) for _ in range(3)] for _ in range(100)];cells=[rng.sample(range(100),8) for _ in range(60)]
            if trial%2==0:cells[1]=list(cells[0])
            raw=json.dumps({'nodes_m':nodes,'cells':cells},separators=(',',':')).encode();path.write_bytes(raw)
            run=subprocess.run([str(cli),'screen-nonshared-cell-boxes',str(path)],capture_output=True,text=True,timeout=30,check=True);v=json.loads(run.stdout)
            if tuple(v['result'][k] for k in keys)!=brute(nodes,cells) or v['input_sha256']!=sha(raw) or v['analysis_admitted'] is not False:raise ValueError('BRUTE_FORCE_MISMATCH')
            cases.append({'input_sha256':sha(raw),'report_sha256':sha(run.stdout.encode())})
    mesh=ROOT/'outputs/stage2-benchmarks/bracket-chord-expanded-trial-fixed-20261027/mesh.json';prior=ROOT/'outputs/stage2-benchmarks/bracket-exact-cell-aabb-20261027.json'
    run=subprocess.run([str(cli),'screen-nonshared-cell-boxes',str(mesh)],capture_output=True,text=True,timeout=120,check=True);v=json.loads(run.stdout);old=json.loads(prior.read_bytes());c=old['counts'];result=v['result']
    expected=(c['x_overlap_candidates'],c['closed_aabb_overlap_pairs'],c['shared_overlap'],c.get('nonshared_overlap',0))
    if tuple(result[k] for k in keys)!=expected or v['input_sha256']!=sha(mesh.read_bytes()):raise ValueError('BRACKET_AUDIT_MISMATCH')
    receipt={'status':'passed','qualification':'research_only_unqualified','cli_sha256':sha(cli.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'random_seed':20261027,'random_cases':cases,'bracket_mesh_sha256':sha(mesh.read_bytes()),'prior_exact_audit_sha256':sha(prior.read_bytes()),'bracket_result':result,'limitations':['same mesh and AABB criterion, no CAD or physical qualification','box overlap is inconclusive','shared-node contacts are not screened']}
    a.output.write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
if __name__=='__main__':main()
