#!/usr/bin/env python3
"""Check rebuilt native cuboid face wires against captured 3MF boundaries."""
import argparse, copy, hashlib, importlib.util, io, json, math, subprocess, tempfile, xml.etree.ElementTree as ET, zipfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];RUN=ROOT/'outputs/stage2-benchmarks/cuboid-refinement-extended-20261027';OUT=ROOT/'outputs/stage2-benchmarks/native-cuboid-trim-audit-20261027.json';PROBE=ROOT/'.work/solidcraft/target/ci/debug/examples/research_native_trim_probe';BASE=ROOT/'scripts/audit-native-cuboid-planes.py';TOL=1e-9
spec=importlib.util.spec_from_file_location('plane_audit',BASE);base=importlib.util.module_from_spec(spec);spec.loader.exec_module(base)
def sha(data):return hashlib.sha256(data).hexdigest()
def distance(a,b):return math.sqrt(sum((a[i]-b[i])**2 for i in range(3)))
def line_distance(p,a,b):
    u=[b[i]-a[i] for i in range(3)];v=[p[i]-a[i] for i in range(3)];l=math.sqrt(sum(x*x for x in u))
    if l<=TOL:raise ValueError('DEGENERATE_LINE')
    cross=[v[1]*u[2]-v[2]*u[1],v[2]*u[0]-v[0]*u[2],v[0]*u[1]-v[1]*u[0]]
    return math.sqrt(sum(x*x for x in cross))/l
def check(revision,fmap,mesh,probe,bounds=((0.,0.,0.),(10.,10.,10.))):
    planes=base.check(revision,fmap,mesh,probe,bounds);native={f['index']:f for f in probe['bodies'][0]['face_planes']}
    ns={'m':'http://schemas.microsoft.com/3dmanufacturing/core/2015/02','ft':'https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10'}
    obj=mesh.find('./m:resources/m:object',ns);vertices=[tuple(float(v.get(k)) for k in ('x','y','z')) for v in obj.findall('./m:mesh/m:vertices/m:vertex',ns)];tris=obj.findall('./m:mesh/m:triangles/m:triangle',ns);reports=[]
    for p in planes:
        f=native[p['face_index']];loops=f['native_line_loops']
        if not isinstance(loops,list) or len(loops)!=1 or len(loops[0])!=4:raise ValueError('NATIVE_WIRE_SHAPE')
        edges=loops[0];counts={}
        for t in tris:
            if int(t.get('{'+ns['ft']+'}face'))!=p['face_index']:continue
            nodes=[int(t.get(k)) for k in ('v1','v2','v3')]
            for a,b in zip(nodes,nodes[1:]+nodes[:1]):
                key=tuple(sorted((a,b)));counts[key]=counts.get(key,0)+1
        perimeter=[(vertices[a],vertices[b]) for (a,b),count in counts.items() if count==1]
        if len(perimeter)!=4 or sorted(counts.values())!=[1,1,1,1,2]:raise ValueError('CAPTURED_PERIMETER')
        used=set();max_error=0.;max_line_error=0.;max_gap=0.
        for i,edge in enumerate(edges):
            a=edge['start'];b=edge['end'];line_a=edge['line_start'];line_b=edge['line_end']
            if any(not math.isfinite(x) for v in (a,b,line_a,line_b) for x in v) or distance(a,b)<=TOL:raise ValueError('NATIVE_EDGE')
            gap=distance(b,edges[(i+1)%4]['start']);max_gap=max(max_gap,gap)
            if gap>TOL:raise ValueError('OPEN_OR_UNORDERED_WIRE')
            for point in (a,b):
                err=line_distance(point,line_a,line_b);max_line_error=max(max_line_error,err)
                if err>TOL:raise ValueError('VERTEX_OFF_LINE')
            matches=[]
            for j,(x,y) in enumerate(perimeter):
                error=min(max(distance(a,x),distance(b,y)),max(distance(a,y),distance(b,x)))
                if error<=TOL:matches.append((j,error))
            if len(matches)!=1 or matches[0][0] in used:raise ValueError('NATIVE_CAPTURED_EDGE_MISMATCH')
            used.add(matches[0][0]);max_error=max(max_error,matches[0][1])
        if len(used)!=4:raise ValueError('EDGE_COVERAGE')
        reports.append({'name':p['name'],'face_index':p['face_index'],'loops':len(loops),'line_edges':len(edges),'max_endpoint_difference_mm':max_error,'max_vertex_line_distance_mm':max_line_error,'max_wire_gap_mm':max_gap})
    return reports
