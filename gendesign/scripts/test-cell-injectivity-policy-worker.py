#!/usr/bin/env python3
"""Exercise opt-in cell policy at worker and retained-result verification."""
import argparse,copy,hashlib,json,subprocess,tempfile
from pathlib import Path

def sha(b):return hashlib.sha256(b).hexdigest()
def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('bundle','worker','disabled-worker','verifier','output'):p.add_argument('--'+name,type=Path,required=True)
    a=p.parse_args()
    if a.output.exists():raise ValueError('OUTPUT_EXISTS')
    manifest=json.loads((a.bundle/'manifest.json').read_bytes());input_raw=(a.bundle/'blobs'/manifest['attempt_input_sha256']).read_bytes()
    if sha(input_raw)!=manifest['attempt_input_sha256']:raise ValueError('INPUT_DIGEST')
    data=json.loads(input_raw);data['mesh_screen_policy']={'schema_version':1,'near_node_tolerance_m':1e-9,'require_cell_injectivity':True};reports={}
    with tempfile.TemporaryDirectory(prefix='gendesign-cell-policy-') as tmp:
        root=Path(tmp)
        def run(label,request,worker,expected):
            path=root/(label+'.json');out=root/(label+'-out');raw=json.dumps(request,separators=(',',':'),allow_nan=False).encode();path.write_bytes(raw)
            proc=subprocess.run([str(worker.resolve()),str(path),str(out)],capture_output=True,text=True,timeout=120)
            if expected:
                if proc.returncode==0 or expected not in proc.stderr or (out/'manifest.json').exists():raise ValueError(label+': refusal mismatch '+proc.stderr)
                reports[label]={'input_sha256':sha(raw),'error':expected,'manifest_absent':True}
            else:
                if proc.returncode:raise ValueError(label+': '+proc.stderr)
                verify=subprocess.run([str(a.verifier.resolve()),str(out),str(path),sha(raw)],capture_output=True,text=True,timeout=120)
                if verify.returncode:raise ValueError('VERIFY_FAILED: '+verify.stderr)
                r=json.loads(verify.stdout)
                if r['qualification']!='research_only_unqualified' or r['status']!='verified_research_study_not_published':raise ValueError('VERIFY_SCOPE')
                reports[label]={'input_sha256':sha(raw),'manifest_sha256':sha((out/'manifest.json').read_bytes()),'verified':True}
        run('valid',data,a.worker,None)
        rotated=copy.deepcopy(data)
        rotated.pop('boundary_evidence',None)
        for v in rotated['study']['mesh']['nodes_m']:v[0],v[1]=-v[1],v[0]
        run('rotated_affine',rotated,a.worker,None)
        run('feature_disabled',data,a.disabled_worker,'RESEARCH_MESH_POLICY_FEATURE_DISABLED')
        folded=copy.deepcopy(data)
        for v in folded['study']['mesh']['nodes_m']:v[2]*=(2-300*v[0])
        run('folded',folded,a.worker,'RESEARCH_MESH_POLICY_CELL_INJECTIVITY_INCONCLUSIVE')
        null=copy.deepcopy(data);null['mesh_screen_policy']['require_cell_injectivity']=None
        run('null',null,a.worker,'invalid type')
    result={'status':'passed','qualification':'research_only_unqualified','source_attempt_sha256':manifest['attempt_input_sha256'],'worker_sha256':sha(a.worker.read_bytes()),'disabled_worker_sha256':sha(a.disabled_worker.read_bytes()),'verifier_sha256':sha(a.verifier.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'checks':reports,'limitations':['synthetic captured cube and material','direct worker and verifier, not socket or interactive desktop','cell injectivity is not mesh contact, CAD or physical qualification']}
    with a.output.open('x') as f:json.dump(result,f,indent=2);f.write('\n')
    print(json.dumps(result,indent=2))
if __name__=='__main__':main()
