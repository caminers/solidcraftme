#!/usr/bin/env python3
"""Independently check one retained cube's parsed faces and nodal boundary data."""
import copy
import hashlib
import io
import json
import xml.etree.ElementTree as ET
import zipfile
from decimal import Decimal
from fractions import Fraction
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
BUNDLE=ROOT/'outputs/stage2-benchmarks/cuboid-boundary-bundle-20261027'
OUT=ROOT/'outputs/stage2-benchmarks/cuboid-boundary-independent-audit-20261027.json'

def sha(b): return hashlib.sha256(b).hexdigest()
def parse(raw): return json.loads(raw,parse_float=Decimal)
def blob(root,digest):
    raw=(root/'blobs'/digest).read_bytes()
    if sha(raw)!=digest: raise ValueError('BLOB_DIGEST_MISMATCH')
    return raw

def audit(manifest, face_map, request, surface):
    revision=manifest['revision'];study=revision['study']; evidence=request['boundary_evidence']
    if len(evidence)!=1 or len(request['study']['cases'])!=1: raise ValueError('CASE_SCOPE')
    e=evidence[0]; case=request['study']['cases'][0];mesh=request['study']['mesh']
    if e['case_name']!=case['name'] or request['revision_id']!=revision['revision_id'] or request['source_surface_sha256']!=revision['surface']['digest'] or e['face_map_sha256']!=revision['face_map']['digest']: raise ValueError('IDENTITY')
    if len(mesh['cells'])!=1 or len(mesh['nodes_m'])!=8: raise ValueError('ONLY_SINGLE_CUBOID_SUPPORTED')
    nodes=[tuple(Fraction(x) for x in p) for p in mesh['nodes_m']]
    if mesh['cells'][0]!=list(range(8)): raise ValueError('CELL_ORDER')
    with zipfile.ZipFile(io.BytesIO(surface)) as z: model=ET.fromstring(z.read('3D/3dmodel.model'))
    ns={'m':'http://schemas.microsoft.com/3dmanufacturing/core/2015/02','ft':'https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10'}
    if model.get('unit')!='millimeter': raise ValueError('UNITS')
    objects=model.findall('./m:resources/m:object',ns)
    def boundary(kind):
        req=e[kind+'_request']; case_name=req['load_case_name' if kind=='load' else 'support_case_name']
        selected=[c for c in study['load_cases'] if c['name']==case_name]
        if len(selected)!=1: raise ValueError('AMBIGUOUS_STUDY_CASE')
        load=selected[0];regions=[r for r in study['regions'] if r['name']==load['region']]
        if len(regions)!=1 or regions[0]['role']!=kind: raise ValueError('REGION')
        region=regions[0]; bindings=[b for b in face_map['bindings'] if b['body']==region['body'] and b['face']==region['face']]
        if len(bindings)!=1 or bindings[0]['exact'] is not True: raise ValueError('BINDING')
        bind=bindings[0]; obj=[o for o in objects if int(o.get('id'))==bind['object_id']]
        if len(obj)!=1: raise ValueError('OBJECT')
        vertices=[tuple(Fraction(v.get(k))*Fraction(1,1000) for k in ('x','y','z')) for v in obj[0].findall('./m:mesh/m:vertices/m:vertex',ns)]
        triangles=[t for t in obj[0].findall('./m:mesh/m:triangles/m:triangle',ns) if int(t.get('{'+ns['ft']+'}face'))==bind['face_index']]
        if len(triangles)!=2 or req['mesh']!=mesh or len(req['mesh_faces'])!=1: raise ValueError('FACE_SCOPE')
        indices=req['mesh_faces'][0]
        if len(set(indices))!=4: raise ValueError('FACE_INDICES')
        corners={nodes[i] for i in indices}
        polys=[{vertices[int(t.get(k))] for k in ('v1','v2','v3')} for t in triangles]
        if len(corners)!=4 or any(len(s)!=3 for s in polys) or polys[0]|polys[1]!=corners: raise ValueError('FACE_COORDINATES')
        shared=polys[0]&polys[1]
        if len(shared)!=2: raise ValueError('FACE_DIAGONAL')
        shared=list(shared); fixed=[a for a in range(3) if len({p[a] for p in corners})==1]
        if len(fixed)!=1: raise ValueError('NONPLANAR_FACE')
        axes=[a for a in range(3) if a!=fixed[0]]
        if any(len({p[a] for p in corners})!=2 for a in axes) or any(shared[0][a]==shared[1][a] for a in axes): raise ValueError('NOT_RECTANGULAR_DIAGONAL')
        if {tuple(p[a] for a in axes) for p in corners}!={(x,y) for x in {p[axes[0]] for p in corners} for y in {p[axes[1]] for p in corners}}: raise ValueError('NOT_RECTANGULAR_CORNERS')
        return load,indices,bind
    load, load_nodes, load_binding=boundary('load'); support, support_nodes, support_binding=boundary('support')
    if any(load['fixed_dofs']) or any(Fraction(x)!=0 for x in support['force_n']): raise ValueError('STUDY_BOUNDARY_INVALID')
    expected={(n,a,Fraction(0)) for n in support_nodes for a,v in enumerate(support['fixed_dofs']) if v}
    actual={(c['node'],c['axis'],Fraction(c['displacement_m'])) for c in case['constraints']}
    if expected!=actual or len(actual)!=len(case['constraints']): raise ValueError('SUPPORT_MISMATCH')
    force_map={f['node']:tuple(Fraction(x) for x in f['force_n']) for f in case['forces']}
    if set(force_map)!=set(load_nodes) or len(force_map)!=len(case['forces']): raise ValueError('LOAD_NODES')
    tolerance=Fraction(1,10**11)
    if any(abs(force_map[n][a]-Fraction(load['force_n'][a])/4)>tolerance for n in load_nodes for a in range(3)): raise ValueError('LOAD_FORCE_DISTRIBUTION')
    return {'load_face_index':load_binding['face_index'],'support_face_index':support_binding['face_index'],'load_nodes':load_nodes,'support_nodes':support_nodes,'force_each_node_expected_n':[str(Fraction(v)/4) for v in load['force_n']],'force_absolute_tolerance_n':str(tolerance),'coordinate_basis':'exact_decimal_values_in_captured_3mf_and_bundle_json','mesh_and_source_rectangle_exact_match':True,'analysis_admitted':False}

