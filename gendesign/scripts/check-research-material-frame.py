#!/usr/bin/env python3
"""Cross-check supplied material/build frame relation on a retained bundle."""
import hashlib,json,subprocess
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];BUNDLE=ROOT/'outputs/stage2-benchmarks/cuboid-orthotropic-refinement-20261027/bundle-8';CLI=ROOT/'target/debug/gendesign';OUT=ROOT/'outputs/stage2-benchmarks/research-material-build-frame-20261027.json'
sha=lambda data:hashlib.sha256(data).hexdigest()
if OUT.exists():raise ValueError('DESTINATION_EXISTS')
p=subprocess.run([str(CLI),'inspect-research-material',str(BUNDLE)],capture_output=True,text=True,timeout=120,check=True);report=json.loads(p.stdout);manifest_bytes=(BUNDLE/'manifest.json').read_bytes();manifest=json.loads(manifest_bytes);input_bytes=(BUNDLE/'blobs'/manifest['base_input_sha256']).read_bytes()
if sha(input_bytes)!=manifest['base_input_sha256'] or report['analysis_admitted'] is not False:raise ValueError('IDENTITY_OR_SCOPE')
data=json.loads(input_bytes);build=np.asarray(manifest['revision']['study']['build_rotation']);material=np.asarray(data['study']['material']['material_to_part']);frame=report['frame_comparison'];relative=np.asarray(frame['material_to_build'])
if not np.array_equal(build,np.asarray(frame['build_to_part'])) or not np.array_equal(material,np.asarray(frame['material_to_part'])):raise ValueError('FRAME_IDENTITY')
error=float(np.max(np.abs(relative-build.T@material)))
if not np.isfinite(error) or error>1e-12:raise ValueError('FRAME_COMPARISON')
receipt={'status':'passed','bundle_manifest_sha256':sha(manifest_bytes),'input_sha256':sha(input_bytes),'cli_sha256':sha(CLI.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'spec_sha256':sha((ROOT/'docs/benchmarks/stage-2-numerics.md').read_bytes()),'max_abs_error':error,'frame_comparison':frame,'limitations':['one synthetic bundle and supplied matrices','no physical raster or specimen-axis verification','no material applicability or production admission']}
with OUT.open('x') as f:json.dump(receipt,f,indent=2);f.write('\n')
print(json.dumps(receipt,indent=2))
