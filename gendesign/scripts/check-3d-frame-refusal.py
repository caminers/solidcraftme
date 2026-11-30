#!/usr/bin/env python3
"""Retain and check reflected-frame refusal by both numerical implementations."""
import argparse,hashlib,importlib.util,json,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('frame_fixture',ROOT/'scripts/compare-3d-frame-mfem-fields.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
sha=lambda b:hashlib.sha256(b).hexdigest()
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--worker',type=Path,required=True);p.add_argument('--mfem',type=Path,required=True);p.add_argument('--artifact-dir',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists() or a.artifact_dir.exists():raise ValueError('DESTINATION_EXISTS')
 a.artifact_dir.mkdir();frame=[[-1,0,0],[0,1,0],[0,0,1]];request=m.fixture(2,frame);inp=a.artifact_dir/'input.json';inp.write_text(json.dumps(request,separators=(',',':')));rotation=a.artifact_dir/'rotation.txt';rotation.write_text('-1 0 0\n0 1 0\n0 0 1\n');worker_dir=a.artifact_dir/'worker-output'
 w=subprocess.run([str(a.worker),str(inp),str(worker_dir)],capture_output=True,text=True,timeout=120);(a.artifact_dir/'worker.stderr').write_text(w.stderr)
 mfem_in=ROOT/'outputs/stage2-benchmarks/3d-frame-x-final-artifacts-20261027/2-0.in';shout=a.artifact_dir/'mfem.displacement';fout=a.artifact_dir/'mfem.fields';f=subprocess.run([str(a.mfem),str(mfem_in),str(shout),str(fout),str(rotation)],capture_output=True,text=True,timeout=120);(a.artifact_dir/'mfem.stderr').write_text(f.stderr)
 if w.returncode==0 or 'FRAME_NOT_RIGHT_HANDED' not in w.stderr or (worker_dir/'manifest.json').exists() or f.returncode!=2 or shout.exists() or fout.exists():raise ValueError('REFUSAL_NOT_ESTABLISHED')
 report={'status':'passed','frame':frame,'determinant':-1,'input_sha256':sha(inp.read_bytes()),'rotation_sha256':sha(rotation.read_bytes()),'mfem_input_sha256':sha(mfem_in.read_bytes()),'worker_sha256':sha(a.worker.read_bytes()),'mfem_sha256':sha(a.mfem.read_bytes()),'worker_exit':w.returncode,'worker_stderr':w.stderr.strip(),'mfem_exit':f.returncode,'worker_partial_paths':sorted(str(p.relative_to(worker_dir)) for p in worker_dir.rglob('*')),'worker_manifest_absent':True,'mfem_output_absent':True,'script_sha256':sha(Path(__file__).read_bytes()),'fixture_script_sha256':sha((ROOT/'scripts/compare-3d-frame-mfem-fields.py').read_bytes()),'limitations':['refusal case only, not general invalid-input proof','worker leaves a partial directory; it is not a completed result','no CAD or physical validation']}
 with a.output.open('x') as out:json.dump(report,out,indent=2);out.write('\n')
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
