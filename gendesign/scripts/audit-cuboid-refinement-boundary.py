#!/usr/bin/env python3
"""Independent exact-decimal audit of retained complete cuboid boundary grids."""
import copy, hashlib, io, json, xml.etree.ElementTree as ET, zipfile
from decimal import Decimal
from fractions import Fraction as F
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
RUN=ROOT/'outputs/stage2-benchmarks/cuboid-refinement-extended-20261027'
OUT=ROOT/'outputs/stage2-benchmarks/cuboid-refinement-boundary-audit-20261027.json'
def sha(b):return hashlib.sha256(b).hexdigest()
def parse(b):return json.loads(b,parse_float=Decimal)
def blob(bundle,d):
    b=(bundle/'blobs'/d).read_bytes()
    if sha(b)!=d:raise ValueError('BLOB_HASH')
    return b
def audit(manifest, fmap, inp, surface, n):
    revision=manifest['revision'];study=revision['study'];mesh=inp['study']['mesh'];e=inp['boundary_evidence'][0];case=inp['study']['cases'][0]
    if len(inp['boundary_evidence'])!=1 or len(inp['study']['cases'])!=1 or e['case_name']!=case['name'] or inp['revision_id']!=revision['revision_id'] or inp['source_surface_sha256']!=revision['surface']['digest'] or e['face_map_sha256']!=revision['face_map']['digest']:raise ValueError('IDENTITY')
    nodes=[tuple(F(x) for x in p) for p in mesh['nodes_m']]; axes=[sorted({p[a] for p in nodes}) for a in range(3)]
    if len(nodes)!=(n+1)**3 or any(len(a)!=n+1 for a in axes) or len(mesh['cells'])!=n**3:raise ValueError('GRID_SIZE')
    ids={p:i for i,p in enumerate(nodes)}
    if len(ids)!=len(nodes):raise ValueError('DUPLICATE_NODE')
    expected=set()
    for z in range(n):
      for y in range(n):
       for x in range(n):
        try: expected.add(tuple(ids[(axes[0][x+dx],axes[1][y+dy],axes[2][z+dz])] for dx,dy,dz in ((0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1))))
        except KeyError:raise ValueError('MISSING_NODE') from None
    actual=[tuple(c) for c in mesh['cells']]
    if len(set(actual))!=len(actual) or set(actual)!=expected:raise ValueError('GRID_CELLS')
    with zipfile.ZipFile(io.BytesIO(surface)) as z:model=ET.fromstring(z.read('3D/3dmodel.model'))
    ns={'m':'http://schemas.microsoft.com/3dmanufacturing/core/2015/02','ft':'https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10'}
    if model.get('unit')!='millimeter':raise ValueError('UNITS')
    objects=model.findall('./m:resources/m:object',ns)
    def boundary(kind):
        req=e[kind+'_request'];case_key='load_case_name' if kind=='load' else 'support_case_name'
        matched=[c for c in study['load_cases'] if c['name']==req[case_key]]
        if len(matched)!=1:raise ValueError('CASE_BINDING')
        bc=matched[0];regions=[r for r in study['regions'] if r['name']==bc['region'] and r['role']==kind]
        if len(regions)!=1:raise ValueError('REGION')
        binds=[b for b in fmap['bindings'] if b['body']==regions[0]['body'] and b['face']==regions[0]['face']]
        if len(binds)!=1 or binds[0]['exact'] is not True:raise ValueError('BINDING')
        bind=binds[0];obj=[o for o in objects if int(o.get('id'))==bind['object_id']]
        if len(obj)!=1:raise ValueError('OBJECT')
        verts=[tuple(F(v.get(k))/1000 for k in ('x','y','z')) for v in obj[0].findall('./m:mesh/m:vertices/m:vertex',ns)]
        triangles=[t for t in obj[0].findall('./m:mesh/m:triangles/m:triangle',ns) if int(t.get('{'+ns['ft']+'}face'))==bind['face_index']]
        if len(triangles)!=2:raise ValueError('SOURCE_TRIANGLES')
        polys=[{verts[int(t.get(k))] for k in ('v1','v2','v3')} for t in triangles];corners=polys[0]|polys[1];diagonal=polys[0]&polys[1]
        fixed=[a for a in range(3) if len({p[a] for p in corners})==1]
        if len(corners)!=4 or len(diagonal)!=2 or len(fixed)!=1:raise ValueError('SOURCE_RECTANGLE')
        axis=fixed[0];other=[a for a in range(3) if a!=axis];plane=next(iter(corners))[axis]
        if plane not in (axes[axis][0],axes[axis][-1]):raise ValueError('SOURCE_PLANE')
        wanted={(u,v) for u in (axes[other[0]][0],axes[other[0]][-1]) for v in (axes[other[1]][0],axes[other[1]][-1])}
        if {tuple(p[a] for a in other) for p in corners}!=wanted or any(len({p[a] for p in diagonal})!=2 for a in other):raise ValueError('SOURCE_CORNERS')
        expected_faces=set()
        for i in range(n):
         for j in range(n):
          corners2=[]
          for di,dj in ((0,0),(1,0),(1,1),(0,1)):
           p=[F(0)]*3;p[axis]=plane;p[other[0]]=axes[other[0]][i+di];p[other[1]]=axes[other[1]][j+dj];corners2.append(ids[tuple(p)])
          expected_faces.add(frozenset(corners2))
        faces=req['mesh_faces'];actual_faces=[];weights={}
        for face in faces:
            if len(face)!=4 or any(i<0 or i>=len(nodes) for i in face):raise ValueError('FACE_NODE')
            ps=[nodes[i] for i in face]
            if any(p[axis]!=plane for p in ps):raise ValueError('FACE_PLANE')
            coords=[[p[a] for p in ps] for a in other]
            if any(len(set(v))!=2 for v in coords):raise ValueError('FACE_RECTANGLE')
            if any(sum(ps[i][a]!=ps[(i+1)%4][a] for a in other)!=1 for i in range(4)):raise ValueError('FACE_CYCLE')
            area=(max(coords[0])-min(coords[0]))*(max(coords[1])-min(coords[1]))
            if area<=0:raise ValueError('FACE_AREA')
            for node in face:weights[node]=weights.get(node,F(0))+area/4
            actual_faces.append(frozenset(face))
        if len(actual_faces)!=n*n or len(set(actual_faces))!=len(actual_faces) or set(actual_faces)!=expected_faces:raise ValueError('FACE_PARTITION')
        return bc,weights,bind
    load,weights,lb=boundary('load');support,support_weights,sb=boundary('support')
    if any(load['fixed_dofs']) or any(F(v)!=0 for v in support['force_n']):raise ValueError('BOUNDARY_ROLE')
    constraints={(v['node'],v['axis'],F(v['displacement_m'])) for v in case['constraints']};target={(node,a,F(0)) for node in support_weights for a,enabled in enumerate(support['fixed_dofs']) if enabled}
    if len(constraints)!=len(case['constraints']) or constraints!=target:raise ValueError('SUPPORT')
    forces={v['node']:tuple(F(x) for x in v['force_n']) for v in case['forces']};total=sum(weights.values(),F(0));tol=F(1,10**11)
    if len(forces)!=len(case['forces']) or set(forces)!=set(weights) or total<=0:raise ValueError('FORCE_NODES')
    error=max(abs(forces[node][a]-F(load['force_n'][a])*area/total) for node,area in weights.items() for a in range(3))
    if error>tol:raise ValueError('FORCE_DISTRIBUTION')
    return {'n':n,'cells':len(actual),'load_face_index':lb['face_index'],'support_face_index':sb['face_index'],'faces_per_boundary':n*n,'load_nodes':len(weights),'support_dofs':len(constraints),'max_nodal_force_error_n':float(error),'force_tolerance_n':float(tol)}
