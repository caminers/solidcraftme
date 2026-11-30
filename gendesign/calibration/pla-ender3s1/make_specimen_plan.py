#!/usr/bin/env python3
"""Write specimen-plan.csv for the PLA / Ender-3 S1 S2-10 plan from coupons/geometry.json.

Standard library only. Deterministic for a given --seed. The specimen_to_material
matrices and direction vectors are copied from geometry.json, so the plan and the
STL orientations cannot disagree. Plate slots are a seeded random permutation per
(batch, plate); they are placeholders until the plate layout is frozen in the
slicer. Re-run with a NEW seed at layout freeze and record that seed in the batch
manifest (PLAN.md section 13). Nothing in the output is a measurement.

Usage: python3 make_specimen_plan.py [--seed 20261029] [--output specimen-plan.csv]
"""
import argparse
import csv
import json
import random
from pathlib import Path

HERE = Path(__file__).resolve().parent

STARTER_COLUMNS = ['specimen_id', 'test_mode', 'material_axis_or_plane', 'replicate', 'independent_print_batch',
                   'build_orientation', 'raster_orientation', 'specimen_geometry', 'status', 'notes']
ADDED_COLUMNS = ['purpose', 'batch', 'plate', 'plate_position', 'coupon_geometry_id', 'print_orientation',
                 'load_axis', 'lateral_axis', 'gauge_layout', 'gauge_face', 'fit_constants', 'check_quantities',
                 'specimen_to_material_11', 'specimen_to_material_12', 'specimen_to_material_13',
                 'specimen_to_material_21', 'specimen_to_material_22', 'specimen_to_material_23',
                 'specimen_to_material_31', 'specimen_to_material_32', 'specimen_to_material_33',
                 'axial_direction_specimen', 'lateral_direction_specimen',
                 'shear_direction_specimen', 'shear_normal_specimen']

# Per-geometry test definition.
MODE = {
    'T1-FLAT': dict(test_mode='tension', axis='1', load='1', lateral='2', fit='E1;nu12', check='bending (pilot back gauge); E1 flat vs edge',
                    gauge='tee'),
    'T2-FLAT': dict(test_mode='tension', axis='2', load='2', lateral='1', fit='E2', check='nu21 (reciprocity with nu12); E1 vs E2 symmetry (paired by plate)',
                    gauge='tee'),
    'T1-EDGE': dict(test_mode='tension', axis='1', load='1', lateral='3', fit='', check='nu13 (reciprocity with nu31); E1 edge vs flat; nu13 vs nu23',
                    gauge='tee'),
    'T2-EDGE': dict(test_mode='tension', axis='2', load='2', lateral='3', fit='nu23', check='E2 edge vs flat',
                    gauge='tee'),
    'T3-Z-A': dict(test_mode='tension', axis='3', load='3', lateral='1', fit='E3;nu31', check='E3 A vs B',
                   gauge='tee'),
    'T3-Z-B': dict(test_mode='tension', axis='3', load='3', lateral='2', fit='', check='nu32 (reciprocity with nu23); nu31 vs nu32; E3 A vs B',
                   gauge='tee'),
    'OA45P-12': dict(test_mode='offaxis_tension', axis='12', load='+45deg from 1 toward 2 (x_s)', lateral='+135deg from 1 (y_s)',
                     fit='G12 (conditional on tetragonal check)', check='shear coupling gamma_xy ~ 0; E(+45) vs E(-45)', gauge='rect'),
    'OA45N-12': dict(test_mode='offaxis_tension', axis='12', load='-45deg from 1 toward 2 (x_s)', lateral='+45deg from 1 (y_s)',
                     fit='G12 (conditional on tetragonal check)', check='shear coupling gamma_xy ~ 0; E(+45) vs E(-45)', gauge='rect'),
    'VN-G12': dict(test_mode='shear_vnotch', axis='12', load='tau12 (shear force // 2 on section normal 1)', lateral='n/a',
                   fit='G12 (fallback primary if tetragonal check fails)', check='V-notch method bias vs OA45 G12; twist (front/back)', gauge='shear'),
    'VN-G23': dict(test_mode='shear_vnotch', axis='23', load='tau23 (shear force // 3 on section normal 2)', lateral='n/a',
                   fit='G23', check='twist (front/back); G23 vs G31', gauge='shear'),
    'VN-G31': dict(test_mode='shear_vnotch', axis='31', load='tau31 (shear force // 3 on section normal 1)', lateral='n/a',
                   fit='G31', check='twist (front/back); G23 vs G31', gauge='shear'),
    'OA30-12': dict(test_mode='offaxis_tension', axis='12@+30deg', load='+30deg from 1 toward 2 (x_s)', lateral='y_s',
                    fit='', check='HELD OUT: E(30), nu(30), gamma_xy/eps_x predicted vs measured', gauge='rect'),
    'OA60-12': dict(test_mode='offaxis_tension', axis='12@+60deg', load='+60deg from 1 toward 2 (x_s)', lateral='y_s',
                    fit='', check='HELD OUT: E(60), nu(60), gamma_xy/eps_x predicted vs measured', gauge='rect'),
    'OA45-13': dict(test_mode='offaxis_tension', axis='13@+45deg', load='+45deg from 1 toward 3 (x_s)', lateral='y_s (in 1-3 plane)',
                    fit='', check='HELD OUT: E(45 in 1-3) predicted vs measured', gauge='tee'),
    'VAL-BEAM': dict(test_mode='bending_4pt', axis='1 (bending) / 31 (shear zone)', load='4-point bending, force // 3', lateral='n/a',
                     fit='', check='HELD OUT: midspan bending strains and shear-zone engineering shear strain predicted (beam theory and gendesign FE) vs measured',
                     gauge='beam'),
}

