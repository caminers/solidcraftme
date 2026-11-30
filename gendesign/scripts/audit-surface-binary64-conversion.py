#!/usr/bin/env python3
"""Compare IEEE-754 bit decoding with the shared dyadic converter for every input coordinate."""
import contextlib,hashlib,io,json,math,runpy,struct
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    base=runpy.run_path(str(ROOT/'scripts/estimate-surface-patch-upper.py'));helper=runpy.run_path(str(ROOT/'scripts/check-all-shared-exact.py'))
reader_path=OUT/'surface-source-reader-audit.json';reader=json.loads(reader_path.read_bytes());combined_path=OUT/'combined-resumed-surface-bounds.json';combined=json.loads(combined_path.read_bytes())
if reader['script_sha256']!=sha(ROOT/'scripts/audit-surface-source-readers.py') or reader['source_3mf_sha256']!=sha(base['SOURCE']) or reader['model_sha256']!=sha(base['mesh']['model']) or not reader['triangle_binary64_bits_match'] or not reader['quad_binary64_bits_match']:raise ValueError('reader audit mismatch')
if combined['source_sha256']!=reader['source_3mf_sha256'] or combined['mesh_model_sha256']!=reader['model_sha256']:raise ValueError('surface identity mismatch')
for direction,trial,audit in [('capture_to_mesh','whole-surface-exact-resumed-leaves.json','resumed-surface-leaf-coverage-audit.json'),('mesh_to_capture','whole-surface-exact-indexed-leaves.json','indexed-surface-leaf-coverage-audit.json')]:
    if combined[direction]['trial_sha256']!=sha(OUT/trial) or combined[direction]['audit_sha256']!=sha(OUT/audit):raise ValueError('bound audit identity mismatch')
def from_bits(bits,den):
    sign=-1 if bits>>63 else 1;exponent=(bits>>52)&0x7ff;fraction=bits&((1<<52)-1)
    if exponent==0x7ff:raise ValueError('nonfinite coordinate')
    mantissa=fraction if exponent==0 else (1<<52)|fraction
    exp=-1074 if exponent==0 else exponent-1075
    if mantissa==0:return 0
    shift=(den.bit_length()-1)+exp
    if shift>=0:return sign*(mantissa<<shift)
    divisor=1<<(-shift)
    if mantissa%divisor:raise ValueError('common denominator is insufficient')
    return sign*(mantissa//divisor)
def compare(points):
    integers,den=helper['integer_points'](points.tolist())
    if den<=0 or den&(den-1):raise ValueError('denominator not dyadic')
    bits=np.asarray(points,dtype='<f8').view('<u8').reshape(-1,3)
    for point,encoded in zip(integers,bits,strict=True):
        for actual,b in zip(point,encoded,strict=True):
            if actual!=from_bits(int(b),den):raise ValueError('integer conversion mismatch')
    return {'points':len(points),'coordinates':3*len(points),'common_denominator':str(den),'all_equal':True}
fixtures=np.array([[0.,-0.,math.nextafter(0.,1.)],[-math.nextafter(0.,1.),1.,-1.],[math.nextafter(1.,2.),2.**-1022,2.**1023]],dtype=float)
fixture=compare(fixtures)
for nonfinite in (float('inf'),float('-inf'),float('nan')):
    bits=struct.unpack('<Q',struct.pack('<d',nonfinite))[0]
    try:from_bits(bits,1)
    except ValueError:pass
    else:raise ValueError('nonfinite accepted')
both=np.concatenate([base['triangles'].reshape(-1,3),base['quads'].reshape(-1,3)]);result=compare(both)
report={'script_sha256':sha(Path(__file__)),'shared_converter_sha256':sha(ROOT/'scripts/check-all-shared-exact.py'),'source_reader_audit_sha256':sha(reader_path),'combined_bounds_sha256':sha(combined_path),'source_sha256':reader['source_3mf_sha256'],'mesh_model_sha256':reader['model_sha256'],'captured_triangle_points':base['triangles'].size//3,'mesh_quad_points':base['quads'].size//3,'fixture':fixture,'nonfinite_refused':True,'input':result,'qualification':'research_only_unqualified','limitations':['independent bit decoding but shared parsed binary64 arrays','reader cross-check shares assumed file format and Hex8 ordering','not exact CAD or geometry, boundary, injectivity or material qualification']}
(OUT/'surface-binary64-conversion-audit.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
