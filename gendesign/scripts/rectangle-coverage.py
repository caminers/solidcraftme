"""Fixture-specific independent axis-aligned rectangle tiling check, millimetres."""
import math


def inspect_rectangles(quads, bounds, tolerance=1e-7):
    """Check quadrilateral corner sets and the induced rectangular tiling.

    quads are lists of four 2D points; bounds are (umin, umax, vmin, vmax).
    Coordinates are quantized within the specified resolution; this is not a
    general polygon intersection or CAD surface coverage algorithm.
    """
    if not math.isfinite(tolerance) or tolerance <= 0:
        raise ValueError('invalid tolerance')
    if len(bounds) != 4 or not all(math.isfinite(v) for v in bounds):
        raise ValueError('invalid bounds')
    quantize = lambda x: round(x / tolerance)
    lo_u, hi_u, lo_v, hi_v = map(quantize, bounds)
    if lo_u >= hi_u or lo_v >= hi_v:
        raise ValueError('invalid rectangle')
    tiles, nonrectangular = [], 0
    for quad in quads:
        if len(quad) != 4 or any(len(p) != 2 or not all(math.isfinite(x) for x in p) for p in quad):
            raise ValueError('invalid quad')
        pts = {(quantize(u), quantize(v)) for u, v in quad}
        us, vs = sorted({p[0] for p in pts}), sorted({p[1] for p in pts})
        if len(pts) != 4 or len(us) != 2 or len(vs) != 2 or pts != {(u, v) for u in us for v in vs}:
            nonrectangular += 1
            continue
        tiles.append((us[0], us[1], vs[0], vs[1]))
    us = sorted({lo_u, hi_u, *(v for t in tiles for v in t[:2])})
    vs = sorted({lo_v, hi_v, *(v for t in tiles for v in t[2:])})
    if len(us) * len(vs) * max(len(tiles), 1) > 10_000_000:
        raise ValueError('coverage complexity limit')
    gaps = overlaps = outside = 0
    gap_area = overlap_area = outside_area = 0
    for u0,u1 in zip(us,us[1:]):
        for v0,v1 in zip(vs,vs[1:]):
            um, vm = (u0+u1)/2, (v0+v1)/2
            n = sum(a < um < b and c < vm < d for a,b,c,d in tiles)
            inside = lo_u < um < hi_u and lo_v < vm < hi_v
            area = (u1-u0)*(v1-v0)*tolerance*tolerance
            if inside and n == 0: gaps += 1; gap_area += area
            if inside and n > 1: overlaps += 1; overlap_area += area
            if not inside and n: outside += 1; outside_area += area
    return {'bounds_mm':list(bounds),'quantization_mm':tolerance,'face_count':len(quads),
            'rectangular_faces':len(tiles),'nonrectangular_faces':nonrectangular,
            'gap_tiles':gaps,'overlap_tiles':overlaps,'outside_tiles':outside,
            'gap_area_mm2':gap_area,'overlap_area_mm2':overlap_area,'outside_area_mm2':outside_area,
            'complete_no_overlap':bool(tiles) and not (nonrectangular or gaps or overlaps or outside)}
