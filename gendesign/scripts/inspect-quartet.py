#!/usr/bin/env python3
"""Research-only measurements of Quartet output, not geometry qualification."""
from pathlib import Path
import argparse,json,zipfile,xml.etree.ElementTree as ET
import numpy as np
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components

def main():
    a=argparse.ArgumentParser();a.add_argument('tet',type=Path);a.add_argument('surface',type=Path);a.add_argument('regions',type=Path);a.add_argument('--plane-tolerance-m',type=float,required=True);args=a.parse_args()
    if not (0<args.plane_tolerance_m<1):raise ValueError('invalid tolerance')
    with args.tet.open() as f:
        kind,nv,nt=f.readline().split();nv=int(nv);nt=int(nt);assert kind=='tet' and 0<nv<1000000 and 0<nt<5000000
        vertices=np.asarray([[float(x) for x in f.readline().split()] for _ in range(nv)],dtype=float)
        cells=np.asarray([[int(x) for x in f.readline().split()] for _ in range(nt)],dtype=np.int64)
    if vertices.shape!=(nv,3) or cells.shape!=(nt,4) or not np.all(np.isfinite(vertices)) or np.any(cells<0) or np.any(cells>=nv):raise ValueError('invalid mesh')
    vec=np.stack([vertices[cells[:,1]]-vertices[cells[:,0]],vertices[cells[:,2]]-vertices[cells[:,0]],vertices[cells[:,3]]-vertices[cells[:,0]]],axis=1);det=np.linalg.det(vec);volume=float(np.abs(det).sum()/6)
    faces=np.concatenate([cells[:,[0,1,2]],cells[:,[0,1,3]],cells[:,[0,2,3]],cells[:,[1,2,3]]]);faces,counts=np.unique(np.sort(faces,axis=1),axis=0,return_counts=True);boundary=faces[counts==1]
    edges=np.concatenate([boundary[:,[0,1]],boundary[:,[1,2]],boundary[:,[0,2]]]);edges,edgecounts=np.unique(np.sort(edges,axis=1),axis=0,return_counts=True);boundary_nodes=np.unique(boundary)
    graph=coo_matrix((np.ones(len(edges)*2),(np.r_[edges[:,0],edges[:,1]],np.r_[edges[:,1],edges[:,0]])),shape=(nv,nv)).tocsr();component_count,labels=connected_components(graph,directed=False);boundary_components=len(set(labels[boundary_nodes].tolist()))
    xyz=vertices[boundary];centroid=xyz.mean(axis=1);normals=np.cross(xyz[:,1]-xyz[:,0],xyz[:,2]-xyz[:,0]);area=np.linalg.norm(normals,axis=1)/2
    nspace={'m':'http://schemas.microsoft.com/3dmanufacturing/core/2015/02','ft':'https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10'}
    with zipfile.ZipFile(args.surface) as z:root=ET.fromstring(z.read('3D/3dmodel.model'))
    obj=root.find('.//m:object[@id="2"]',nspace);source_vertices=np.asarray([[float(v.get(k))*0.001 for k in ('x','y','z')] for v in obj.findall('.//m:vertex',nspace)])
    tag='{'+nspace['ft']+'}face';source_tris=obj.findall('.//m:triangle',nspace);regions=json.loads(args.regions.read_text())['regions'];result=[]
    for record in regions:
        if not record.get('pass'):raise ValueError('source region failed')
        region=record['inspection'];normal=np.array(region['normal']);normal_axis=int(np.argmax(abs(normal)));axes=[(normal_axis+1)%3,(normal_axis+2)%3];plane=region['centroid_m'][normal_axis];tolerance=args.plane_tolerance_m
        normal_alignment=np.abs(normals[:,normal_axis])/np.maximum(2*area,1e-300);candidate=(np.max(np.abs(xyz[:,:,normal_axis]-plane),axis=1)<=tolerance)&(normal_alignment>=0.95)
        projected=centroid[:,axes];included=np.zeros(len(boundary),dtype=bool)
        source_faces=[t for t in source_tris if int(t.get(tag))==region['face_index']]
        for tri in source_faces:
            p=source_vertices[[int(tri.get(k)) for k in ('v1','v2','v3')]][:,axes];ab=p[1]-p[0];ac=p[2]-p[0];d=ab[0]*ac[1]-ab[1]*ac[0]
            if abs(d)<1e-25:continue
            q=projected-p[0];u=(q[:,0]*ac[1]-q[:,1]*ac[0])/d;v=(ab[0]*q[:,1]-ab[1]*q[:,0])/d;included|=(u>=-1e-9)&(v>=-1e-9)&(u+v<=1+1e-9)
        mask=candidate&included;remesh_area=float(area[mask].sum());remesh_centroid=(np.sum(centroid[mask]*area[mask,None],axis=0)/remesh_area).tolist() if remesh_area else None
        result.append({'name':record['name'],'source_area_m2':region['area_m2'],'remeshed_area_m2':remesh_area,'relative_area_difference':abs(remesh_area/region['area_m2']-1),'source_centroid_m':region['centroid_m'],'remeshed_centroid_m':remesh_centroid,'candidate_triangles':int(mask.sum()),'face_nodes':boundary[mask].tolist(),'method':'approximate triangle centroid classification; not certified boundary identity'})
    original_volume=2.2385458315172025e-5
    report={'fixture':'solidcraft_bracket_object_2','nodes':nv,'tetrahedra':nt,'volume_m3':volume,'relative_volume_difference':abs(volume/original_volume-1),'nonpositive_tets':int((det<=0).sum()),'boundary_faces':len(boundary),'boundary_components':boundary_components,'boundary_nonmanifold_edges':int((edgecounts!=2).sum()),'surface_euler_characteristic':int(len(boundary_nodes)-len(edges)+len(boundary)),'nonmanifold_volume_faces':int((counts>2).sum()),'plane_tolerance_m':args.plane_tolerance_m,'regions':result,'analysis_ready':False,'note':'Research diagnostics; no certified boundary map, surface-distance bound, or finite-element qualification'}
    print(json.dumps(report,indent=2))
if __name__=='__main__':main()
