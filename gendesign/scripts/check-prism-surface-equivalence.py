#!/usr/bin/env python3
"""Exact parsed-surface equality for cuboid triangles and Cartesian Hex8 partitions."""
import argparse
from fractions import Fraction
import hashlib
import itertools
import json
import math
from pathlib import Path
import xml.etree.ElementTree as ET
import zipfile


def require(condition, message):
    if not condition:
        raise ValueError(message)


def source(path, object_id):
    with zipfile.ZipFile(path) as archive:
        entry = archive.getinfo('3D/3dmodel.model')
        require(entry.file_size <= 1024 * 1024, 'bounded diagnostic XML limit')
        with archive.open(entry) as stream:
            xml = stream.read(1024 * 1024 + 1)
        require(len(xml) <= 1024 * 1024, 'bounded diagnostic XML limit')
    model = ET.fromstring(xml)
    require(model.get('unit') == 'millimeter', 'only explicit millimetre source supported')
    ns = '{http://schemas.microsoft.com/3dmanufacturing/core/2015/02}'
    require(model.tag == ns + 'model', 'unsupported model namespace/root')
    items = model.findall(ns + 'build/' + ns + 'item')
    require(len(items) == 1 and items[0].get('objectid') == str(object_id), 'one selected build object required')
    require(items[0].get('transform') is None, 'build transforms unsupported by this exact diagnostic')
    objects = [x for x in model.findall(ns + 'resources/' + ns + 'object') if x.get('id') == str(object_id)]
    require(len(objects) == 1 and objects[0].find(ns + 'components') is None, 'selected direct mesh required')
    mesh = objects[0].find(ns + 'mesh')
    require(mesh is not None, 'source mesh missing')
    vertices = [tuple(Fraction(v.get(a)) / 1000 for a in ('x', 'y', 'z')) for v in mesh.findall(ns + 'vertices/' + ns + 'vertex')]
    triangles = [tuple(int(t.get(a)) for a in ('v1', 'v2', 'v3')) for t in mesh.findall(ns + 'triangles/' + ns + 'triangle')]
    return vertices, triangles


def certify(vertices, triangles, mesh):
    require(len(vertices) == 8 and len(set(vertices)) == 8 and len(triangles) == 12, 'eight corners/twelve triangles required')
    bounds = [(min(p[a] for p in vertices), max(p[a] for p in vertices)) for a in range(3)]
    require(all(lo < hi for lo, hi in bounds) and set(vertices) == set(itertools.product(*bounds)), 'source is not a cuboid corner set')
    faces = {}
    for triangle in triangles:
        require(len(set(triangle)) == 3 and all(0 <= i < 8 for i in triangle), 'invalid triangle indices')
        points = [vertices[i] for i in triangle]
        fixed = [a for a in range(3) if len({p[a] for p in points}) == 1]
        require(len(fixed) == 1, 'triangle is not a nondegenerate face triangle')
        axis = fixed[0]
        side = int(points[0][axis] == bounds[axis][1])
        require(points[0][axis] == bounds[axis][side], 'triangle outside cuboid boundary')
        u, v = ([points[i][a] - points[0][a] for a in range(3)] for i in (1, 2))
        normal = [u[1]*v[2]-u[2]*v[1], u[2]*v[0]-u[0]*v[2], u[0]*v[1]-u[1]*v[0]]
        require(normal[axis] * (1 if side else -1) > 0, 'source triangle not outward oriented')
        faces.setdefault((axis, side), []).append(set(points))
    require(set(faces) == set(itertools.product(range(3), range(2))), 'source face missing')
    for (axis, side), pair in faces.items():
        require(len(pair) == 2 and len(pair[0] | pair[1]) == 4, 'two distinct face triangles required')
        common = list(pair[0] & pair[1])
        require(len(common) == 2 and all(common[0][a] != common[1][a] for a in range(3) if a != axis), 'triangles must meet on the rectangle diagonal')
    require(set(mesh) == {'nodes_m', 'cells'}, 'unsupported mesh structure')
    nodes, cells = mesh['nodes_m'], mesh['cells']
    require(8 <= len(nodes) <= 135000 and 1 <= len(cells) <= 120000, 'bounded diagnostic mesh limit')
    require(all(len(p) == 3 and all(isinstance(x, (int, float)) and not isinstance(x, bool) and math.isfinite(x) for x in p) for p in nodes), 'invalid mesh coordinates')
    positions = [tuple(float(x) for x in p) for p in nodes]
    require(len(set(positions)) == len(positions), 'duplicate mesh positions')
    axes = [sorted({p[a] for p in positions}) for a in range(3)]
    require(all(len(a) >= 2 for a in axes), 'nonvolumetric mesh')
    require(all((Fraction.from_float(axes[a][0]), Fraction.from_float(axes[a][-1])) == bounds[a] for a in range(3)), 'exact parsed boundary equality not established')
    require(len(nodes) == math.prod(len(a) for a in axes), 'incomplete Cartesian node set')
    index = [{x: i for i, x in enumerate(a)} for a in axes]
    grid = [tuple(index[a][p[a]] for a in range(3)) for p in positions]
    counts = [len(a) - 1 for a in axes]
    require(len(cells) == math.prod(counts), 'incomplete Cartesian cell count')
    visited = set()
    for cell in cells:
        require(len(cell) == 8 and all(isinstance(i, int) and not isinstance(i, bool) and 0 <= i < len(nodes) for i in cell), 'invalid Hex8 indices')
        i, j, k = grid[cell[0]]
        require(i < counts[0] and j < counts[1] and k < counts[2], 'invalid lower corner')
        expected = [(i,j,k),(i+1,j,k),(i+1,j+1,k),(i,j+1,k),(i,j,k+1),(i+1,j,k+1),(i+1,j+1,k+1),(i,j+1,k+1)]
        require([grid[n] for n in cell] == expected, 'nonadjacent, warped or misordered cell')
        require((i,j,k) not in visited, 'duplicate Cartesian cell')
        visited.add((i,j,k))
    # Distinct valid lower corners with the full product cardinality cover every
    # Cartesian interval box. Positive axis intervals give affine injective cells;
    # their union and boundary are the complete source cuboid and six rectangles.
    return {'status': 'exact_parsed_surface_equivalence', 'nodes': len(nodes), 'cells': len(cells),
        'axis_intervals': counts, 'bounds_m_exact': [[str(v) for v in b] for b in bounds],
        'source_to_mesh_surface_upper_m': 0, 'mesh_to_source_surface_upper_m': 0,
        'analysis_admitted': False, 'limitations': ['exact parsed 3MF rational and binary64 mesh representations only',
            'supports the declared cuboid/Cartesian family; other geometry refused',
            'native CAD fidelity, face-tag identity and physical applicability not established',
            'predicate implementation has controls, not independent formal certification']}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--surface', type=Path, required=True)
    parser.add_argument('--object', type=int, required=True)
    parser.add_argument('--mesh', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    require(not args.output.exists(), 'output exists')
    require(args.mesh.stat().st_size <= 32 * 1024 * 1024, 'mesh file limit')
    vertices, triangles = source(args.surface, args.object)
    result = certify(vertices, triangles, json.loads(args.mesh.read_bytes()))
    sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
    result.update(source_sha256=sha(args.surface), mesh_sha256=sha(args.mesh), object_id=args.object, script_sha256=sha(Path(__file__)))
    args.output.write_text(json.dumps(result, indent=2) + '\n')
    print(json.dumps({'status': result['status'], 'cells': result['cells']}))


if __name__ == '__main__':
    main()
