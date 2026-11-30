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
 field_path=child/'stress.manifest.json';original_field=field_path.read_bytes();field=json.loads(original_field);chunk_path=child/'stress-000000.bin';original_chunk=chunk_path.read_bytes();chunk=bytearray(original_chunk);x=struct.unpack_from('<d',chunk,0)[0];struct.pack_into('<d',chunk,0,x+1000.0);chunk_path.write_bytes(chunk);field['chunks'][0]['sha256']=sha(chunk);b=json.dumps(field,separators=(',',':')).encode();field_path.write_bytes(b);manifest['chunked_fields']['stress']['sha256']=sha(b);commit()
 bad=subprocess.run(args,capture_output=True,text=True);assert bad.returncode!=0 and 'MULTICASE_CONSTITUTIVE_MISMATCH' in bad.stderr,bad.stderr
 top_path.write_bytes(original_top);manifest_path.write_bytes(original_manifest);field_path.write_bytes(original_field);chunk_path.write_bytes(original_chunk);top=json.loads(original_top);manifest=json.loads(original_manifest)
 strain_path=child/'strain.manifest.json';original_strain=strain_path.read_bytes();strain=json.loads(original_strain);first=child/'strain-000000.bin';original_strain_chunk=first.read_bytes();assert len(strain['chunks'])==1 and len(original_strain_chunk)==8*48
 a,b=original_strain_chunk[:3*48],original_strain_chunk[3*48:];first.write_bytes(a);(child/'strain-000001.bin').write_bytes(b);strain['chunks']=[{'start_record':0,'record_count':3,'sha256':sha(a),'bytes':len(a)},{'start_record':3,'record_count':5,'sha256':sha(b),'bytes':len(b)}];encoded=json.dumps(strain,separators=(',',':')).encode();strain_path.write_bytes(encoded);manifest['chunked_fields']['strain']['sha256']=sha(encoded);commit()
 repacked=subprocess.run(args,capture_output=True,text=True);assert repacked.returncode==0,repacked.stderr
 top_path.write_bytes(original_top);manifest_path.write_bytes(original_manifest);strain_path.write_bytes(original_strain);first.write_bytes(original_strain_chunk);(child/'strain-000001.bin').unlink();top=json.loads(original_top);manifest=json.loads(original_manifest)
 def rewrite_field(name, chunk):
  path=child/(name+'.manifest.json');field=json.loads(path.read_bytes());(child/(name+'-000000.bin')).write_bytes(chunk);field['chunks'][0]['sha256']=sha(chunk);encoded=json.dumps(field,separators=(',',':')).encode();path.write_bytes(encoded);manifest['chunked_fields'][name]['sha256']=sha(encoded)
 stress_path=child/'stress.manifest.json';saved_stress=stress_path.read_bytes();stress_chunk=child/'stress-000000.bin';saved_stress_chunk=stress_chunk.read_bytes()
 altered_strain=bytearray(original_strain_chunk);struct.pack_into('<d',altered_strain,0,struct.unpack_from('<d',altered_strain,0)[0]+0.0001)
 altered_stress=bytearray(saved_stress_chunk)
 for i,delta in enumerate([240000.,80000.,80000.]):struct.pack_into('<d',altered_stress,i*8,struct.unpack_from('<d',altered_stress,i*8)[0]+delta)
 rewrite_field('strain',altered_strain);rewrite_field('stress',altered_stress);commit()
 bad=subprocess.run(args,capture_output=True,text=True);assert bad.returncode!=0 and 'MULTICASE_STRAIN_DISPLACEMENT_MISMATCH' in bad.stderr,bad.stderr
 top_path.write_bytes(original_top);manifest_path.write_bytes(original_manifest);strain_path.write_bytes(original_strain);first.write_bytes(original_strain_chunk);stress_path.write_bytes(saved_stress);stress_chunk.write_bytes(saved_stress_chunk);top=json.loads(original_top);manifest=json.loads(original_manifest)
 vals=[struct.unpack_from('<6d',original_strain_chunk,i*48) for i in range(8)];i,j=max(((a,b) for a in range(8) for b in range(a+1,8)),key=lambda pair:max(abs(x-y) for x,y in zip(vals[pair[0]],vals[pair[1]])));assert max(abs(x-y) for x,y in zip(vals[i],vals[j]))>1e-12
 for name,raw_field in [('strain',original_strain_chunk),('stress',saved_stress_chunk)]:
  swapped=bytearray(raw_field);swapped[i*48:(i+1)*48]=raw_field[j*48:(j+1)*48];swapped[j*48:(j+1)*48]=raw_field[i*48:(i+1)*48];rewrite_field(name,swapped)
 commit();bad=subprocess.run(args,capture_output=True,text=True);assert bad.returncode!=0 and 'MULTICASE_STRAIN_DISPLACEMENT_MISMATCH' in bad.stderr,bad.stderr
 top_path.write_bytes(original_top);manifest_path.write_bytes(original_manifest);strain_path.write_bytes(original_strain);first.write_bytes(original_strain_chunk);stress_path.write_bytes(saved_stress);stress_chunk.write_bytes(saved_stress_chunk);top=json.loads(original_top);manifest=json.loads(original_manifest)
 summary=json.loads(original_summary);summary['strain_energy_j']*=2;summary['energy_balance_error_j']=2*summary['strain_energy_j']-summary['applied_work_j']-summary['constraint_work_j'];encoded=json.dumps(summary,separators=(',',':')).encode();summary_path.write_bytes(encoded);manifest['summary_sha256']=sha(encoded);commit()
 bad=subprocess.run(args,capture_output=True,text=True);assert bad.returncode!=0 and 'MULTICASE_INTEGRATED_ENERGY_MISMATCH' in bad.stderr,bad.stderr
 top_path.write_bytes(original_top);manifest_path.write_bytes(original_manifest);summary_path.write_bytes(original_summary);top=json.loads(original_top);manifest=json.loads(original_manifest)
 # Forge zero displacement, strain, stress and reaction, with summaries
 # made consistent with each other and all hashes recomputed. Applied load remains.
 for name in ['displacement','reaction','strain','stress']:
  path=child/(name+'.manifest.json');field=json.loads(path.read_bytes());assert len(field['chunks'])==1
  chunk_path=child/(name+'-000000.bin');data=bytes(len(chunk_path.read_bytes()));chunk_path.write_bytes(data);field['chunks'][0]['sha256']=sha(data);encoded=json.dumps(field,separators=(',',':')).encode();path.write_bytes(encoded);manifest['chunked_fields'][name]['sha256']=sha(encoded)
 summary=json.loads(original_summary);summary.update({'force_imbalance_n':[100.,0.,0.],'moment_imbalance_nm':[0.,50.,-50.],'free_relative_residual':0.,'applied_work_j':0.,'constraint_work_j':0.,'strain_energy_j':0.,'energy_balance_error_j':0.});encoded=json.dumps(summary,separators=(',',':')).encode();summary_path.write_bytes(encoded);manifest['summary_sha256']=sha(encoded);commit()
 bad=subprocess.run(args,capture_output=True,text=True);assert bad.returncode!=0 and 'MULTICASE_INTEGRATED_RESIDUAL_MISMATCH' in bad.stderr,bad.stderr
 # The remaining legacy tampering trials need pristine fields again.
 subprocess.run([worker,inp,p/'clean'],check=True,capture_output=True)
 import shutil
 shutil.rmtree(out);shutil.copytree(p/'clean',out)
 top=json.loads(top_path.read_bytes());manifest=json.loads(manifest_path.read_bytes());original_top=top_path.read_bytes();original_manifest=manifest_path.read_bytes();original_summary=summary_path.read_bytes()
 summary=json.loads(original_summary);summary['force_imbalance_n'][0]=1.0;b=json.dumps(summary,separators=(',',':')).encode();summary_path.write_bytes(b);manifest['summary_sha256']=sha(b);commit()
 bad=subprocess.run(args,capture_output=True,text=True);assert bad.returncode!=0 and 'MULTICASE_EQUILIBRIUM_SUMMARY_MISMATCH' in bad.stderr,bad.stderr
 top_path.write_bytes(original_top);manifest_path.write_bytes(original_manifest);summary_path.write_bytes(original_summary);top=json.loads(original_top);manifest=json.loads(original_manifest)
 field_path=child/'reaction.manifest.json';field=json.loads(field_path.read_bytes());chunk_path=child/'reaction-000000.bin';chunk=bytearray(chunk_path.read_bytes());struct.pack_into('<d',chunk,1*24,1.0);chunk_path.write_bytes(chunk);field['chunks'][0]['sha256']=sha(chunk);b=json.dumps(field,separators=(',',':')).encode();field_path.write_bytes(b);manifest['chunked_fields']['reaction']['sha256']=sha(b);commit()
 bad=subprocess.run(args,capture_output=True,text=True);assert bad.returncode!=0 and 'MULTICASE_REACTION_INVALID' in bad.stderr,bad.stderr
 report={'passed':True,'synthetic_fixture':True,'original_verified':True,'rehash_energy_and_balance_refused':True,'rehash_consistent_zero_solution_refused':True,'rehashed_stress_refused':True,'paired_strain_stress_tampering_refused':True,'paired_record_reordering_refused':True,'different_chunk_boundaries_verified':True,'rehashed_false_summary_refused':True,'rehashed_unconstrained_reaction_refused':True,'worker_sha256':sha(worker.read_bytes()),'verifier_sha256':sha(verify.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['synthetic one-element case, no socket or desktop','same frozen input and retained field data, not independently computed reactions','does not establish solver correctness, qualified geometry or physical calibration']}
 (root/'outputs/stage2-benchmarks/research-integrated-energy-20261027.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
