#!/usr/bin/env python3
"""Exploratory 2D comparison of native tessellation and mesh partition faces."""
import hashlib
import json
import platform
from pathlib import Path
import shapely
from shapely.geometry import Polygon
from shapely.ops import unary_union

root = Path(__file__).resolve().parents[1]
out = root / 'outputs/stage2-benchmarks'
reference_path = out / 'fieldcraft-native-middle-reference.json'
mesh_path = out / 'fieldcraft-native-middle-mesh-faces.json'
reference = json.loads(reference_path.read_text())
mesh = json.loads(mesh_path.read_text())
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()

def polygon(points):
    if any(abs(p[1] + 30) > 1e-7 for p in points): raise ValueError('not on partition plane')
    p = Polygon([(v[0],v[2]) for v in points])
    if not p.is_valid or p.is_empty or p.area <= 0: raise ValueError('invalid or degenerate face')
    return p

triangles = [polygon(t) for face in reference['faces'] for t in face['triangles']]
quads = [polygon(face['points_mm']) for face in mesh['faces']]
ref_union = unary_union(triangles)
mesh_union = unary_union(quads)
if not ref_union.is_valid or not mesh_union.is_valid: raise ValueError('invalid union')
missing = ref_union.difference(mesh_union)
components = list(missing.geoms) if hasattr(missing, 'geoms') else [missing]
largest = max(components, key=lambda part: part.area)
receipt = {'largest_reference_minus_mesh_component':{'area_mm2':largest.area,'bounds_xz_mm':list(largest.bounds)},
 'reference_sha256':sha(reference_path), 'mesh_face_sha256':sha(mesh_path),
 'model_sha256':mesh['model_sha256'], 'script_sha256':sha(Path(__file__)),
 'python':platform.python_version(),'shapely':shapely.__version__,'geos':shapely.geos_version_string,
 'reference_triangles':len(triangles),'mesh_quads':len(quads),'all_mesh_faces_two_sided':all(f['incident_count']==2 for f in mesh['faces']),
 'reference_area_mm2':ref_union.area,'mesh_area_mm2':mesh_union.area,
 'reference_triangle_overlap_area_mm2':sum(p.area for p in triangles)-ref_union.area,
 'mesh_quad_overlap_area_mm2':sum(p.area for p in quads)-mesh_union.area,
 'reference_minus_mesh_area_mm2':ref_union.difference(mesh_union).area,
 'mesh_minus_reference_area_mm2':mesh_union.difference(ref_union).area,
 'symmetric_difference_area_mm2':ref_union.symmetric_difference(mesh_union).area,
 'boundary_hausdorff_distance_mm':ref_union.boundary.hausdorff_distance(mesh_union.boundary),
 'qualification':'research_only_unqualified',
 'limitations':['native tessellation uses the same host kernel and has no independent error bound','2D polygon comparison does not establish full 3D exterior fidelity, face tags or element validity','no acceptance tolerance declared for this exploratory trial']}
(out / 'fieldcraft-native-middle-coverage.json').write_text(json.dumps(receipt,indent=2)+'\n')
print(json.dumps(receipt,indent=2))
