#!/usr/bin/env python3
"""Compare a research displacement VTU byte-for-value with its saved case."""
import argparse
import hashlib
import json
import struct
import xml.etree.ElementTree as ET
from pathlib import Path

def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--worker',type=Path,required=True);p.add_argument('--vtu',type=Path,required=True)
    p.add_argument('--export-report',type=Path,required=True);p.add_argument('--output',type=Path,required=True)
    a=p.parse_args()
    if a.output.exists():raise ValueError('OUTPUT_EXISTS')
    report=json.loads(a.export_report.read_bytes()); mesh=json.loads((a.worker/'mesh.json').read_bytes())
    field=json.loads((a.worker/'displacement.manifest.json').read_bytes())
    if sha(a.vtu)!=report['output_sha256'] or sha(a.worker/'mesh.json')!=report['mesh_sha256']:
        raise ValueError('HASH_MISMATCH')
    root=ET.parse(a.vtu).getroot();piece=root.find('./UnstructuredGrid/Piece')
    if piece is None:raise ValueError('VTU_PIECE_MISSING')
    def array(path,cast):
        element=piece.find(path)
        if element is None or element.text is None:raise ValueError('VTU_ARRAY_MISSING')
        return list(map(cast,element.text.split()))
    points=array('./Points/DataArray',float)
    connectivity=array('./Cells/DataArray[@Name="connectivity"]',int)
    offsets=array('./Cells/DataArray[@Name="offsets"]',int)
    types=array('./Cells/DataArray[@Name="types"]',int)
    displacements=array('./PointData/DataArray[@Name="displacement_m"]',float)
    nodes=mesh['nodes_m'];cells=mesh['cells'];width=len(cells[0]); vtk_type={4:10,8:12}.get(width)
    if (vtk_type is None or int(piece.attrib['NumberOfPoints'])!=len(nodes) or int(piece.attrib['NumberOfCells'])!=len(cells)
        or points!=[x for row in nodes for x in row] or connectivity!=[x for cell in cells for x in cell]
        or offsets!=[width*(i+1) for i in range(len(cells))] or types!=[vtk_type]*len(cells)):
        raise ValueError('VTU_MESH_MISMATCH')
    values=[]
    for i,chunk in enumerate(field['chunks']):
        path=a.worker/f'displacement-{i:06}.bin'; data=path.read_bytes()
        if hashlib.sha256(data).hexdigest()!=chunk['sha256'] or len(data)!=chunk['bytes'] or len(data)%8:raise ValueError('FIELD_CHUNK_MISMATCH')
        values.extend(x[0] for x in struct.iter_unpack('<d',data))
    if displacements!=values or len(values)!=3*len(nodes):raise ValueError('VTU_FIELD_MISMATCH')
    result={'status':'all_exported_arrays_equal_source_values','points':len(nodes),'cells':len(cells),'displacement_components':len(values),
        'vtu_sha256':sha(a.vtu),'export_report_sha256':sha(a.export_report),'mesh_sha256':sha(a.worker/'mesh.json'),
        'field_manifest_sha256':sha(a.worker/'displacement.manifest.json'),'auditor_sha256':sha(Path(__file__)),
        'limitations':['same saved research mesh and fields; not independent structural validation','no CAD or material qualification','does not authenticate inputs']}
    with a.output.open('x') as f:json.dump(result,f,indent=2);f.write('\n')
    print(json.dumps(result,indent=2))
if __name__=='__main__':main()
