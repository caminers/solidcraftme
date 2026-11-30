"""Conforming trilinear subdivision of explicit Hex8 cells (research only)."""
CORNERS = [(0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1)]
FACES = [[0,3,2,1],[4,5,6,7],[0,1,5,4],[1,2,6,5],[2,3,7,6],[3,0,4,7]]


def refine(nodes, cells, n=2):
    if not 2 <= n <= 8:
        raise ValueError("refinement must be 2..8")
    denominator = n**3
    result_nodes = [list(p) for p in nodes]
    mapping = {((i,denominator),): i for i in range(len(nodes))}
    children, grids = [], []
    for cell in cells:
        if len(cell) != 8 or len(set(cell)) != 8 or min(cell) < 0 or max(cell) >= len(nodes):
            raise ValueError("invalid cell")
        grid = {}
        for k in range(n+1):
            for j in range(n+1):
                for i in range(n+1):
                    weights = [(i if x else n-i)*(j if y else n-j)*(k if z else n-k) for x,y,z in CORNERS]
                    key = tuple(sorted((cell[a],w) for a,w in enumerate(weights) if w))
                    if key not in mapping:
                        mapping[key] = len(result_nodes)
                        result_nodes.append([sum(nodes[cell[a]][axis]*weights[a] for a in range(8))/denominator for axis in range(3)])
                    grid[(i,j,k)] = mapping[key]
        grids.append(grid)
        for k in range(n):
            for j in range(n):
                for i in range(n):
                    children.append([grid[(i+x,j+y,k+z)] for x,y,z in CORNERS])
    return result_nodes, children, grids


def face_children(grid, side, n=2):
    corners = [CORNERS[i] for i in FACES[side]]
    def at(u,v):
        weights = [(n-u)*(n-v),u*(n-v),u*v,(n-u)*v]
        xyz = tuple(sum(corners[q][axis]*weights[q] for q in range(4))//n for axis in range(3))
        return grid[xyz]
    return [[at(u,v),at(u+1,v),at(u+1,v+1),at(u,v+1)] for v in range(n) for u in range(n)]
