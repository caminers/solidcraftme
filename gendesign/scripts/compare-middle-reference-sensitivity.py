#!/usr/bin/env python3
"""Compare native partition tessellation settings and unchanged mesh in 2D."""
import hashlib
import json
import platform
from pathlib import Path
import shapely
from shapely.geometry import Polygon
from shapely.ops import unary_union

root = Path(__file__).resolve().parents[1]
out = root / 'outputs/stage2-benchmarks'
paths = {'coarse':out/'fieldcraft-native-middle-reference.json',
         'fine':out/'fieldcraft-native-middle-reference-fine.json',
         'mesh':out/'fieldcraft-native-middle-mesh-faces.json'}
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()

def polygon(points):
    if any(abs(v[1]+30)>1e-7 for v in points): raise ValueError('point outside plane')
    p=Polygon([(v[0],v[2]) for v in points])
    if not p.is_valid or p.area <= 0: raise ValueError('invalid polygon')
    return p

def load(name):
    data=json.loads(paths[name].read_text())
    shapes=([polygon(t) for face in data['faces'] for t in face['triangles']]
            if name!='mesh' else [polygon(f['points_mm']) for f in data['faces']])
    merged=unary_union(shapes)
    if not merged.is_valid: raise ValueError('invalid union')
    return shapes,merged

data={name:load(name) for name in paths}
def compare(left,right):
    a,b=data[left][1],data[right][1]
    return {'symmetric_difference_area_mm2':a.symmetric_difference(b).area,
            'boundary_discrete_hausdorff_mm':a.boundary.hausdorff_distance(b.boundary)}
receipt={'input_sha256':{n:sha(p) for n,p in paths.items()},'script_sha256':sha(Path(__file__)),
         'python':platform.python_version(),'shapely':shapely.__version__,'geos':shapely.geos_version_string,
         'union_area_mm2':{n:v[1].area for n,v in data.items()},'polygon_counts':{n:len(v[0]) for n,v in data.items()},
         'coarse_vs_fine':compare('coarse','fine'),'fine_vs_mesh':compare('fine','mesh'),
         'coarse_vs_mesh':compare('coarse','mesh'),'qualification':'research_only_unqualified',
         'limitations':['same host geometry and tessellator for both references','discrete polygon boundary Hausdorff is not a certified continuous CAD distance','no declared engineering acceptance tolerance']}
(out/'fieldcraft-native-middle-reference-sensitivity.json').write_text(json.dumps(receipt,indent=2)+'\n')
print(json.dumps(receipt,indent=2))
