#!/usr/bin/env python3
"""Generate the PLA / Ender-3 S1 S2-10 coupon geometries as ASCII STL files.

Dependency-free (Python 3.8+ standard library only). Every coupon is written in
millimetres, Z-up, already oriented as it is to be printed on the build plate,
with its XY bounding box centred on the 220 x 220 mm bed (centre 110, 110) and
its lowest point on z = 0. Because the material frame is defined as
1 = build-plate X, 2 = build-plate Y, 3 = build Z, the print coordinates ARE
material coordinates; each geometry's `specimen_to_material` matrix (columns =
specimen axes x_s, y_s, z_s expressed in the material frame) is also the
rotation used to place the part, so the STL and the CSV cannot disagree.

For each geometry the script also writes a zero-wall modifier volume (an
axis-aligned box 1 mm larger than the part in X and Y and 1 mm taller) for
slicers that apply per-region settings via modifier meshes.

After writing, every STL is parsed back from disk and checked:
  * edge-manifold: every undirected edge is shared by exactly two facets and
    every directed edge occurs once (consistent winding);
  * no degenerate facets; Euler characteristic V - E + F = 2 (closed genus-0);
  * positive signed volume equal to the analytic prism volume;
  * bounding box inside the Ender-3 S1 build volume 220 x 220 x 270 mm.

The output is deterministic (no timestamps), so re-running reproduces the same
bytes and hashes. Nothing here is a measurement. Dimensions marked in
geometry.json as `verify_against_purchased_standard` come from secondary
sources or memory and must be checked against the purchased standard before
the recipe and specimen plan are frozen.

Usage:
  python3 generate_coupons.py [--layer-height 0.20] [--first-layer-height 0.20]
                              [--out DIR]
"""
import argparse
import hashlib
import json
import math
import sys
from pathlib import Path

BED_X, BED_Y, BED_Z = 220.0, 220.0, 270.0
BED_CENTRE = (110.0, 110.0)
S2 = math.sqrt(0.5)

# ---------------------------------------------------------------------------
# geometry helpers
# ---------------------------------------------------------------------------

def rect(length, width):
    return [(0.0, 0.0), (length, 0.0), (length, width), (0.0, width)]


def vnotch_outline(length, width, depth, root_radius, arc_segments=12):
    """D5379-style double-V-notched beam outline in the (u, v) plane, CCW.

    u runs along the beam length, v across the width. Both notches are centred
    at u = length / 2, have a 90-degree included angle (flanks at 45 degrees)
    and a circular root of the given radius whose extreme point lies at the
    stated depth from the edge.
    """
    cx = length / 2.0
    r = root_radius
    pts = [(0.0, 0.0)]
    # bottom notch (opens towards v = 0); circle centre below the root apex
    cyb = depth - r
    tl = (cx - r * S2, cyb + r * S2)          # tangent point, left flank
    xs = tl[0] - tl[1]                         # left flank meets v = 0
    pts.append((xs, 0.0))
    pts.append(tl)
    for k in range(1, arc_segments):
        a = math.radians(135.0 - 90.0 * k / arc_segments)
        pts.append((cx + r * math.cos(a), cyb + r * math.sin(a)))
    tr = (cx + r * S2, cyb + r * S2)
    pts.append(tr)
    pts.append((tr[0] + tr[1], 0.0))
    pts.append((length, 0.0))
    pts.append((length, width))
    # top notch (opens towards v = width)
    cyt = width - depth + r
    tr2 = (cx + r * S2, cyt - r * S2)
    pts.append((tr2[0] + (width - tr2[1]), width))
    pts.append(tr2)
    for k in range(1, arc_segments):
        a = math.radians(-45.0 - 90.0 * k / arc_segments)
        pts.append((cx + r * math.cos(a), cyt + r * math.sin(a)))
    tl2 = (cx - r * S2, cyt - r * S2)
    pts.append(tl2)
    pts.append((tl2[0] - (width - tl2[1]), width))
    pts.append((0.0, width))
    return pts


def parallelogram_13(height, width):
    """Outline of the 45-degree 1-3 plane coupon in (u, v): u along x_s, v along y_s.

    x_s = (1,0,1)/sqrt2, y_s = (-1,0,1)/sqrt2, so print z = (u + v)/sqrt2.
    The ends are cut horizontally (z = 0 and z = height) so the part stands on
    the bed. Region: 0 <= v <= width and 0 <= u + v <= height*sqrt2.
    """
    h = height * math.sqrt(2.0)
    return [(0.0, 0.0), (h, 0.0), (h - width, width), (-width, width)]


