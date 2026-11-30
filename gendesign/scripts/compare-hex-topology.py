#!/usr/bin/env python3
"""Compare Rust Hex8 topology report with independently assembled incidence."""
import hashlib,json,runpy,subprocess
from collections import Counter,defaultdict,deque
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';CASE=OUT/'native-six-relaxed-load-count-2x-case.json';BIN=ROOT/'target/release/examples/mesh_topology_probe'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
ref=runpy.run_path(str(ROOT/'scripts/refine_hex_uniform.py'));case=json.loads(CASE.read_bytes());cells=case['mesh']['cells'];nodes=case['mesh']['nodes_m']
faces=defaultdict(list);used=set();keys=Counter()
for ci,cell in enumerate(cells):
    if len(set(cell))!=8 or min(cell)<0 or max(cell)>=len(nodes):raise ValueError('invalid connectivity')
    keys[tuple(sorted(cell))]+=1;used.update(cell)
    for f in ref['FACES']:
        face=tuple(cell[i] for i in f);faces[tuple(sorted(face))].append((ci,face))
exterior=[v[0][1] for v in faces.values() if len(v)==1];edges=Counter(tuple(sorted((face[i],face[(i+1)%4]))) for face in exterior for i in range(4))
# FACES has a different winding convention from the Rust outward face list;
# opposite orientation is checked on a separately specified outward template.
outward=[[0,3,2,1],[4,5,6,7],[0,1,5,4],[1,2,6,5],[2,3,7,6],[3,0,4,7]]
oriented=defaultdict(list)
for ci,cell in enumerate(cells):
    for f in outward:
        x=tuple(cell[i] for i in f);oriented[tuple(sorted(x))].append((ci,x))
adj=defaultdict(list);wrong=0
for owners in oriented.values():
    if len(owners)==2:
        (i,a),(j,b)=owners;adj[i].append(j);adj[j].append(i)
        wrong+=not any(all(a[k]==b[(start-k)%4] for k in range(4)) for start in range(4))
unseen=set(range(len(cells)));components=0
while unseen:
    components+=1;queue=deque([unseen.pop()])
    while queue:
        for n in adj[queue.popleft()]:
            if n in unseen:unseen.remove(n);queue.append(n)
positions=Counter(tuple(p) for p in nodes)
expected={'exact_coincident_node_groups':sum(v>1 for v in positions.values()),'exact_coincident_extra_nodes':sum(v-1 for v in positions.values()),
 'nodes':len(nodes),'cells':len(cells),'unused_nodes':len(nodes)-len(used),'duplicate_cells':sum(v-1 for v in keys.values()),
 'exterior_faces':len(exterior),'two_owner_faces':sum(len(v)==2 for v in faces.values()),'nonmanifold_faces':sum(len(v)>2 for v in faces.values()),
 'inconsistent_shared_face_orientation':wrong,'exterior_edges_with_incidence_not_two':sum(v!=2 for v in edges.values()),'face_connected_components':components}
rust=json.loads(subprocess.run([str(BIN),str(CASE)],check=True,capture_output=True,text=True,timeout=90).stdout)
if any(rust[k]!=v for k,v in expected.items()):raise ValueError('topology mismatch')
report={'case_sha256':sha(CASE),'rust_executable_sha256':sha(BIN),'rust_source_sha256':sha(ROOT/'crates/analysis/src/mesh_topology.rs'),
 'python_refiner_sha256':sha(ROOT/'scripts/refine_hex_uniform.py'),'script_sha256':sha(Path(__file__)),'independent_counts':expected,
 'rust_report':rust,'counts_match':True,'qualification':'research_only_unqualified',
 'limitations':['same node-index connectivity, no geometric intersection check','near-coincident nodes and hanging surfaces are not detected','no CAD or material qualification']}
(OUT/'relaxed-load-count-topology.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