def main():
    if OUT.exists():raise ValueError('DESTINATION_EXISTS')
    reports=[]; mutations=[]
    for n in (8,16,32):
        bundle=RUN/f'bundle-{n}';raw=(bundle/'manifest.json').read_bytes();m=parse(raw);face=parse(blob(bundle,m['revision']['face_map']['digest']));inp=parse(blob(bundle,m['base_input_sha256']));surface=blob(bundle,m['revision']['surface']['digest']);result=audit(m,face,inp,surface,n)
        result.update({'manifest_sha256':sha(raw),'input_sha256':m['base_input_sha256'],'surface_sha256':sha(surface)});reports.append(result)
        if n==8:
            for name in ('face_tag','duplicate_quad','invalid_cycle','force','constraint'):
                changed=copy.deepcopy(inp);fmap=copy.deepcopy(face);e=changed['boundary_evidence'][0];c=changed['study']['cases'][0]
                if name=='face_tag':fmap['bindings'][1]['face_index']=999
                elif name=='duplicate_quad':e['load_request']['mesh_faces'][0]=e['load_request']['mesh_faces'][1][:]
                elif name=='invalid_cycle':e['load_request']['mesh_faces'][0][1],e['load_request']['mesh_faces'][0][2]=e['load_request']['mesh_faces'][0][2],e['load_request']['mesh_faces'][0][1]
                elif name=='force':c['forces'][0]['force_n'][1]=Decimal('1')
                else:c['constraints'][0]['axis']=2
                try:audit(m,fmap,changed,surface,n)
                except (ValueError,KeyError,IndexError):mutations.append(name)
                else:raise ValueError('MUTATION_ACCEPTED: '+name)
    receipt={'status':'passed','cases':reports,'mutations_refused':mutations,'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['exact decimal literal interpretation, not a binary floating-point error certificate','selected captured cuboids and named rectangular faces only','no independent native CAD identity, physical calibration or engineering admission']}
    OUT.write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
if __name__=='__main__':main()
