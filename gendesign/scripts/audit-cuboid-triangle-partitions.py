#!/usr/bin/env python3
"""Exact-rational intersection audit for every cuboid face diagonal choice."""
import argparse,hashlib,itertools,json
from fractions import Fraction as F
from pathlib import Path

def solve_columns(columns,b):
    """Solve an overdetermined system when selected columns are independent."""
    n=len(columns);rows=[[columns[c][r] for c in range(n)]+[b[r]] for r in range(len(b))];pivot=0
    for col in range(n):
        chosen=next((i for i in range(pivot,len(rows)) if rows[i][col]),None)
        if chosen is None:return None
        rows[pivot],rows[chosen]=rows[chosen],rows[pivot];factor=rows[pivot][col];rows[pivot]=[x/factor for x in rows[pivot]]
        for i in range(len(rows)):
            if i!=pivot and rows[i][col]:
                factor=rows[i][col];rows[i]=[x-factor*y for x,y in zip(rows[i],rows[pivot])]
        pivot+=1
    if any(all(row[j]==0 for j in range(n)) and row[-1]!=0 for row in rows):return None
    return [rows[i][-1] for i in range(n)]
def check_pair(a,b):
    shared=set(a)&set(b);columns=[]
    for p in a:columns.append([F(1),F(0),*map(F,p)])
    for p in b:columns.append([F(0),F(1),*(-F(x) for x in p)])
    rhs=[F(1),F(1),F(0),F(0),F(0)];feasible=False
    for count in range(1,6):
        for chosen in itertools.combinations(range(6),count):
            values=solve_columns([columns[i] for i in chosen],rhs)
            if values is None or any(v<0 for v in values):continue
            feasible=True
            if any(v>0 and ((a[i] if i<3 else b[i-3]) not in shared) for i,v in zip(chosen,values)):raise ValueError('INTERSECTION_EXCEEDS_SHARED_SIMPLEX')
    if feasible!=bool(shared):raise ValueError('SHARED_SIMPLEX_INCONSISTENT')
def main():
    p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    if a.output.exists():raise ValueError('DESTINATION_EXISTS')
    try:check_pair(((0,0,0),(2,0,0),(0,2,0)),((1,0,-1),(1,0,1),(1,1,0)))
    except ValueError:pass
    else:raise ValueError('CROSSING_CONTROL_NOT_DETECTED')
    # Six unit-cube quads, each in cyclic order; both diagonals partition the face.
    faces=[[(0,0,0),(0,1,0),(1,1,0),(1,0,0)],[(0,0,1),(1,0,1),(1,1,1),(0,1,1)],[(0,0,0),(1,0,0),(1,0,1),(0,0,1)],[(1,0,0),(1,1,0),(1,1,1),(1,0,1)],[(1,1,0),(0,1,0),(0,1,1),(1,1,1)],[(0,1,0),(0,0,0),(0,0,1),(0,1,1)]]
    pairs=set()
    for choices in itertools.product(range(2),repeat=6):
        triangles=[]
        for q,choice in zip(faces,choices):
            indices=((0,1,2),(0,2,3)) if choice==0 else ((0,1,3),(1,2,3))
            triangles.extend(tuple(q[i] for i in tri) for tri in indices)
        for x,y in itertools.combinations(triangles,2):pairs.add(tuple(sorted((tuple(sorted(x)),tuple(sorted(y))))))
    for a_tri,b_tri in pairs:check_pair(a_tri,b_tri)
    report={'status':'passed','diagonal_configurations':64,'unique_triangle_pairs':len(pairs),'exact_rational_barycentric_vertex_enumeration':True,'nonadjacent_crossing_control_refused':True,'script_sha256':hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),'limitations':['unit cuboid triangle arrangements only; affine scaling to nonzero axis-aligned bounds is a mathematical inference','not a proof of CAD source identity, floating-point parser correctness or physical qualification','does not inspect arbitrary or warped tessellations']}
    with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps(report,indent=2))
if __name__=='__main__':main()
