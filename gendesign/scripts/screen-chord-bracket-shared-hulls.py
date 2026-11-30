#!/usr/bin/env python3
"""Exact sufficient contact-plane screen for shared-node bracket cells."""
import argparse
from collections import Counter,defaultdict
import hashlib
import importlib.util
import itertools
import json
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
MESH=ROOT/'outputs/stage2-benchmarks/bracket-chord-expanded-trial-fixed-20261027/mesh.json'
INDEX=ROOT/'outputs/stage2-benchmarks/bracket-chord-nonshared-hulls-20261027.json'
HELPER=ROOT/'scripts/check-shared-hex-hulls.py'
CAP=500_000

def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--unresolved',type=Path,required=True);a=p.parse_args()
    if a.output.exists() or a.unresolved.exists():raise ValueError('OUTPUT_EXISTS')
    idx=json.loads(INDEX.read_bytes())
    if idx['mesh_sha256']!=sha(MESH) or idx['full_direct_aabb_queries_checked']!=idx['cells']:raise ValueError('INDEX_IDENTITY')
    data=json.loads(MESH.read_bytes());nodes=data['nodes_m'];cells=data['cells']
    spec=importlib.util.spec_from_file_location('shared_helper',HELPER);helper=importlib.util.module_from_spec(spec);spec.loader.exec_module(helper)
    cube=[(0,0,0),(2,0,0),(2,2,0),(0,2,0),(0,0,2),(2,0,2),(2,2,2),(0,2,2)]
    for shift in [(2,0,0),(2,2,0),(2,2,2)]:
        other=[tuple(q[i]+shift[i] for i in range(3)) for q in cube]
        if not helper.certify(cube,other,sorted(set(cube)&set(other))):raise ValueError('CONTACT_CONTROL_FAILED')
    if helper.certify(cube,[(x+1,y,z) for x,y,z in cube],[(2,0,0)]):raise ValueError('OVERLAP_CONTROL_FAILED')
    ratios=[[float(v).as_integer_ratio() for v in node] for node in nodes];den=max(d for n in ratios for _,d in n)
    points=[tuple(n*(den//d) for n,d in node) for node in ratios];by_node=defaultdict(list)
    for i,cell in enumerate(cells):
        if len(cell)!=8 or len(set(cell))!=8 or min(cell)<0 or max(cell)>=len(nodes):raise ValueError('MESH_INVALID')
        for n in cell:by_node[n].append(i)
    pairs=set()
    for incident in by_node.values():
        pairs.update(itertools.combinations(incident,2))
        if len(pairs)>CAP:raise ValueError('PAIR_LIMIT')
    if len(pairs)!=idx['shared_index_pairs_skipped']:raise ValueError('PAIR_COUNT_MISMATCH')
    counts=Counter();unresolved=[]
    for i,j in sorted(pairs):
        left,right=cells[i],cells[j];common=frozenset(left)&frozenset(right)
        if len(common)==1:kind='vertex'
        elif len(common)==2 and common in helper.features(left,helper.EDGES) and common in helper.features(right,helper.EDGES):kind='edge'
        elif len(common)==4 and common in helper.features(left,helper.FACES) and common in helper.features(right,helper.FACES):kind='face'
        else:kind='unsupported'
        counts[kind+'_pairs']+=1
        certified=kind!='unsupported' and helper.certify([points[n] for n in left],[points[n] for n in right],[points[n] for n in sorted(common)])
        counts[kind+('_certified' if certified else '_inconclusive')]+=1
        if not certified:unresolved.append({'cells':[i,j],'kind':kind,'shared_nodes':sorted(common)})
    a.unresolved.write_text(json.dumps(unresolved,separators=(',',':'))+'\n')
    report={'status':'completed_nonadmitting_screen','shared_pairs':len(pairs),'counts':dict(counts),'inconclusive_count':len(unresolved),
            'unresolved_sha256':sha(a.unresolved),'mesh_sha256':sha(MESH),'index_audit_sha256':sha(INDEX),'helper_sha256':sha(HELPER),'script_sha256':sha(Path(__file__)),
            'qualification':'research_only_unqualified','limitations':['sufficient exact plane predicates; inconclusive does not prove overlap','shared hull separation does not alone prove bilinear boundary injectivity or individual cell injectivity','no exact CAD or physical material qualification']}
    with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps({k:v for k,v in report.items() if k in ('status','shared_pairs','counts','inconclusive_count')},indent=2))

if __name__=='__main__':main()