PLATE = {  # print job grouping by part height (layer-time control)
    'T1-FLAT': 'F', 'T2-FLAT': 'F', 'OA45P-12': 'F', 'OA45N-12': 'F', 'OA30-12': 'F', 'OA60-12': 'F', 'VN-G12': 'F',
    'T1-EDGE': 'E', 'T2-EDGE': 'E', 'VN-G23': 'E', 'VN-G31': 'E', 'VAL-BEAM': 'E',
    'T3-Z-A': 'Z', 'T3-Z-B': 'Z', 'OA45-13': 'Z',
}


def vec(v):
    return ' '.join(repr(float(x) + 0.0) for x in v)


def face_text(normal, back=False):
    n = [round(x) if abs(abs(x) - 1) < 1e-9 or abs(x) < 1e-9 else x for x in normal]
    if back:
        n = [-x for x in n]
    if n == [0, 0, 1]:
        return 'top printed surface (+Z, last layer)'
    if n == [0, 0, -1]:
        return 'bed surface (-Z, first layer)'
    names = {(1, 0, 0): '+X', (-1, 0, 0): '-X', (0, 1, 0): '+Y', (0, -1, 0): '-Y'}
    return 'vertical zero-wall side face, outward normal %s' % names.get(tuple(n), str(n))


def gauge_layout(kind, back_gauge):
    back = '; back: single axial grid (bending check)' if back_gauge else ''
    if kind == 'tee':
        return 'front: planar 0/90 tee rosette (or two single grids), 3 mm grids, axial // x_s, lateral // y_s' + back
    if kind == 'rect':
        return 'front: planar 0/45/90 rectangular rosette, 3 mm grids, 0 deg // x_s' + back
    if kind == 'shear':
        return 'front AND back: planar +/-45 deg shear pair centred between notch roots (twist check)'
    if kind == 'beam':
        return 'bottom and top: axial grid at midspan; +y_s side face: +/-45 pair at both shear-zone centres (u = 30, 110 mm, mid-depth)'
    raise ValueError(kind)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--seed', type=int, default=20261029)
    ap.add_argument('--geometry', type=Path, default=HERE / 'coupons' / 'geometry.json')
    ap.add_argument('--output', type=Path, default=HERE / 'specimen-plan.csv')
    a = ap.parse_args()
    geo = json.loads(a.geometry.read_text(encoding='utf-8'))['geometries']
    rows = []

    def rot(counts, k):
        k %= 3
        return counts[k:] + counts[:k]

    plan = []  # (purpose, geometry, batch, count, status, note)
    pilot = ['P1', 'P2', 'P3']
    prod = ['F4', 'F5', 'F6']
    # Paired modes share the same per-batch counts so within-plate comparisons are balanced.
    pilot_groups = [(['T1-FLAT', 'T2-FLAT'], 0), (['T1-EDGE', 'T2-EDGE'], 1), (['T3-Z-A', 'T3-Z-B'], 2),
                    (['VN-G23', 'VN-G31'], 0), (['VN-G12'], 1)]
    for gids, k in pilot_groups:
        for gid in gids:
            for b, n in zip(pilot, rot([2, 2, 1], k)):
                plan.append(('pilot', gid, b, n, 'planned',
                             'internal pilot: counts toward fit only if protocol, recipe and G-code generation are unchanged after the pilot (PLAN 11)'))
    for gid in ('OA45P-12', 'OA45N-12'):
        for b in pilot:
            plan.append(('pilot', gid, b, 1, 'planned', 'OA45 +/- pair per plate; G12 route decided by the tetragonal check (PLAN 6.5)'))
    for b in pilot:
        plan.append(('anchor', 'T1-FLAT', b, 1, 'planned_anchor_minimum', 'accredited-lab anchor: owner gauges + lab axial and transverse extensometer, simultaneous (LAB-ANCHOR-REQUEST.md)'))
        plan.append(('anchor', 'T3-Z-A', b, 1, 'planned_anchor_minimum', 'accredited-lab anchor on vertical zero-wall face (gauge across and along layer lines)'))
        plan.append(('anchor', 'OA45P-12', b, 1, 'planned_anchor_recommended', 'accredited-lab anchor: traceable G12 and gauge bias along/across top-layer ridges'))
    for b in pilot[:2]:
        plan.append(('anchor', 'VN-G31', b, 1, 'planned_anchor_optional', 'optional lab anchor: owner +/-45 gauges on front, lab DIC on back face'))
    for gids, k in [(['T1-FLAT', 'T2-FLAT'], 0), (['T2-EDGE'], 1), (['T3-Z-A'], 2), (['VN-G23', 'VN-G31'], 0)]:
        for gid in gids:
            for b, n in zip(prod, rot([2, 2, 1], k)):
                plan.append(('fit', gid, b, n, 'conditional_on_pilot_sizing',
                             'production placeholder assuming n_total = 10; final n from pilot CoV (PLAN 11)'))
    for gid in ('OA45P-12', 'OA45N-12'):
        for b in prod:
            plan.append(('fit', gid, b, 1, 'conditional_on_pilot_sizing_and_tetragonal_check', 'production placeholder if OA45 is the primary G12 route'))
    for b, n in zip(prod, [2, 2, 1]):
        plan.append(('fit', 'VN-G12', b, n, 'conditional_on_tetragonal_check_failure', 'only if VN-G12 becomes the primary G12 route'))
    for b in prod:
        for gid in ('OA30-12', 'OA60-12', 'OA45-13', 'VAL-BEAM'):
            plan.append(('validation', gid, b, 1, 'planned_held_out',
                         'held out: never used in fitting or threshold selection; raw files hashed at capture and analysed only after predictions are committed (PLAN 9)'))

    replicate = {}
    seq = {}
    for purpose, gid, b, n, status, note in plan:
        for _ in range(n):
            key = (purpose, gid)
            replicate[key] = replicate.get(key, 0) + 1
            sk = (gid, b, purpose)
            seq[sk] = seq.get(sk, 0) + 1
            prefix = 'ANC-' if purpose == 'anchor' else ''
            sid = '%s%s-%s-%02d' % (prefix, gid, b, seq[sk])
            g = geo[gid]
            md = MODE[gid]
            m = g['specimen_to_material']
            back_gauge = purpose in ('pilot', 'anchor', 'validation') and md['gauge'] in ('tee', 'rect')
            front_normal = g['front_face_normal_print_frame']
            if md['gauge'] == 'beam':
                gface = 'bottom = bed surface (-Z); top = top printed surface (+Z); side = vertical zero-wall face, outward normal +Y'
            else:
                gface = 'front = %s; back = %s' % (face_text(front_normal), face_text(front_normal, back=True))
            axial = lateral = shear_dir = shear_n = ''
            if md['test_mode'] in ('tension', 'offaxis_tension'):
                axial, lateral = vec([1, 0, 0]), vec([0, 1, 0])
            if gid.startswith('VN-'):
                shear_dir, shear_n = vec([0, 1, 0]), vec([1, 0, 0])
            if gid in ('OA45P-12', 'OA45N-12'):
                # G12 routed through the shear pipeline: material axes 1 and 2 expressed in specimen coordinates
                shear_dir = vec([m[0][0], m[0][1], m[0][2]])
                shear_n = vec([m[1][0], m[1][1], m[1][2]])
            if g.get('off_axis_angle_deg') is not None and gid != 'OA45-13':
                raster = 'layers normal to 3; lines at +45/-45 deg from 1 alternating per layer = %+g/%+g deg from x_s' % (
                    45 - g['off_axis_angle_deg'], -45 - g['off_axis_angle_deg'])
            elif gid in ('T1-FLAT', 'T2-FLAT', 'VN-G12', 'VAL-BEAM'):
                raster = 'layers normal to 3 (parallel to front face); lines +45/-45 deg from 1 alternating per layer'
            else:
                raster = 'layers normal to 3 (perpendicular to front face); lines +45/-45 deg from 1 alternating per layer'
            dims = []
            for k in ('length_mm', 'height_mm', 'width_mm', 'thickness_mm', 'depth_mm'):
                if k in g:
                    dims.append('%s=%s' % (k.replace('_mm', ''), g[k]))
            row = {
                'specimen_id': sid, 'test_mode': md['test_mode'], 'material_axis_or_plane': md['axis'],
                'replicate': replicate[key], 'independent_print_batch': b,
                'build_orientation': g['print_orientation'], 'raster_orientation': raster,
                'specimen_geometry': '%s (%s mm); coupons/stl/%s.stl; not standard-certified' % (gid, ', '.join(dims), gid),
                'status': status, 'notes': note,
                'purpose': purpose, 'batch': b, 'plate': '%s-%s' % (b, PLATE[gid]), 'plate_position': '',
                'coupon_geometry_id': gid, 'print_orientation': g['print_orientation'],
                'load_axis': md['load'], 'lateral_axis': md['lateral'],
                'gauge_layout': gauge_layout(md['gauge'], back_gauge), 'gauge_face': gface,
                'fit_constants': md['fit'] if purpose in ('pilot', 'fit') else '',
                'check_quantities': md['check'] if purpose != 'anchor' else 'gauge/extensometer strain ratio k on this face and direction; owner-rig vs lab modulus on the same coupon',
                'axial_direction_specimen': axial, 'lateral_direction_specimen': lateral,
                'shear_direction_specimen': shear_dir, 'shear_normal_specimen': shear_n,
            }
            for i in range(3):
                for j in range(3):
                    row['specimen_to_material_%d%d' % (i + 1, j + 1)] = repr(float(m[i][j]) + 0.0)
            rows.append(row)

    rng = random.Random(a.seed)
    plates = {}
    for r in rows:
        plates.setdefault(r['plate'], []).append(r)
    for plate in sorted(plates):
        members = plates[plate]
        slots = list(range(1, len(members) + 1))
        rng.shuffle(slots)
        for r, s in zip(members, slots):
            r['plate_position'] = '%s/S%02d (seed %d placeholder slot; xy assigned at layout freeze)' % (plate, s, a.seed)

    with a.output.open('w', newline='', encoding='utf-8') as f:
        w = csv.DictWriter(f, fieldnames=STARTER_COLUMNS + ADDED_COLUMNS, lineterminator='\n')
        w.writeheader()
        w.writerows(rows)
    counts = {}
    for r in rows:
        counts[r['purpose']] = counts.get(r['purpose'], 0) + 1
    print('wrote %d rows to %s: %s' % (len(rows), a.output, counts))


if __name__ == '__main__':
    main()
