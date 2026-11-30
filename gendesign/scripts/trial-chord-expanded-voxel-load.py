#!/usr/bin/env python3
"""Trial chord-expanded boundary mapping; exploratory and non-admitting."""
import argparse
from collections import Counter
import hashlib
import json
import math
from pathlib import Path
import subprocess
import numpy as np
import shapely
from scipy.sparse import lil_matrix
from scipy.sparse.linalg import spsolve
from shapely.geometry import Point, Polygon
from shapely.ops import nearest_points

ROOT=Path(__file__).resolve().parents[1]
BASE=ROOT/'outputs/stage2-benchmarks/bracket-corrected-support-projection-20261027'
PROBE=Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/planar_overlap_probe')
JAC=Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/exact_jacobian_probe')
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()

def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args();a.output.mkdir(exist_ok=False)
 receipt=json.loads((BASE/'receipt.json').read_bytes());requests={}
 for row in receipt['results']:
  path=BASE/(row['name']+'-input.json')
  if row['status']!='computed' or sha(path)!=row['input_sha256']:raise ValueError('INPUT_IDENTITY')
  requests[row['name']]=json.loads(path.read_bytes())
 support,load=requests['support'],requests['load']
 if support['mesh']!=load['mesh']:raise ValueError('MESH_MISMATCH')
 nodes=np.asarray(load['mesh']['nodes_m']);l=load['load'];origin,u,v=map(np.asarray,(l['plane_origin_m'],l['plane_u'],l['plane_v']))
 def project(q):return (float((q-origin)@u),float((q-origin)@v))
 polys=[Polygon([project(np.asarray(q)) for q in tri]) for tri in l['source_triangles_m']]
 if any(not g.is_valid or g.area<=0 for g in polys):raise ValueError('SOURCE_INVALID')
 source=shapely.union_all(polys)
 if source.is_empty or not source.is_valid:raise ValueError('SOURCE_INVALID')
 edges=Counter(tuple(sorted((f[i],f[(i+1)%4]))) for f in l['faces'] for i in range(4))
 if any(n not in (1,2) for n in edges.values()):raise ValueError('LOAD_FACE_NONMANIFOLD')
 boundary=set(i for e,n in edges.items() if n==1 for i in e);fixed=set(i for f in support['load']['faces'] for i in f);moves=[]
 for i in sorted(boundary):
  point=Point(project(nodes[i]));distance=point.distance(source.boundary)
  if distance<=1e-9:continue
  if i in fixed or distance>0.001:raise ValueError('UNSAFE_MOVE')
  q=nearest_points(point,source.boundary)[1];delta=(q.x-point.x)*u+(q.y-point.y)*v;nodes[i]+=delta
  moves.append({'node':i,'distance_m':float(distance),'delta_m':delta.tolist()})
 if not moves:raise ValueError('NO_MOVES')
 # Predeclared: alter only the eight witnessed midpoint nodes, targeting a
 # positive 1e-8 m² turn while leaving their neighbors and support fixed.
 # This changes the projected boundary; the resulting geometry is not exact CAD.
 witness_path=ROOT/'outputs/stage2-benchmarks/bracket-projection-boundary-obstruction-final-20261027.json'
 witness=json.loads(witness_path.read_bytes())
 if witness['baseline_input_sha256']!=sha(BASE/'load-input.json'):raise ValueError('WITNESS_BASE_IDENTITY')
 original_nodes=np.asarray(load['mesh']['nodes_m']); corrections=[]
 triples=[w['fixed_boundary_triple'] for w in witness['witnesses']]
 centers={t[1] for t in triples}
 if len(centers)!=len(triples) or any(t[0] in centers or t[2] in centers for t in triples):raise ValueError('WITNESS_OVERLAP')
 for record in witness['witnesses']:
  node_a,node_b,node_c=record['fixed_boundary_triple']
  if node_b in fixed or not {node_a,node_b,node_c}<=boundary or record['baseline_turn_m2']<=0:raise ValueError('WITNESS_INVALID')
  pa,pb,pc=map(lambda i:np.array(project(nodes[i])),(node_a,node_b,node_c));edge=pc-pa
  gradient=np.array([edge[1],-edge[0]]);den=float(gradient@gradient)
  if not math.isfinite(den) or den<=0:raise ValueError('WITNESS_DEGENERATE')
  old=float((pb[0]-pa[0])*edge[1]-(pb[1]-pa[1])*edge[0]);target=1e-8
  delta2=((target-old)/den)*gradient;delta=delta2[0]*u+delta2[1]*v
  if float(np.linalg.norm(delta))>0.0005:raise ValueError('CHORD_MOVE_LIMIT')
  nodes[node_b]+=delta
  corrections.append({'node':node_b,'delta_m':delta.tolist(),'initial_turn_m2':old,'target_turn_m2':target})
 # Rebuild boundary displacements relative to the original mesh, including chord changes.
 move_map={m['node']:m for m in moves}
 for item in corrections:
  i=item['node'];delta=nodes[i]-original_nodes[i];distance=float(np.linalg.norm(delta))
  if distance>0.001:raise ValueError('BOUNDARY_MOVE_LIMIT')
  move_map[i]={'node':i,'distance_m':distance,'delta_m':delta.tolist(),'kind':'chord_expansion'}
 moves=list(move_map.values())
 # Fixed boundary displacement is interpolated through all other load-patch
 # nodes, except support-protected nodes which are fixed at zero displacement.
 # The Laplacian is topological and makes no claim about physical elasticity.
 adjacency={i:set() for face in l['faces'] for i in face}
 for face in l['faces']:
  for k in range(4):
   i,j=face[k],face[(k+1)%4];adjacency[i].add(j);adjacency[j].add(i)
 fixed_nodes=boundary | (fixed & set(adjacency));unknown=sorted(set(adjacency)-fixed_nodes)
 seen=set(fixed_nodes);stack=list(fixed_nodes)
 while stack:
  i=stack.pop()
  for j in adjacency[i]-seen:seen.add(j);stack.append(j)
 if seen!=set(adjacency):raise ValueError('UNANCHORED_PATCH_COMPONENT')
 indices={node:k for k,node in enumerate(unknown)};matrix=lil_matrix((len(unknown),len(unknown)));rhs=np.zeros((len(unknown),3));displacements={m['node']:np.array(m['delta_m']) for m in moves}
 for node,k in indices.items():
  neighbors=adjacency[node]
  if not neighbors:raise ValueError('ISOLATED_PATCH_NODE')
  matrix[k,k]=len(neighbors)
  for other in neighbors:
   if other in indices:matrix[k,indices[other]]=-1
   else:rhs[k]+=displacements.get(other,np.zeros(3))
 if unknown:
  delta=np.asarray(spsolve(matrix.tocsr(),rhs))
  if delta.shape!=(len(unknown),3) or not np.all(np.isfinite(delta)):raise ValueError('HARMONIC_SOLUTION_INVALID')
  for node,k in indices.items():
   distance=float(np.linalg.norm(delta[k]))
   if distance>0.001:raise ValueError('HARMONIC_MOVEMENT_LIMIT')
   if distance>0:
    nodes[node]+=delta[k];moves.append({'node':node,'distance_m':distance,'delta_m':delta[k].tolist(),'kind':'harmonic_interior'})
 mesh=load['mesh'];mesh['nodes_m']=nodes.tolist();mesh_path=a.output/'mesh.json';mesh_path.write_text(json.dumps(mesh,separators=(',',':'),allow_nan=False));results=[]
 for name,req in requests.items():
  req['mesh']=mesh;inp=a.output/(name+'-input.json');out=a.output/(name+'-result.json');inp.write_text(json.dumps(req,separators=(',',':'),allow_nan=False))
  run=subprocess.run([str(PROBE),str(inp)],capture_output=True,text=True,timeout=180)
  if run.returncode:
   out.write_text(json.dumps({'error':run.stderr.strip()},indent=2)+'\n');results.append({'name':name,'status':'refused','error':run.stderr.strip(),'input_sha256':sha(inp)});continue
  d=json.loads(run.stdout);out.write_text(json.dumps(d,indent=2)+'\n');norm=lambda x:math.sqrt(sum(v*v for v in x));f=norm([x-y for x,y in zip(d['source_force_n'],d['transferred_force_n'])])/norm(d['source_force_n']);m=norm([x-y for x,y in zip(d['source_moment_nm'],d['transferred_moment_nm'])])/norm(d['source_moment_nm']);ok=d['uncovered_fraction']<=.01 and (d['excess_mesh_fraction']<=.01 if name=='support' else f<=1e-6 and m<=1e-6)
  results.append({'name':name,'status':'computed','uncovered_fraction':d['uncovered_fraction'],'excess_mesh_fraction':d['excess_mesh_fraction'],'relative_force_error':f,'relative_moment_error':m,'screen_passed':ok,'input_sha256':sha(inp),'result_sha256':sha(out)})
 fixture=json.loads((BASE/'jacobian-case.json').read_bytes());fixture['mesh']=mesh;case=a.output/'jacobian-case.json';case.write_text(json.dumps(fixture,separators=(',',':'),allow_nan=False));r=subprocess.run([str(JAC),str(case)],capture_output=True,text=True,timeout=180);jp=a.output/'jacobian.json';jp.write_text(r.stdout if r.returncode==0 else json.dumps({'error':r.stderr.strip()}))
 report={'status':'diagnostic_only','method':'chord_expanded_harmonic_load_patch_v1','chord_turn_target_m2':1e-8,'witness_sha256':sha(witness_path),'chord_corrections':corrections,'interior_nodes':len(unknown),'boundary_nodes':len(boundary),'protected_support_nodes':len(boundary&fixed),'moves':moves,'results':results,'jacobian_exit':r.returncode,'jacobian_sha256':sha(jp),'mesh_sha256':sha(mesh_path),'baseline_receipt_sha256':sha(BASE/'receipt.json'),'script_sha256':sha(Path(__file__)),'probe_sha256':sha(PROBE),'jacobian_binary_sha256':sha(JAC),'limitations':['chord expansion intentionally extends the mesh into the hole; floating projection and smoothing are not exact CAD','no proof of injectivity or support and load correspondence','no physical calibration or production admission']};(a.output/'receipt.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({k:v for k,v in report.items() if k!='moves'},indent=2))
if __name__=='__main__':main()
