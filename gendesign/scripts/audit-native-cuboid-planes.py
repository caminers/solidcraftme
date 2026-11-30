#!/usr/bin/env python3
"""Compare rebuilt native B-rep face planes with the captured 3MF face tags."""
import copy, hashlib, io, json, math, subprocess, tempfile, xml.etree.ElementTree as ET, zipfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];RUN=ROOT/'outputs/stage2-benchmarks/cuboid-refinement-extended-20261027';OUT=ROOT/'outputs/stage2-benchmarks/native-cuboid-plane-audit-20261027.json';PROBE=ROOT/'.work/solidcraft/target/ci/debug/examples/research_native_plane_probe'
def sha(b):return hashlib.sha256(b).hexdigest()
def blob(root,digest):
    data=(root/'blobs'/digest).read_bytes()
    if sha(data)!=digest:raise ValueError('BLOB_HASH')
    return data
def check(revision,face_map,mesh,probe,bounds=((0.,0.,0.),(10.,10.,10.))):
    if len(bounds)!=2 or any(len(p)!=3 for p in bounds) or any(not math.isfinite(x) for p in bounds for x in p) or any(bounds[1][a]-bounds[0][a]<=2e-9 for a in range(3)):raise ValueError('EXPECTED_BOUNDS_INVALID')
    if len(probe['bodies'])!=1:raise ValueError('BODY_COUNT')
    body=probe['bodies'][0]
    if body['is_mesh'] or body['shells']!=1 or body['faces']!=6 or body['edges']!=12 or body['vertices']!=8 or body['validity']:raise ValueError('BODY_TOPOLOGY')
    native=body['face_planes'];binds=face_map['bindings']
    if len(native)!=6 or len(binds)!=6:raise ValueError('FACES')
    names={f['index']:f for f in native}
    if len(names)!=6:raise ValueError('FACE_INDEX_DUPLICATE')
    ns={'m':'http://schemas.microsoft.com/3dmanufacturing/core/2015/02','ft':'https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10'}
    if mesh.get('unit')!='millimeter':raise ValueError('UNITS')
    objects=mesh.findall('./m:resources/m:object',ns)
    if len(objects)!=1:raise ValueError('OBJECTS')
    obj=objects[0];vertices=[tuple(float(v.get(k)) for k in ('x','y','z')) for v in obj.findall('./m:mesh/m:vertices/m:vertex',ns)];triangles=obj.findall('./m:mesh/m:triangles/m:triangle',ns)
    if len(vertices)!=8 or len(triangles)!=12:raise ValueError('MESH_SIZE')
    sides=set();reports=[]
    for b in binds:
        idx=b['face_index']; f=names.get(idx)
        if f is None or f['name']!=b['face'] or f['exact_name'] is not True or b['exact'] is not True or b['body']!=body['name'] or int(obj.get('id'))!=b['object_id']:raise ValueError('BINDING')
        plane=f['native_planar_surface']
        if plane is None:raise ValueError('NOT_NATIVE_PLANAR')
        origin=plane['origin_mm'];normal=plane['normal']
        if any(not math.isfinite(x) for x in origin+normal):raise ValueError('NONFINITE')
        axis=max(range(3),key=lambda a:abs(normal[a]))
        if abs(abs(normal[axis])-1)>1e-12 or any(abs(normal[a])>1e-12 for a in range(3) if a!=axis):raise ValueError('NORMAL')
        tri=[t for t in triangles if int(t.get('{'+ns['ft']+'}face'))==idx]
        if len(tri)!=2:raise ValueError('FACE_TRIANGLES')
        polygons=[{int(t.get(k)) for k in ('v1','v2','v3')} for t in tri]
        inds=polygons[0]|polygons[1]
        if len(inds)!=4 or len(polygons[0]&polygons[1])!=2 or any(i<0 or i>=len(vertices) for i in inds):raise ValueError('TRIANGULATION')
        points=[vertices[i] for i in inds];paxis=points[0][axis]
        distances=[abs(paxis-bounds[k][axis]) for k in range(2)];side=min(range(2),key=lambda k:distances[k])
        if distances[side]>1e-9 or (axis,side) in sides:raise ValueError('SIDE')
        maxdist=max(abs(sum((p[k]-origin[k])*normal[k] for k in range(3))) for p in points)
        if maxdist>1e-9:raise ValueError('PLANE_DISTANCE')
        other=[a for a in range(3) if a!=axis]
        expected={(bounds[i][other[0]],bounds[j][other[1]]) for i in range(2) for j in range(2)}
        corners=[tuple(p[a] for a in other) for p in points]
        if any(abs(p[axis]-paxis)>1e-9 for p in points) or any(sum(max(abs(c[k]-target[k]) for k in range(2))<=1e-9 for c in corners)!=1 for target in expected):raise ValueError('CORNERS')
        diagonal=[vertices[i] for i in polygons[0]&polygons[1]]
        if any(abs(diagonal[0][a]-diagonal[1][a])<1e-9 for a in other):raise ValueError('DIAGONAL')
        sides.add((axis,side));reports.append({'name':f['name'],'face_index':idx,'axis':axis,'plane_mm':paxis,'max_vertex_distance_mm':maxdist})
    if sides!={(a,v) for a in range(3) for v in (0,1)}:raise ValueError('SIDE_COVERAGE')
    for region in revision['study']['regions']:
        if len([b for b in binds if b['body']==region['body'] and b['face']==region['face'] and b['exact'] is True])!=1:raise ValueError('STUDY_REGION')
    return reports
