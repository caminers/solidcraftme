#!/usr/bin/env python3
"""Exercise the ray-work bound on a subdivided captured prism tessellation."""
import argparse,hashlib,json,subprocess,xml.etree.ElementTree as ET,zipfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];SRC=ROOT/'outputs/stage2-benchmarks/translated-prism-lifecycle-final-20261027/capture/surface.3mf';CORE='http://schemas.microsoft.com/3dmanufacturing/core/2015/02';FT='https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10';sha=lambda b:hashlib.sha256(b).hexdigest()
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--probe',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args();a.output.mkdir(exist_ok=False)
 ET.register_namespace('',CORE);ET.register_namespace('ft',FT)
 with zipfile.ZipFile(SRC) as src:
  doc=ET.fromstring(src.read('3D/3dmodel.model'));ns={'m':CORE};vertices=doc.find('./m:resources/m:object/m:mesh/m:vertices',ns);tris=doc.find('./m:resources/m:object/m:mesh/m:triangles',ns)
  if vertices is None or tris is None or len(vertices)!=8 or len(tris)!=12:raise ValueError('SOURCE_SCOPE')
  points=[tuple(float(v.get(k)) for k in ('x','y','z')) for v in vertices];midpoints={}
  def midpoint(i,j):
   key=tuple(sorted((i,j)))
   if key not in midpoints:
    midpoints[key]=len(points);v=tuple((x+y)/2 for x,y in zip(points[i],points[j]));points.append(v);ET.SubElement(vertices,f'{{{CORE}}}vertex',dict(zip(('x','y','z'),map(str,v))))
   return midpoints[key]
  original=list(tris)
  for triangle in original:
   indices=[int(triangle.get(k)) for k in ('v1','v2','v3')];x,y,z=indices;xy,yz,zx=midpoint(x,y),midpoint(y,z),midpoint(z,x);tag=triangle.get(f'{{{FT}}}face');tris.remove(triangle)
   for a1,b1,c1 in [(x,xy,zx),(xy,y,yz),(zx,yz,z),(xy,yz,zx)]:ET.SubElement(tris,f'{{{CORE}}}triangle',{'v1':str(a1),'v2':str(b1),'v3':str(c1),f'{{{FT}}}face':tag})
  output=a.output/'subdivided.3mf'
  with zipfile.ZipFile(output,'w',zipfile.ZIP_DEFLATED) as dst:
   for name in src.namelist():dst.writestr(name,ET.tostring(doc,encoding='utf-8',xml_declaration=True) if name=='3D/3dmodel.model' else src.read(name))
 if len(tris)!=48:raise ValueError('SUBDIVISION')
 coarse=subprocess.run([str(a.probe),str(output),'2','0.0625'],capture_output=True,text=True,timeout=30);fine=subprocess.run([str(a.probe),str(output),'2','0.0048'],capture_output=True,text=True,timeout=30)
 if coarse.returncode!=0:raise RuntimeError(coarse.stderr)
 result=json.loads(coarse.stdout)
 if result['grid_dimensions']!=[4,2,6] or result['cells']!=48 or result['analysis_ready'] is not False or result['self_intersections_checked'] is not False:raise ValueError('COARSE_RESULT')
 if fine.returncode==0 or 'VOXEL_CLASSIFICATION_WORK_LIMIT' not in fine.stderr:raise ValueError('WORK_LIMIT_NOT_REFUSED')
 report={'status':'passed','source_surface_sha256':sha(SRC.read_bytes()),'subdivided_surface_sha256':sha(output.read_bytes()),'source_triangles':12,'subdivided_triangles':48,'coarse_spacing_m':.0625,'coarse_result':result,'refused_spacing_m':.0048,'refused_grid_dimensions':[53,27,79],'maximum_ray_triangle_tests':53*27*79*48*4,'work_limit':20000000,'fine_exit':fine.returncode,'fine_stderr':fine.stderr.strip(),'probe_sha256':sha(a.probe.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['synthetic refinement of one captured prism tessellation','work count bounds candidate tests, not wall time or memory','experimental centre-classified voxels do not qualify CAD fidelity, self-intersections or analysis']}
 with (a.output/'receipt.json').open('x') as out:json.dump(report,out,indent=2);out.write('\n')
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