def polygon_area(poly):
    a = 0.0
    for i in range(len(poly)):
        x1, y1 = poly[i]
        x2, y2 = poly[(i + 1) % len(poly)]
        a += x1 * y2 - x2 * y1
    return a / 2.0


def _cross(o, a, b):
    return (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])


def _in_tri(p, a, b, c):
    d1, d2, d3 = _cross(a, b, p), _cross(b, c, p), _cross(c, a, p)
    neg = d1 < -1e-12 or d2 < -1e-12 or d3 < -1e-12
    pos = d1 > 1e-12 or d2 > 1e-12 or d3 > 1e-12
    return not (neg and pos)


def ear_clip(poly):
    """Triangulate a simple CCW polygon; returns index triples (CCW)."""
    idx = list(range(len(poly)))
    tris = []
    guard = 0
    while len(idx) > 3:
        guard += 1
        if guard > 10000:
            raise RuntimeError('ear clipping failed')
        n = len(idx)
        for k in range(n):
            i0, i1, i2 = idx[(k - 1) % n], idx[k], idx[(k + 1) % n]
            a, b, c = poly[i0], poly[i1], poly[i2]
            if _cross(a, b, c) <= 1e-12:
                continue  # reflex or collinear
            if any(_in_tri(poly[j], a, b, c) for j in idx if j not in (i0, i1, i2)):
                continue
            tris.append((i0, i1, i2))
            del idx[k]
            break
        else:
            raise RuntimeError('no ear found; polygon not simple/CCW')
    tris.append(tuple(idx))
    return tris


def extrude(poly, thickness):
    """Closed prism over the CCW polygon from w = 0 to w = thickness (outward normals)."""
    if polygon_area(poly) <= 0:
        raise ValueError('polygon must be CCW')
    n = len(poly)
    tris = []
    for (i, j, k) in ear_clip(poly):
        a, b, c = poly[i], poly[j], poly[k]
        tris.append(((a[0], a[1], 0.0), (c[0], c[1], 0.0), (b[0], b[1], 0.0)))  # bottom, -w
        tris.append(((a[0], a[1], thickness), (b[0], b[1], thickness), (c[0], c[1], thickness)))  # top
    for i in range(n):
        p, q = poly[i], poly[(i + 1) % n]
        p0, q0 = (p[0], p[1], 0.0), (q[0], q[1], 0.0)
        p1, q1 = (p[0], p[1], thickness), (q[0], q[1], thickness)
        tris.append((p0, q0, q1))
        tris.append((p0, q1, p1))
    return tris


def matvec(m, v):
    return tuple(sum(m[r][c] * v[c] for c in range(3)) for r in range(3))


def place(tris, m):
    """Rotate local (u, v, w) by m (columns = specimen axes in print frame);
    centre XY on the bed and put the lowest point on z = 0."""
    out = [tuple(matvec(m, p) for p in t) for t in tris]
    xs = [p[0] for t in out for p in t]
    ys = [p[1] for t in out for p in t]
    zs = [p[2] for t in out for p in t]
    off = (BED_CENTRE[0] - (min(xs) + max(xs)) / 2.0,
           BED_CENTRE[1] - (min(ys) + max(ys)) / 2.0,
           -min(zs))
    placed = [tuple((p[0] + off[0], p[1] + off[1], p[2] + off[2]) for p in t) for t in out]
    return placed, off


def fmt(x):
    s = '%.6f' % x
    return '0.000000' if s == '-0.000000' else s


def write_ascii_stl(path, name, tris):
    lines = ['solid %s' % name]
    for a, b, c in tris:
        u = (b[0] - a[0], b[1] - a[1], b[2] - a[2])
        v = (c[0] - a[0], c[1] - a[1], c[2] - a[2])
        nrm = (u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0])
        ln = math.sqrt(sum(x * x for x in nrm)) or 1.0
        lines.append('  facet normal %s %s %s' % tuple(fmt(x / ln) for x in nrm))
        lines.append('    outer loop')
        for p in (a, b, c):
            lines.append('      vertex %s %s %s' % tuple(fmt(x) for x in p))
        lines.append('    endloop')
        lines.append('  endfacet')
    lines.append('endsolid %s' % name)
    data = ('\n'.join(lines) + '\n').encode('ascii')
    path.write_bytes(data)
    return hashlib.sha256(data).hexdigest()


