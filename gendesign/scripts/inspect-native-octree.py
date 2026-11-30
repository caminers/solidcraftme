#!/usr/bin/env python3
"""Inspect a native-tessellation research mesh's tagged load and support faces."""
import collections,hashlib,importlib.util,json,math,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';source=ROOT/'outputs/stage1-acceptance-host/exact-export/source.solidcraft'
spec=importlib.util.spec_from_file_location('volume',ROOT/'scripts/inspect-fieldcraft-volume.py');volume=importlib.util.module_from_spec(spec);spec.loader.exec_module(volume)
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 path=Path(sys.argv[1]);m=json.loads(path.read_bytes());names=m['face_names'];nodes=m['nodes_mm'];cells=m['cells'];patches={'support':[],'load':[]};targets={'support':'F2:bottom','load':'F2:side:a'};bytag={names.index(v):k for k,v in targets.items()}
 for f in m['boundary']:
  tag=f['brep_face'];cell=f['element'];side=f['face'];assert 0<=cell<len(cells) and 1<=side<=6 and 0<=tag<len(names)
  if tag in bytag:patches[bytag[tag]].append(tuple(cells[cell][i] for i in volume.faces[side-1]))
 wanted={tuple(sorted(face)) for fs in patches.values() for face in fs};assert len(wanted)==sum(map(len,patches.values())) and all(patches.values());counts=collections.Counter()
 for c in cells:
  for face in volume.faces:
   k=tuple(sorted(c[i] for i in face))
   if k in wanted:counts[k]+=1
 assert all(counts[k]==1 for k in wanted)
 ref=json.loads((OUT/'fieldcraft-face-transfer-comparison.json').read_bytes());regions={}
 for name,fs in patches.items():
  area=0.;first=[0.,0.,0.]
  for ids in fs:
   for N,p,w in volume.gauss([nodes[i] for i in ids]):
    area+=w
    for j in range(3):first[j]+=p[j]*w
  centroid=[x/area for x in first];expected=ref['regions'][name]['source'];relative_area=abs(area-expected['area_mm2'])/expected['area_mm2'];F=[0,-10,0];moment=volume.cross([x/1000 for x in centroid],F);source_moment=ref['regions'][name]['source_force_moment_nm'];moment_error=volume.norm([a-b for a,b in zip(moment,source_moment)])/volume.norm(source_moment);regions[name]={'faces':len(fs),'area_mm2':area,'relative_area_error':relative_area,'centroid_mm':centroid,'moment_relative_error':moment_error}
 report={'fixture':'native_tessellation_octree_research_only','source_sha256':sha(source),'mesh_sha256':sha(path),'probe_source_sha256':sha(ROOT/'integrations/fieldcraft/examples/native_octree_probe.rs'),'source_triangles':m['source_triangles'],'elements':len(cells),'nodes':len(nodes),'quality':m['quality'],'boundary_distance_mm':m['boundary_distance_mm'],'volume_mm3':m['volume_mm3'],'surface_volume_mm3':m['surface_volume_mm3'],'regions':regions,'qualification':'unqualified','limitations':['quality is measured by candidate library, not independent','area and moment do not prove patch coverage or boundary distance','no section visual or refinement','no physical calibration']};(OUT/'fieldcraft-native-octree-probe.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if __name__=='__main__':main()
