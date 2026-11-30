#!/usr/bin/env python3
"""Refuse self-consistently rehashed false summaries and free-DOF reactions."""
import hashlib,json,struct,subprocess,tempfile
from pathlib import Path
root=Path(__file__).resolve().parents[1]; build=Path('/tmp/gendesign-stage2-fresh-20261026/release');worker=build/'examples/experimental_multicase_direct';verify=build/'examples/verify_multicase';sha=lambda b:hashlib.sha256(b).hexdigest()
nodes=[[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]]
material={'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[.8e9]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}
case={'name':'load','constraints':[{'node':n,'axis':a,'displacement_m':0} for n in [0,3,4,7] for a in range(3)],'forces':[{'node':n,'force_n':[25,0,0]} for n in [1,2,5,6]]}
request={'schema_version':1,'revision_id':'equilibrium-integrity-fixture','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes,'cells':[[0,1,2,3,4,5,6,7]]},'material':material,'cases':[case]}}
raw=json.dumps(request,separators=(',',':')).encode()
with tempfile.TemporaryDirectory(prefix='gendesign-equilibrium-integrity-') as d:
 p=Path(d);inp=p/'input.json';inp.write_bytes(raw);out=p/'out';subprocess.run([worker,inp,out],check=True,capture_output=True)
 args=[verify,out,inp,sha(raw)];good=subprocess.run(args,capture_output=True,text=True);assert good.returncode==0,good.stderr
 top_path=out/'manifest.json';top=json.loads(top_path.read_bytes());child=out/top['cases'][0]['directory'];manifest_path=child/'manifest.json';manifest=json.loads(manifest_path.read_bytes());original_top=top_path.read_bytes();original_manifest=manifest_path.read_bytes();summary_path=child/'summary.json';original_summary=summary_path.read_bytes()
 def commit():
  b=json.dumps(manifest,separators=(',',':')).encode();manifest_path.write_bytes(b);top['cases'][0]['manifest_sha256']=sha(b);top_path.write_text(json.dumps(top,separators=(',',':')))
 summary=json.loads(original_summary);summary['force_imbalance_n'][0]=1.0;b=json.dumps(summary,separators=(',',':')).encode();summary_path.write_bytes(b);manifest['summary_sha256']=sha(b);commit()
 bad=subprocess.run(args,capture_output=True,text=True);assert bad.returncode!=0 and 'MULTICASE_EQUILIBRIUM_SUMMARY_MISMATCH' in bad.stderr,bad.stderr
 top_path.write_bytes(original_top);manifest_path.write_bytes(original_manifest);summary_path.write_bytes(original_summary);top=json.loads(original_top);manifest=json.loads(original_manifest)
 field_path=child/'reaction.manifest.json';original_field=field_path.read_bytes();field=json.loads(original_field);chunk_path=child/'reaction-000000.bin';original_chunk=chunk_path.read_bytes();chunk=bytearray(original_chunk);struct.pack_into('<d',chunk,1*24,1.0);chunk_path.write_bytes(chunk);field['chunks'][0]['sha256']=sha(chunk);b=json.dumps(field,separators=(',',':')).encode();field_path.write_bytes(b);manifest['chunked_fields']['reaction']['sha256']=sha(b);commit()
 bad=subprocess.run(args,capture_output=True,text=True);assert bad.returncode!=0 and 'MULTICASE_REACTION_INVALID' in bad.stderr,bad.stderr
 top_path.write_bytes(original_top);manifest_path.write_bytes(original_manifest);field_path.write_bytes(original_field);chunk_path.write_bytes(original_chunk);top=json.loads(original_top);manifest=json.loads(original_manifest)
 summary=json.loads(original_summary);summary['applied_work_j']=1.0;summary['energy_balance_error_j']=2*summary['strain_energy_j']-summary['applied_work_j']-summary['constraint_work_j'];b=json.dumps(summary,separators=(',',':')).encode();summary_path.write_bytes(b);manifest['summary_sha256']=sha(b);commit()
 bad=subprocess.run(args,capture_output=True,text=True);assert bad.returncode!=0 and 'MULTICASE_WORK_SUMMARY_MISMATCH' in bad.stderr,bad.stderr
 top_path.write_bytes(original_top);manifest_path.write_bytes(original_manifest);summary_path.write_bytes(original_summary);top=json.loads(original_top);manifest=json.loads(original_manifest)
 field_path=child/'displacement.manifest.json';field=json.loads(field_path.read_bytes());chunk_path=child/'displacement-000000.bin';chunk=bytearray(chunk_path.read_bytes());struct.pack_into('<d',chunk,0,0.01);chunk_path.write_bytes(chunk);field['chunks'][0]['sha256']=sha(chunk);b=json.dumps(field,separators=(',',':')).encode();field_path.write_bytes(b);manifest['chunked_fields']['displacement']['sha256']=sha(b);commit()
 bad=subprocess.run(args,capture_output=True,text=True);assert bad.returncode!=0 and 'MULTICASE_PRESCRIBED_DISPLACEMENT_MISMATCH' in bad.stderr,bad.stderr
 report={'passed':True,'synthetic_fixture':True,'original_verified':True,'rehashed_false_work_refused':True,'rehashed_prescribed_displacement_refused':True,'rehashed_false_summary_refused':True,'rehashed_unconstrained_reaction_refused':True,'worker_sha256':sha(worker.read_bytes()),'verifier_sha256':sha(verify.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['synthetic one-element case, no socket or desktop','same frozen input and retained field data, not independently computed reactions','does not establish solver correctness, qualified geometry or physical calibration']}
 (root/'outputs/stage2-benchmarks/research-work-integrity-20261027.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