def box_tris(lo, hi):
    poly = rect(hi[0] - lo[0], hi[1] - lo[1])
    t = extrude(poly, hi[2] - lo[2])
    return [tuple((p[0] + lo[0], p[1] + lo[1], p[2] + lo[2]) for p in tri) for tri in t]


# ---------------------------------------------------------------------------
# verification (on the bytes actually written)
# ---------------------------------------------------------------------------

def parse_ascii_stl(path):
    tris, cur = [], []
    for line in path.read_text(encoding='ascii').splitlines():
        s = line.split()
        if s and s[0] == 'vertex':
            cur.append(tuple(s[1:4]))
            if len(cur) == 3:
                tris.append(tuple(cur))
                cur = []
    if cur:
        raise ValueError('dangling vertex')
    return tris


def check_stl(path, expected_volume):
    tris = parse_ascii_stl(path)
    directed, undirected, verts = {}, {}, set()
    vol = 0.0
    degenerate = 0
    for t in tris:
        p = [tuple(float(x) for x in v) for v in t]
        u = [p[1][i] - p[0][i] for i in range(3)]
        w = [p[2][i] - p[0][i] for i in range(3)]
        cr = (u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0])
        if math.sqrt(sum(c * c for c in cr)) < 1e-9:
            degenerate += 1
        vol += (p[0][0] * (p[1][1] * p[2][2] - p[1][2] * p[2][1])
                - p[0][1] * (p[1][0] * p[2][2] - p[1][2] * p[2][0])
                + p[0][2] * (p[1][0] * p[2][1] - p[1][1] * p[2][0])) / 6.0
        for i in range(3):
            a, b = t[i], t[(i + 1) % 3]
            verts.add(a)
            directed[(a, b)] = directed.get((a, b), 0) + 1
            key = (a, b) if a < b else (b, a)
            undirected[key] = undirected.get(key, 0) + 1
    xs = [float(v[0]) for t in tris for v in t]
    ys = [float(v[1]) for t in tris for v in t]
    zs = [float(v[2]) for t in tris for v in t]
    bbox = [[min(xs), min(ys), min(zs)], [max(xs), max(ys), max(zs)]]
    edge_ok = all(c == 2 for c in undirected.values())
    winding_ok = all(c == 1 for c in directed.values())
    euler = len(verts) - len(undirected) + len(tris)
    size = [bbox[1][i] - bbox[0][i] for i in range(3)]
    fits = (bbox[0][0] >= -1e-6 and bbox[0][1] >= -1e-6 and bbox[0][2] >= -1e-6
            and bbox[1][0] <= BED_X + 1e-6 and bbox[1][1] <= BED_Y + 1e-6 and bbox[1][2] <= BED_Z + 1e-6)
    vol_rel = abs(vol - expected_volume) / expected_volume if expected_volume else None
    result = {
        'facets': len(tris),
        'vertices': len(verts),
        'edges': len(undirected),
        'edge_manifold': edge_ok,
        'consistent_winding': winding_ok,
        'degenerate_facets': degenerate,
        'euler_characteristic': euler,
        'signed_volume_mm3': round(vol, 4),
        'expected_volume_mm3': round(expected_volume, 4) if expected_volume else None,
        'volume_relative_error': vol_rel,
        'bbox_min_mm': [round(x, 4) for x in bbox[0]],
        'bbox_max_mm': [round(x, 4) for x in bbox[1]],
        'bbox_size_mm': [round(x, 4) for x in size],
        'fits_ender3s1_220x220x270': fits,
    }
    result['watertight'] = edge_ok and winding_ok and degenerate == 0 and euler == 2 and vol > 0
    if expected_volume:
        result['watertight'] = result['watertight'] and vol_rel < 1e-4
    return result


# ---------------------------------------------------------------------------
# coupon catalogue
# ---------------------------------------------------------------------------

def rot_z(deg):
    c, s = math.cos(math.radians(deg)), math.sin(math.radians(deg))
    return [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]


def cols(x, y, z):
    """Matrix whose columns are the specimen axes x_s, y_s, z_s (material frame)."""
    return [[x[0], y[0], z[0]], [x[1], y[1], z[1]], [x[2], y[2], z[2]]]