def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output',type=Path,default=OUT)
    parser.add_argument('--run',type=Path,default=RUN,help='refinement directory containing bundle-8, bundle-16 and bundle-32')
    parser.add_argument('--require-single-revision',action='store_true')
    parser.add_argument('--cli',type=Path,default=ROOT/'target/debug/gendesign')
    args=parser.parse_args();output=args.output
    if output.exists():raise ValueError('DESTINATION_EXISTS')
    results=[];mutations=[];identities=set()
    with tempfile.TemporaryDirectory(prefix='gendesign-native-trim-') as td:
      for n in (8,16,32):
        bundle=args.run/f'bundle-{n}';raw=(bundle/'manifest.json').read_bytes();m=json.loads(raw);revision=m['revision'];identities.add((revision['revision_id'],revision['source']['digest'],revision['surface']['digest'],revision['face_map']['digest']));source=base.blob(bundle,revision['source']['digest']);face=json.loads(base.blob(bundle,revision['face_map']['digest']));surface=base.blob(bundle,revision['surface']['digest']);path=Path(td)/'native.solidcraft';path.write_bytes(source)
        objects={b['object_id'] for b in face['bindings']}
        if len(objects)!=1:raise ValueError('OBJECT_IDENTITY')
        inspection=subprocess.run([str(args.cli),'inspect-research-cuboid',str(bundle.resolve()),str(next(iter(objects)))],capture_output=True,text=True,check=True,timeout=120)
        verified=json.loads(inspection.stdout)
        if verified['bundle_manifest_sha256']!=sha(raw) or verified['revision_id']!=revision['revision_id'] or verified['surface_sha256']!=sha(surface) or verified['face_map_sha256']!=revision['face_map']['digest'] or verified['analysis_admitted'] is not False or verified['classification']['status']!='matched_parsed_tessellation_only':raise ValueError('BUNDLE_INSPECTION_MISMATCH')
        run=subprocess.run([str(PROBE),str(path)],capture_output=True,text=True,check=True,timeout=120);probe=json.loads(run.stdout)
        if probe['source_sha256']!=sha(source) or probe['scope']!='host_kernel_native_line_loop_diagnostic_only':raise ValueError('PROBE_IDENTITY')
        with zipfile.ZipFile(io.BytesIO(surface)) as z:mesh=ET.fromstring(z.read('3D/3dmodel.model'))
        faces=check(revision,face,mesh,probe);results.append({'n':n,'revision_id':revision['revision_id'],'source_sha256':sha(source),'surface_sha256':sha(surface),'face_map_sha256':revision['face_map']['digest'],'manifest_sha256':sha(raw),'native_faces':faces})
        if n==8:
          for name in ('changed_endpoint','reordered_edge','unsupported_curve','extra_loop','swapped_binding'):
            fmap=copy.deepcopy(face);native=copy.deepcopy(probe);f=native['bodies'][0]['face_planes'][0]
            if name=='changed_endpoint':f['native_line_loops'][0][0]['end'][0]+=0.01
            elif name=='reordered_edge':f['native_line_loops'][0][0],f['native_line_loops'][0][1]=f['native_line_loops'][0][1],f['native_line_loops'][0][0]
            elif name=='unsupported_curve':f['native_line_loops']=None
            elif name=='extra_loop':f['native_line_loops'].append(copy.deepcopy(f['native_line_loops'][0]))
            else:fmap['bindings'][0]['face_index'],fmap['bindings'][1]['face_index']=fmap['bindings'][1]['face_index'],fmap['bindings'][0]['face_index']
            try:check(revision,fmap,mesh,native)
            except (ValueError,KeyError,IndexError,TypeError):mutations.append(name)
            else:raise ValueError('MUTATION_ACCEPTED '+name)
    if args.require_single_revision and len(identities)!=1:raise ValueError('REVISION_OR_CAPTURE_MISMATCH')
    receipt={'single_revision_required':args.require_single_revision,'distinct_capture_identities':len(identities),'status':'passed','results':results,'mutations_refused':mutations,'tolerance_mm':TOL,'probe_sha256':sha(PROBE.read_bytes()),'cli_sha256':sha(args.cli.read_bytes()),'base_audit_sha256':sha(BASE.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['same CAD kernel for rebuild and capture','floating-point comparisons do not certify rounding or general CAD fidelity','only six planar rectangular faces of one source fixture','source not authenticated','no production admission or physical calibration']}
    with output.open('x') as out:json.dump(receipt,out,indent=2);out.write('\n')
    print(json.dumps(receipt,indent=2))
if __name__=='__main__':main()
