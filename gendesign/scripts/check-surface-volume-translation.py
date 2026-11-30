#!/usr/bin/env python3
"""Check captured tagged surface volume against decimal arithmetic under translation."""
import argparse
import decimal
import hashlib
import json
import re
import subprocess
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

decimal.getcontext().prec = 50
D=decimal.Decimal
ROOT=Path(__file__).resolve().parents[1]
SOURCE=ROOT/'outputs/stage1-acceptance-host/exact-export/engineering-surface.3mf'
OUT=ROOT/'outputs/stage2-benchmarks/surface-volume-translation.json'
def sha(data):return hashlib.sha256(data).hexdigest()
def reference(xml):
    root=ET.fromstring(xml); ns={'c':'http://schemas.microsoft.com/3dmanufacturing/core/2015/02'}
    obj=next(o for o in root.findall('./c:resources/c:object',ns) if o.attrib['id']=='2')
    nodes=[[D(v.attrib[a])*D('0.001') for a in 'xyz'] for v in obj.findall('./c:mesh/c:vertices/c:vertex',ns)]
    faces=[[int(t.attrib[a]) for a in ('v1','v2','v3')] for t in obj.findall('./c:mesh/c:triangles/c:triangle',ns)]
    # Arbitrary precision, origin-based determinant sum; no float arithmetic.
    total=D(0)
    for i,j,k in faces:
        a,b,c=nodes[i],nodes[j],nodes[k]
        total += (a[0]*(b[1]*c[2]-b[2]*c[1])-a[1]*(b[0]*c[2]-b[2]*c[0])+a[2]*(b[0]*c[1]-b[1]*c[0]))/D(6)
    return total
def translate(xml):
    def vertex(match):
        text=match.group(0)
        for axis in 'xyz':
            text=re.sub(r'(?<!\w)'+axis+r'="([^"]+)"',lambda m:axis+'="'+str(D(m.group(1))+D(100000000))+'"',text,count=1)
        return text
    return re.sub(r'<vertex\s+[^>]*?/>',vertex,xml)
def main():
    parser=argparse.ArgumentParser();parser.add_argument('--inspector',required=True,type=Path);args=parser.parse_args()
    with zipfile.ZipFile(SOURCE) as z: original=z.read('3D/3dmodel.model').decode()
    translated=translate(original)
    refs=[reference(original),reference(translated)]
    if abs((refs[0]-refs[1])/refs[0])>D('1e-30'):raise ValueError('decimal reference is not translation invariant')
    checks=[]
    with tempfile.TemporaryDirectory(prefix='gendesign-volume-') as td:
        for name,xml,expected in zip(('original','translated'),(original,translated),refs):
            path=Path(td)/(name+'.3mf')
            with zipfile.ZipFile(path,'w',compression=zipfile.ZIP_DEFLATED) as z:z.writestr('3D/3dmodel.model',xml)
            result=subprocess.run([str(args.inspector.resolve()),str(path),'2'],check=True,capture_output=True,text=True)
            report=json.loads(result.stdout); actual=D(str(report['signed_volume_m3']));error=abs((actual-expected)/expected)
            if error>D('1e-7'):raise ValueError('volume mismatch')
            checks.append({'case':name,'model_xml_sha256':sha(xml.encode()),'reference_decimal_m3':str(expected),'inspector_m3':str(actual),'relative_error':str(error)})
    receipt={'source_sha256':sha(SOURCE.read_bytes()),'inspector_sha256':sha(args.inspector.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'geometry_source_sha256':sha((ROOT/'crates/analysis/src/geometry.rs').read_bytes()),'translation_mm':[100000000]*3,'decimal_precision_digits':50,'cases':checks,'passed':True,'qualification':'research_only_unqualified','limitations':['triangulated surface volume only','no CAD fidelity, surface nonintersection or material qualification']}
    OUT.write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
if __name__=='__main__':main()