E1, E2, E3 = (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)
NEG = lambda v: tuple(-c for c in v)

VERIFY = 'verify against purchased standard'


def catalogue(layer_h, first_h):
    def odd_layers(target_mm):
        n = max(1, round((target_mm - first_h) / layer_h) + 1)
        if n % 2 == 0:
            n += 1 if abs((first_h + n * layer_h) - target_mm) < abs((first_h + (n - 2) * layer_h) - target_mm) else -1
        return n, round(first_h + (n - 1) * layer_h, 6)

    n_flat, t_flat = odd_layers(4.2)
    n_beam, t_beam = odd_layers(12.6)
    T_IN = 4.2   # in-layer thickness for on-edge / Z / out-of-plane V-notch coupons
    W = 10.0

    tension_common = {
        'shape': 'straight-sided rectangular bar (no fillets, no dog-bone), ASTM D3039 / ISO 527-4 style adaptation',
        'grip_length_each_mm': 25.0, 'free_length_mm': 50.0,
        'gauge_site_specimen_mm': [50.0, W / 2.0],
        'standard_basis': 'method-informed adaptation of ASTM D3039 / ISO 527-4 straight-sided coupon; '
                          'dimensions are a project choice (load window ~70-370 N at E = 3.5 GPa), not standard-certified',
        'verify_against_purchased_standard': ['tab/grip practice', 'bending limit for alignment check', 'test speed'],
    }
    g = {}

    def add(gid, desc, poly, thick, m, extra, layer_stack=None):
        g[gid] = dict(description=desc, polygon=poly, thickness=thick, matrix=m,
                      layer_stack=layer_stack, **extra)

    flat_stack = {'layers': n_flat, 'layer_height_mm': layer_h, 'first_layer_height_mm': first_h,
                  'odd_layer_count_reason': 'alternating +/-45 stack is mid-plane symmetric only for an odd count (B = 0, no extension-bending/twist coupling)'}

    add('T1-FLAT', 'In-plane tension along material 1 (X), printed flat. Fit: E1, nu12.',
        rect(100.0, W), t_flat, cols(E1, E2, E3),
        dict(tension_common, length_mm=100.0, width_mm=W, thickness_mm=t_flat,
             print_orientation='XYZ (length // X, width // Y, thickness // Z)'), flat_stack)
    add('T2-FLAT', 'In-plane tension along material 2 (Y), printed flat. Fit: E2; check: nu21.',
        rect(100.0, W), t_flat, cols(E2, NEG(E1), E3),
        dict(tension_common, length_mm=100.0, width_mm=W, thickness_mm=t_flat,
             print_orientation='YXZ (length // Y, width // X, thickness // Z)'), flat_stack)
    add('T1-EDGE', 'Tension along 1, printed on edge (width // Z). Check: nu13 (reciprocity with nu31), E1 edge vs flat.',
        rect(100.0, W), T_IN, cols(E1, E3, NEG(E2)),
        dict(tension_common, length_mm=100.0, width_mm=W, thickness_mm=T_IN,
             print_orientation='XZY (length // X, width // Z, thickness // Y)'))
    add('T2-EDGE', 'Tension along 2, printed on edge (width // Z). Fit: nu23 (lateral strain along 3); check: E2 edge vs flat.',
        rect(100.0, W), T_IN, cols(E2, E3, E1),
        dict(tension_common, length_mm=100.0, width_mm=W, thickness_mm=T_IN,
             print_orientation='YZX (length // Y, width // Z, thickness // X)'))
    add('T3-Z-A', 'Tension along 3 (build Z), printed upright, broad face in the 1-3 plane. Fit: E3, nu31.',
        rect(100.0, W), T_IN, cols(E3, E1, E2),
        dict(tension_common, length_mm=100.0, width_mm=W, thickness_mm=T_IN,
             print_orientation='ZXY (length // Z, width // X, thickness // Y)',
             printability_note='thin direction is Y (bed-slinger motion axis): pilot printability check required; brim allowed only in the bottom grip zone'))
    add('T3-Z-B', 'Tension along 3, printed upright, broad face in the 2-3 plane. Check: nu32 (reciprocity with nu23), E3 A vs B.',
        rect(100.0, W), T_IN, cols(E3, E2, NEG(E1)),
        dict(tension_common, length_mm=100.0, width_mm=W, thickness_mm=T_IN,
             print_orientation='ZYX (length // Z, width // Y, thickness // X)'))

    oa_common = {
        'shape': 'straight-sided rectangular off-axis bar',
        'standard_basis': 'off-axis tension; 45-degree G12 relation as in ASTM D3518 principle (project derivation, see PLAN.md)',
        'verify_against_purchased_standard': ['ASTM D3518 procedure details if cited'],
    }
    for gid, ang, L, grip, role in [
            ('OA45P-12', 45.0, 150.0, 30.0, 'Fit (conditional primary): G12 = sigma/(2(eps_x - eps_y)); checks: shear coupling, E(+45).'),
            ('OA45N-12', -45.0, 150.0, 30.0, 'Fit (conditional primary): G12 as OA45P but at -45 deg (mirror-symmetry check E(+45) vs E(-45)).'),
            ('OA30-12', 30.0, 180.0, 30.0, 'Validation only (held out): E(30), nu(30), shear coupling predicted from the fitted card.'),
            ('OA60-12', 60.0, 180.0, 30.0, 'Validation only (held out): E(60), nu(60), shear coupling predicted from the fitted card.')]:
        m = rot_z(ang)
        add(gid, 'In-plane off-axis tension at %+g deg from material 1 toward 2, printed flat. %s' % (ang, role),
            rect(L, W), t_flat, cols((m[0][0], m[1][0], 0.0), (m[0][1], m[1][1], 0.0), E3),
            dict(oa_common, length_mm=L, width_mm=W, thickness_mm=t_flat, grip_length_each_mm=grip,
                 free_length_mm=L - 2 * grip, gauge_site_specimen_mm=[L / 2.0, W / 2.0], off_axis_angle_deg=ang,
                 print_orientation='XYZ rotated %+g deg about Z (confirm rotated-orientation notation in ISO 17295)' % ang),
            flat_stack)

    H13 = 75.0
    add('OA45-13', 'Off-axis tension at 45 deg in the 1-3 plane, printed leaning at 45 deg with horizontal end faces. Validation only (held out).',
        parallelogram_13(H13, W), T_IN, cols((S2, 0.0, S2), (-S2, 0.0, S2), NEG(E2)),
        {'shape': 'parallelogram strip; ends cut horizontally so the part stands on the bed',
         'height_mm': H13, 'centreline_length_mm': round(H13 * math.sqrt(2.0), 4), 'width_mm': W, 'thickness_mm': T_IN,
         'grip_length_each_mm': 25.0, 'gauge_site_specimen_mm': [H13 * math.sqrt(2.0) / 2.0 - W / 2.0, W / 2.0],
         'off_axis_angle_deg': 45.0,
         'print_orientation': 'XZ-plane strip leaning 45 deg (length 45 deg between X and Z, thickness // Y); confirm notation in ISO 17295',
         'printability_note': 'lower long edge is a 45-degree overhang and the part leans; pilot printability check; fallback = support under the lower edge (declared deviation)',
         'standard_basis': 'project validation coupon; no standard',
         'verify_against_purchased_standard': []})

    vn = {'length_mm': 76.0, 'width_mm': 20.0, 'notch_depth_mm': 3.8, 'notch_included_angle_deg': 90.0,
          'notch_root_radius_mm': 1.3}
    vn_verify = ['length_mm', 'width_mm', 'notch_depth_mm', 'notch_included_angle_deg', 'notch_root_radius_mm',
                 'thickness range', 'shear chord strain window', 'twist limit', 'gauge layout']
    poly_vn = vnotch_outline(vn['length_mm'], vn['width_mm'], vn['notch_depth_mm'], vn['notch_root_radius_mm'])
    for gid, m, desc, orient, thick in [
            ('VN-G12', cols(E1, E2, E3), 'V-notched beam (Iosipescu, ASTM D5379-style), face in the 1-2 plane, printed flat with in-plane notches. Fallback/primary G12 and V-notch method check against OA45.',
             'XYZ (length // X, notch axis // Y, thickness // Z)', t_flat),
            ('VN-G23', cols(E2, E3, E1), 'V-notched beam, face in the 2-3 plane (normal X), long axis // Y, notches top/bottom (// Z), printed upright 20 mm tall. Fit: G23.',
             'YZX (length // Y, notch axis // Z, thickness // X)', T_IN),
            ('VN-G31', cols(E1, E3, NEG(E2)), 'V-notched beam, face in the 3-1 plane (normal Y), long axis // X, notches top/bottom (// Z), printed upright 20 mm tall. Fit: G31.',
             'XZY (length // X, notch axis // Z, thickness // Y)', T_IN)]:
        add(gid, desc, poly_vn, thick, m,
            dict(vn, thickness_mm=thick, shape='double V-notched beam, notches printed to shape (no machining; declared deviation)',
                 section_between_notch_roots_nominal_mm=round(vn['width_mm'] - 2 * vn['notch_depth_mm'], 4),
                 gauge_site_specimen_mm=[38.0, 10.0], print_orientation=orient,
                 standard_basis='ASTM D5379/D5379M style; dimensions from secondary sources/memory',
                 verify_against_purchased_standard=vn_verify),
            flat_stack if gid == 'VN-G12' else None)

    add('VAL-BEAM', 'Held-out printed beam for 4-point bending validation (bending strain -> E1 and laminate; side-face shear strain -> G31). Not used in fitting.',
        rect(140.0, 20.0), t_beam, cols(E1, E2, E3),
        {'shape': 'rectangular beam', 'length_mm': 140.0, 'width_mm': 20.0, 'depth_mm': t_beam,
         'support_span_mm': 120.0, 'load_span_mm': 40.0, 'support_positions_specimen_mm': [10.0, 130.0],
         'load_positions_specimen_mm': [50.0, 90.0],
         'gauge_sites': {'bend_bottom': [70.0, 10.0, 0.0], 'bend_top': [70.0, 10.0, t_beam],
                         'shear_left_side_face': [30.0, 20.0, t_beam / 2.0], 'shear_right_side_face': [110.0, 20.0, t_beam / 2.0]},
         'print_orientation': 'XYZ (length // X, width // Y, depth // Z)',
         'standard_basis': 'project validation part; prediction by beam theory and by the gendesign FE pipeline',
         'verify_against_purchased_standard': []},
        {'layers': n_beam, 'layer_height_mm': layer_h, 'first_layer_height_mm': first_h,
         'odd_layer_count_reason': 'mid-plane symmetric alternating stack'})

    add('PACER-100', 'Plate accessory, NOT a specimen: sacrificial tower printed on Z plates to keep layer time inside the frozen band. Same recipe.',
        rect(15.0, 15.0), 100.0, cols(E1, E2, E3),
        {'shape': 'square tower', 'length_mm': 15.0, 'width_mm': 15.0, 'height_mm': 100.0,
         'print_orientation': 'upright', 'standard_basis': 'none', 'verify_against_purchased_standard': []})
    return g


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--layer-height', type=float, default=0.20)
    ap.add_argument('--first-layer-height', type=float, default=None)
    ap.add_argument('--out', type=Path, default=Path(__file__).resolve().parent)
    a = ap.parse_args()
    first = a.first_layer_height if a.first_layer_height is not None else a.layer_height
    if not (0.05 <= a.layer_height <= 0.4 and 0.05 <= first <= 0.5):
        ap.error('layer heights out of range')
    out = a.out
    (out / 'stl').mkdir(parents=True, exist_ok=True)
    script_sha = hashlib.sha256(Path(__file__).read_bytes()).hexdigest()
    cat = catalogue(a.layer_height, first)
    doc = {
        'schema_version': 1,
        'status': 'design_geometry_not_measurements',
        'profile': 'PLA on Creality Ender-3 S1 (plain S1), S2-10 coupon plan',
        'units': 'mm; STL Z-up; print frame == material frame (1 = X, 2 = Y, 3 = Z, right-handed)',
        'bed_mm': [BED_X, BED_Y, BED_Z],
        'placement': 'XY bounding box centred at (110, 110); lowest point at z = 0; oriented exactly as printed',
        'generator': 'coupons/generate_coupons.py', 'generator_sha256': script_sha,
        'layer_assumption': {'layer_height_mm': a.layer_height, 'first_layer_height_mm': first,
                             'note': 'regenerate after the recipe freezes layer heights; flat thicknesses keep an odd layer count'},
        'specimen_frame_convention': 'x_s = load/long axis, y_s = width (lateral gauge or V-notch axis), z_s = thickness; '
                                     'gauge face "front" = +z_s face, "back" = -z_s face; '
                                     'specimen_to_material columns = x_s, y_s, z_s in the material frame (same as calibration/starter README).',
        'zero_wall_modifier': 'each <ID>__zero-wall-modifier.stl is an axis-aligned box covering the whole part (+1 mm in X/Y/top) '
                              'in the same coordinates; assign it wall/perimeter count 0 and top/bottom shell count 0 so the whole coupon, '
                              'gauge region included, is +/-45 alternating 100% infill. Whole-part coverage avoids an internal wall line at a '
                              'region boundary. Confirm placement in the slicer preview and by the G-code audit.',
        'certified': False,
        'geometries': {},
    }
    failures = []
    for gid, spec in cat.items():
        tris_local = extrude(spec['polygon'], spec['thickness'])
        placed, off = place(tris_local, spec['matrix'])
        stl_path = out / 'stl' / ('%s.stl' % gid)
        sha = write_ascii_stl(stl_path, gid, placed)
        expected_vol = polygon_area(spec['polygon']) * spec['thickness']
        chk = check_stl(stl_path, expected_vol)
        bmin, bmax = chk['bbox_min_mm'], chk['bbox_max_mm']
        mod_lo = (max(0.0, bmin[0] - 1.0), max(0.0, bmin[1] - 1.0), 0.0)
        mod_hi = (min(BED_X, bmax[0] + 1.0), min(BED_Y, bmax[1] + 1.0), min(BED_Z, bmax[2] + 1.0))
        mod_path = out / 'stl' / ('%s__zero-wall-modifier.stl' % gid)
        mod_sha = write_ascii_stl(mod_path, gid + '_zero_wall_modifier', box_tris(mod_lo, mod_hi))
        mod_chk = check_stl(mod_path, (mod_hi[0] - mod_lo[0]) * (mod_hi[1] - mod_lo[1]) * (mod_hi[2] - mod_lo[2]))
        m = spec['matrix']
        rec = {k: v for k, v in spec.items() if k not in ('polygon', 'thickness', 'matrix', 'layer_stack')}
        rec['specimen_to_material'] = [[round(x, 16) + 0.0 for x in row] for row in m]
        rec['specimen_axes_in_print_frame'] = {
            'x_s': [round(m[r][0], 12) + 0.0 for r in range(3)], 'y_s': [round(m[r][1], 12) + 0.0 for r in range(3)],
            'z_s': [round(m[r][2], 12) + 0.0 for r in range(3)]}
        rec['front_face_normal_print_frame'] = rec['specimen_axes_in_print_frame']['z_s']
        site = rec.get('gauge_site_specimen_mm')
        if site:
            local = (site[0], site[1], spec['thickness'])
            p = matvec(m, local)
            rec['gauge_site_front_print_mm'] = [round(p[i] + off[i], 4) + 0.0 for i in range(3)]
        if spec['layer_stack']:
            rec['layer_stack'] = spec['layer_stack']
        rec['outline_vertices_uv_mm'] = len(spec['polygon'])
        rec['stl'] = {'path': 'stl/%s.stl' % gid, 'sha256': sha, 'check': chk}
        rec['zero_wall_modifier_stl'] = {'path': 'stl/%s__zero-wall-modifier.stl' % gid, 'sha256': mod_sha,
                                         'box_min_mm': list(mod_lo), 'box_max_mm': list(mod_hi),
                                         'check': {'watertight': mod_chk['watertight']}}
        doc['geometries'][gid] = rec
        if not (chk['watertight'] and chk['fits_ender3s1_220x220x270'] and mod_chk['watertight']):
            failures.append(gid)
        print('%-10s facets=%4d watertight=%s fits_bed=%s size=%s mm  vol=%.1f mm3' % (
            gid, chk['facets'], chk['watertight'], chk['fits_ender3s1_220x220x270'],
            'x'.join('%.2f' % s for s in chk['bbox_size_mm']), chk['signed_volume_mm3']))
    (out / 'geometry.json').write_text(json.dumps(doc, indent=2, sort_keys=False) + '\n', encoding='utf-8')
    if failures:
        print('FAILED checks: %s' % ', '.join(failures), file=sys.stderr)
        return 1
    print('All %d geometries watertight (edge-manifold, consistent winding, Euler 2) and inside 220x220x270 mm.' % len(cat))
    return 0


if __name__ == '__main__':
    sys.exit(main())
