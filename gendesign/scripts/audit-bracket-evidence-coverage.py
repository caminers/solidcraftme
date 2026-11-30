#!/usr/bin/env python3
"""Reconcile per-cell and pairwise mesh evidence by exact mesh identity."""
import argparse
from collections import Counter,defaultdict
import hashlib,itertools,json
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks'
FILES={'binding':BASE/'bracket-current-cell-evidence-binding-20261027.json','aabb':BASE/'bracket-exact-cell-aabb-20261027.json','shared':BASE/'bracket-chord-shared-hulls-20261027.json','planar':BASE/'bracket-chord-planar-shared-faces-20261027.json','planar_audit':BASE/'bracket-chord-planar-shared-faces-audit-20261027.json','warped':BASE/'bracket-chord-warped-closed-cells-20261027.json','monotone':BASE/'bracket-cell-symmetric-minors-20261027.json','pmatrix':BASE/'bracket-cell-p-matrix-20261027.json','symbolic':BASE/'bracket-cell-p-matrix-symbolic-audit-20261027.json'}
MESH=BASE/'bracket-chord-expanded-trial-fixed-20261027/mesh.json'
FACES=((0,1,2,3),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7));EDGES={tuple(sorted((f[k],f[(k+1)%4]))) for f in FACES for k in range(4)}
def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--output',type=Path,required=True);a=parser.parse_args()
    if a.output.exists():raise ValueError('OUTPUT_EXISTS')
    data=json.loads(MESH.read_bytes());cells=data['cells']; evidence={k:json.loads(v.read_bytes()) for k,v in FILES.items()};mesh_sha=sha(MESH)
    if evidence['binding']['screen_mesh_sha256']!=mesh_sha or any(evidence[k]['mesh_sha256']!=mesh_sha for k in FILES if k!='binding'):raise ValueError('MESH_IDENTITY')
    if evidence['binding']['cells']!=len(cells) or evidence['binding']['analysis_admitted'] is not False:raise ValueError('BINDING')
    by_node=defaultdict(list)
    for i,cell in enumerate(cells):
        if len(cell)!=8 or len(set(cell))!=8:raise ValueError('CELL_INVALID')
        for n in cell:by_node[n].append(i)
    pairs=set()
    for entries in by_node.values():pairs.update(itertools.combinations(entries,2))
    counts=Counter()
    for i,j in pairs:
        left,right=cells[i],cells[j];common=frozenset(left)&frozenset(right)
        if len(common)==1:kind='vertex'
        elif len(common)==2 and common in {frozenset(left[k] for k in e) for e in EDGES} and common in {frozenset(right[k] for k in e) for e in EDGES}:kind='edge'
        elif len(common)==4 and common in {frozenset(left[k] for k in f) for f in FACES} and common in {frozenset(right[k] for k in f) for f in FACES}:kind='face'
        else:kind='unsupported'
        counts[kind]+=1
    shared=evidence['shared']['counts'];planar=evidence['planar'];warped=evidence['warped'];aabb=evidence['aabb'];mono=evidence['monotone'];pm=evidence['pmatrix'];sym=evidence['symbolic']
    if counts['unsupported'] or len(pairs)!=evidence['shared']['shared_pairs'] or any(counts[k]!=shared[k+'_pairs'] for k in ('vertex','edge','face')):raise ValueError('PAIR_CLASSIFICATION')
    if shared['vertex_certified']!=counts['vertex'] or shared['edge_certified']!=counts['edge'] or planar['counts']['convex_planar_face']!=shared['face_certified'] or warped['counts']['closed_images_separated_except_shared_face']!=shared['face_inconclusive']:raise ValueError('PAIR_COVERAGE')
    if evidence['planar_audit']['prior_sha256']!=sha(FILES['planar']) or evidence['planar_audit']['counts']['planar_convex_hull']!=shared['face_certified'] or warped['input_pairs_sha256']!=evidence['shared']['unresolved_sha256']:raise ValueError('AUDIT_LINK')
    if aabb['counts'].get('nonshared_overlap',0)!=0 or aabb['counts']['closed_aabb_overlap_pairs']!=len(pairs) or aabb['counts']['shared_overlap']!=len(pairs):raise ValueError('AABB_COVERAGE')
    if mono['counts']['strict_monotonicity_certified']+pm['counts']['p_matrix_certified']!=len(cells) or mono['counts']['inconclusive']!=pm['revisited'] or sym['prior_sha256']!=sha(FILES['pmatrix']) or sym['counts']['certified']!=pm['counts']['p_matrix_certified']:raise ValueError('CELL_COVERAGE')
    report={'status':'research_geometry_screen_coverage_reconciled','qualification':'research_only_unqualified','analysis_admitted':False,'mesh_sha256':mesh_sha,'binding_sha256':sha(FILES['binding']),'cells':len(cells),'shared_pair_counts':dict(counts),'nonshared_aabb_overlaps':0,'plane_certified_face_pairs':shared['face_certified'],'warped_face_pairs':shared['face_inconclusive'],'evidence_sha256':{k:sha(v) for k,v in FILES.items()},'script_sha256':sha(Path(__file__)),
       'limitations':['reconciles receipts and independently enumerates shared-node pair classes but does not rerun every geometric predicate','predicate proofs and numerical implementations require independent review','source tessellation and chord-adjusted mesh do not establish native CAD fidelity','no physical calibration, refinement acceptance or production admission']}
    with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps(report,indent=2))
if __name__=='__main__':main()
