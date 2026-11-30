#!/usr/bin/env python3
"""Build a bounded, nonuniform force/moment-conservative Hex8 research case."""
import collections,hashlib,json,math,runpy
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks';m=runpy.run_path(str(root/'scripts/inspect-native-six-boundary.py'))
ref=out/'analytic-load-face-comparison.json';reference=json.loads(ref.read_bytes());src_centroid=reference['analytic_centroid_mm'];target=reference['analytic_moment_nm']
nodes=m['nodes'];elements=m['elements'];face_tags=m['face_tags'];v=m['v'];inc=m['inc']
patches={}
for key,name in [('support','F2:bottom'),('load','F2:side:a')]:
    faces=[]
    for (elem,num),tags in face_tags.items():
        hits=[t for t in tags if t[0]==1 and t[2]==name]
        if not hits:continue
        if len(hits)!=1 or any(t[0]==1 and t[2]!=name for t in tags):raise ValueError('ambiguous face')
        ids=tuple(elements[elem][i] for i in v.faces[num-1])
        if inc[tuple(sorted(ids))]!=1:raise ValueError('nonexterior face')
        faces.append(ids)
    if not faces:raise ValueError('empty region')
    patches[key]=faces
points=[];area=0.;first=0.;second=0.
for ids in patches['load']:
    for weights,p,w in v.gauss([nodes[n] for n in ids]):
        if abs(p[2])>1e-8:raise ValueError('nonplanar load face')
        area+=w;first+=p[0]*w;second+=p[0]**2*w;points.append((ids,weights,p,w))
centroid=first/area;variance=second/area-centroid**2
if variance<=0:raise ValueError('degenerate patch')
alpha=(src_centroid[0]-centroid)/variance
loads=collections.defaultdict(float);uniform=collections.defaultdict(float);ratios=[]
for ids,weights,p,w in points:
    rho=1+alpha*(p[0]-centroid);ratios.append(rho)
    for i,n in enumerate(ids):loads[n]+=weights[i]*w*rho/area*(-10);uniform[n]+=weights[i]*w/area*(-10)
node_ratios=[1+alpha*(nodes[n][0]-centroid) for n in loads];min_ratio=min(ratios+node_ratios);max_ratio=max(ratios+node_ratios)
if min_ratio<=0 or max(abs(min_ratio-1),abs(max_ratio-1))>0.01:raise ValueError('TRACTION_DISTORTION_EXCEEDED')
def resultants(forces):
    f=sum(forces.values());moment=[0.,0.,0.]
    for n,fy in forces.items():
        torque=v.cross([x/1000 for x in nodes[n]],[0.,fy,0.]);moment=[a+b for a,b in zip(moment,torque)]
    return {'force_n':[0.,f,0.],'moment_nm':moment,'force_relative_error':abs(f+10)/10,'moment_relative_error':v.norm([a-b for a,b in zip(moment,target)])/v.norm(target)}
fixed=sorted({n for ids in patches['support'] for n in ids});labels=sorted(nodes);indices={n:i for i,n in enumerate(labels)}
case={'mesh':{'nodes_m':[[x/1000 for x in nodes[n]] for n in labels],'cells':[[indices[n] for n in elements[e]] for e in sorted(elements)]},'material':{'young_moduli_pa':[3e9,2.7e9,1.8e9],'shear_moduli_pa':[1e9,0.7e9,0.7e9],'poisson_ratios':[0.2,0.15,0.1],'material_to_part':[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]},'constraints':[{'node':indices[n],'axis':axis,'displacement_m':0.} for n in fixed for axis in range(3)],'forces':[{'node':indices[n],'force_n':[0.,fy,0.]} for n,fy in sorted(loads.items())]}
casepath=out/'native-six-conservative-case.json';casepath.write_text(json.dumps(case,separators=(',',':'))+'\n')
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
report={'case_sha256':sha(casepath),'model_sha256':sha(m['model']),'analytic_reference_sha256':sha(ref),'script_sha256':sha(Path(__file__)),'load_faces':len(patches['load']),'support_faces':len(patches['support']),'loaded_nodes':len(loads),'fixed_nodes':len(fixed),'load_support_shared_nodes':len(set(loads)&set(fixed)),'uniform':resultants(uniform),'corrected':resultants(loads),'traction_model':'explicit linear variation in x; not uniform traction','traction_ratio_min':min_ratio,'traction_ratio_max':max_ratio,'exploratory_distortion_bound':0.01,'gate_force_and_moment_relative':1e-6,'corrected_resultants_pass':all(resultants(loads)[k]<=1e-6 for k in ('force_relative_error','moment_relative_error')),'qualification':'research_only_unqualified','limitations':['modified traction distribution is not the source uniform load','geometry coverage, source face identity and mesh quality remain unqualified','nodal distribution is a single fixture-specific research implementation','synthetic material; no calibration or physical validation']}
(out/'native-six-conservative-load.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