def main():
    if OUT.exists():raise ValueError('DESTINATION_EXISTS')
    results=[];mutations=[]
    with tempfile.TemporaryDirectory(prefix='gendesign-native-plane-') as td:
      for n in (8,16,32):
        bundle=RUN/f'bundle-{n}';raw=(bundle/'manifest.json').read_bytes();manifest=json.loads(raw);revision=manifest['revision'];source=blob(bundle,revision['source']['digest']);face=json.loads(blob(bundle,revision['face_map']['digest']));surface=blob(bundle,revision['surface']['digest'])
        path=Path(td)/'native.solidcraft';path.write_bytes(source);run=subprocess.run([str(PROBE),str(path)],capture_output=True,text=True,check=True,timeout=120);probe=json.loads(run.stdout)
        if probe['source_sha256']!=sha(source) or probe['scope']!='host_kernel_native_plane_diagnostic_only':raise ValueError('PROBE_IDENTITY')
        with zipfile.ZipFile(io.BytesIO(surface)) as z:mesh=ET.fromstring(z.read('3D/3dmodel.model'))
        faces=check(revision,face,mesh,probe);results.append({'n':n,'source_sha256':sha(source),'surface_sha256':sha(surface),'face_map_sha256':revision['face_map']['digest'],'manifest_sha256':sha(raw),'native_faces':faces})
        if n==8:
          for name in ('swapped_binding','displaced_vertex','changed_normal'):
            fmap=copy.deepcopy(face);model=copy.deepcopy(mesh);native=copy.deepcopy(probe)
            if name=='swapped_binding':fmap['bindings'][0]['face_index'],fmap['bindings'][1]['face_index']=fmap['bindings'][1]['face_index'],fmap['bindings'][0]['face_index']
            elif name=='displaced_vertex':
              vertex=model.find('.//{http://schemas.microsoft.com/3dmanufacturing/core/2015/02}vertex');vertex.set('x',str(float(vertex.get('x'))+0.01))
            else:native['bodies'][0]['face_planes'][0]['native_planar_surface']['normal']=[0.2,0.3,0.4]
            try:check(revision,fmap,model,native)
            except (ValueError,KeyError,IndexError):mutations.append(name)
            else:raise ValueError('MUTATION_ACCEPTED '+name)
    receipt={'status':'passed','results':results,'mutations_refused':mutations,'probe_sha256':sha(PROBE.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'point_plane_tolerance_mm':1e-9,'normal_tolerance':1e-12,'limitations':['same CAD kernel used for rebuild and capture','native surface planes do not certify trimming curves or global CAD fidelity','floating-point diagnostic, not a certified error bound','source is not authenticated','no physical calibration or analysis admission']}
    OUT.write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
if __name__=='__main__':main()
