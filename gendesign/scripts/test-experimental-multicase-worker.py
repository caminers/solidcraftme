#!/usr/bin/env python3
"""Exercise multi-case staging, identities, distinct results and failure fencing."""
import hashlib
import json
import math
import struct
import subprocess
import tempfile
from pathlib import Path
root=Path(__file__).resolve().parents[1]
coordinator=root/'target/debug/examples/experimental_multicase_worker'
worker=root/'target/debug/examples/experimental_hex_worker'
verifier=root/'target/debug/examples/verify_named_hex'
study_verifier=root/'target/debug/examples/verify_multicase'
study_importer=root/'target/debug/examples/import_multicase'
sha=lambda b:hashlib.sha256(b).hexdigest()
nodes=[[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]]
constraints=[{'node':i,'axis':axis,'displacement_m':0} for i in (0,3,4,7) for axis in range(3)]
forces=[{'node':i,'force_n':[25,0,0]} for i in (1,2,5,6)]
material={'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[0.8e9]*3,'poisson_ratios':[0.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}
cases=[{'name':'positive','constraints':constraints,'forces':forces}, {'name':'negative','constraints':constraints,'forces':[{'node':f['node'],'force_n':[-25,0,0]} for f in forces]}]
req={'schema_version':1,'revision_id':'research-fixture','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes,'cells':[[0,1,2,3,4,5,6,7]]},'material':material,'cases':cases}}
with tempfile.TemporaryDirectory(prefix='gendesign-multicase-') as td:
    temp=Path(td);inp=temp/'input.json';raw=json.dumps(req,separators=(',',':')).encode();inp.write_bytes(raw);dest=temp/'out'
    p=subprocess.run([coordinator,inp,dest,worker],capture_output=True,text=True,timeout=30);assert p.returncode==0,p.stderr
    top=json.loads((dest/'manifest.json').read_bytes());assert top['input_sha256']==sha(raw) and [c['name'] for c in top['cases']]==['positive','negative']
    study_args=[str(study_verifier),str(dest),str(inp),sha(raw)]
    v=subprocess.run(study_args,capture_output=True,text=True);assert v.returncode==0,v.stderr
    store=temp/'store';import_args=[str(study_importer),str(store),str(dest),str(inp),sha(raw)]
    staged=subprocess.run(import_args,capture_output=True,text=True);assert staged.returncode==0,staged.stderr
    receipt=json.loads(staged.stdout);artifacts=receipt['study_artifacts']+[a for c in receipt['cases'] for a in c['receipt']['artifacts']]
    assert len(receipt['cases'])==2 and len(artifacts)>10
    for a in artifacts:
        b=(store/a['digest']).read_bytes();assert sha(b)==a['digest'] and len(b)==a['bytes']
    wrong=study_args.copy();wrong[-1]='0'*64;assert subprocess.run(wrong,capture_output=True).returncode!=0
    original_top=(dest/'manifest.json').read_bytes();changed=json.loads(original_top);changed['cases'].reverse();(dest/'manifest.json').write_text(json.dumps(changed));assert subprocess.run(study_args,capture_output=True).returncode!=0;(dest/'manifest.json').write_bytes(original_top)
    changed=json.loads(original_top);changed['cases'][0]['directory']='../case-000';(dest/'manifest.json').write_text(json.dumps(changed));assert subprocess.run(study_args,capture_output=True).returncode!=0;(dest/'manifest.json').write_bytes(original_top)
    first_input=dest/top['cases'][0]['input_file'];original_child=first_input.read_bytes();altered=json.loads(original_child);altered['case']['forces'][0]['force_n'][0]+=1;bad=json.dumps(altered,separators=(',',':')).encode();first_input.write_bytes(bad);changed=json.loads(original_top);changed['cases'][0]['input_sha256']=sha(bad);(dest/'manifest.json').write_text(json.dumps(changed));assert subprocess.run(study_args,capture_output=True).returncode!=0;first_input.write_bytes(original_child);(dest/'manifest.json').write_bytes(original_top)
    vectors=[]
    for c in top['cases']:
        raw_manifest=(dest/c['directory']/'manifest.json').read_bytes();assert sha(raw_manifest)==c['manifest_sha256']
        child=json.loads(raw_manifest);assert child['input_sha256']==c['input_sha256']==sha((dest/c['input_file']).read_bytes())
        for name in ('displacement','reaction','strain','stress'):
            entry=child['chunked_fields'][name];field_bytes=(dest/c['directory']/entry['file']).read_bytes();assert sha(field_bytes)==entry['sha256']
            field=json.loads(field_bytes);assert field['case_id']==child['case_id']==c['name']
            for i, chunk in enumerate(field['chunks']):
                blob=(dest/c['directory']/f'{name}-{i:06}.bin').read_bytes();assert sha(blob)==chunk['sha256'] and len(blob)==chunk['bytes']
        field=json.loads((dest/c['directory']/'displacement.manifest.json').read_bytes());data=(dest/c['directory']/'displacement-000000.bin').read_bytes();assert sha(data)==field['chunks'][0]['sha256'];vectors.append(list(struct.unpack('<'+'d'*(len(data)//8),data)))
    for c in top['cases']:
        args=[str(verifier),str(dest/c['directory']),'research-fixture',c['input_sha256'],'1'*64,'2'*64,c['name']]
        checked=subprocess.run(args,capture_output=True,text=True);assert checked.returncode==0,checked.stderr
        wrong=args.copy();wrong[-1]='wrong-case';assert subprocess.run(wrong,capture_output=True).returncode!=0
        wrong=args.copy();wrong[3]='0'*64;assert subprocess.run(wrong,capture_output=True).returncode!=0
        chunk=dest/c['directory']/'stress-000000.bin';original=chunk.read_bytes();chunk.write_bytes(bytes([original[0]^1])+original[1:]);assert subprocess.run(args,capture_output=True).returncode!=0;assert subprocess.run(study_args,capture_output=True).returncode!=0;bad_store=temp/('bad-'+c['name']);bad_import=[str(study_importer),str(bad_store),str(dest),str(inp),sha(raw)];bad=subprocess.run(bad_import,capture_output=True,text=True);assert bad.returncode!=0 and not bad.stdout.strip();chunk.write_bytes(original)
    assert any(abs(x)>0 for x in vectors[0]);assert all(math.isclose(a,-b,rel_tol=1e-9,abs_tol=1e-18) for a,b in zip(*vectors))
    legacy=json.loads((dest/'case-000.input.json').read_text());legacy.pop('case_id');legacy_input=temp/'legacy.json';legacy_input.write_text(json.dumps(legacy));legacy_out=temp/'legacy';p=subprocess.run([worker,legacy_input,legacy_out],capture_output=True,text=True,timeout=30);assert p.returncode==0,p.stderr
    assert json.loads((legacy_out/'displacement.manifest.json').read_text())['case_id']=='experimental-case-1'
    assert subprocess.run([coordinator,inp,dest,worker],capture_output=True).returncode!=0
    req['study']['cases'][1]['constraints']=[];inp.write_text(json.dumps(req));failed=temp/'failed';p=subprocess.run([coordinator,inp,failed,worker],capture_output=True,text=True,timeout=30)
    assert p.returncode!=0 and (failed/'case-000'/'manifest.json').exists() and not (failed/'manifest.json').exists()
    req['study']['cases'][1]['name']='positive';inp.write_text(json.dumps(req));duplicate=temp/'duplicate';p=subprocess.run([coordinator,inp,duplicate,worker],capture_output=True,text=True,timeout=30)
    assert p.returncode!=0 and not duplicate.exists()
    receipt={'passed':True,'case_names_preserved':True,'all_field_manifests_and_chunks_hashed_with_case_ids':True,'named_verifier_rejects_wrong_identity_and_corruption':True,'study_verifier_rejects_wrong_frozen_hash_reordering_traversal_and_mutated_case':True,'study_artifacts_staged_and_digest_verified':True,'corrupt_study_has_no_success_receipt':True,'legacy_single_case_identity_preserved':True,'opposite_load_displacements_verified':True,'existing_destination_refused':True,'later_failure_has_no_study_manifest':True,'duplicate_names_refused_before_destination':True,'worker_sha256':sha(worker.read_bytes()),'coordinator_sha256':sha(coordinator.read_bytes()),'limitations':['single small synthetic fixture','content-addressed blobs staged without atomic database publication', 'no process-tree cancellation or service integration'],'qualification':'research_only_unqualified'}
    (root/'outputs/stage2-benchmarks/multicase-worker-evidence.json').write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