def main():
    manifest_bytes=(BUNDLE/'manifest.json').read_bytes(); m=parse(manifest_bytes); face=parse(blob(BUNDLE,m['revision']['face_map']['digest'])); request=parse(blob(BUNDLE,m['base_input_sha256'])); surface=blob(BUNDLE,m['revision']['surface']['digest'])
    result=audit(m,face,request,surface)
    cases=[]
    for mutation in ('face_tag','face_nodes','load_force','support_constraint'):
        changed=copy.deepcopy(request); changed_face=copy.deepcopy(face)
        if mutation=='face_tag': changed_face['bindings'][1]['face_index']=3
        elif mutation=='face_nodes': changed['boundary_evidence'][0]['load_request']['mesh_faces'][0][0]=2
        elif mutation=='load_force': changed['study']['cases'][0]['forces'][0]['force_n'][1]=Decimal('-1')
        else: changed['study']['cases'][0]['constraints'][0]['axis']=2
        try: audit(m,changed_face,changed,surface)
        except (ValueError,KeyError,IndexError): cases.append(mutation)
        else: raise ValueError('MUTATION_ACCEPTED: '+mutation)
    receipt={'status':'passed','bundle_manifest_sha256':sha(manifest_bytes),'source_surface_sha256':sha(surface),'input_sha256':m['base_input_sha256'],'face_map_sha256':m['revision']['face_map']['digest'],'script_sha256':sha(Path(__file__).read_bytes()),'result':result,'tampering_refused':cases,'limitations':['only checks selected artifacts and one single-cell cuboid','uses exact decimal literals, not a binary floating-point error bound','does not authenticate bundle or independently verify source CAD face identity','synthetic material and force, no physical calibration','no analysis admission']}
    OUT.write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
if __name__=='__main__': main()
