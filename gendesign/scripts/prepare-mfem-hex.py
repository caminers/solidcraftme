#!/usr/bin/env python3
"""Convert a research Hex8 case to the independent benchmark's text input."""
import json,sys
if len(sys.argv)!=3:raise SystemExit('usage: prepare-mfem-hex.py CASE_JSON REFERENCE_INPUT')
c=json.load(open(sys.argv[1]));m=c['mesh']
def row(xs):return ' '.join(format(x,'.17g') if isinstance(x,float) else str(x) for x in xs)+'\n'
with open(sys.argv[2],'x') as f:
 f.write(f"{len(m['nodes_m'])} {len(m['cells'])} {len(c['constraints'])} {len(c['forces'])}\n")
 for x in m['nodes_m']:f.write(row(x))
 for x in m['cells']:f.write(row(x))
 for x in c['constraints']:f.write(row([x['node'],x['axis'],x['displacement_m']]))
 for x in c['forces']:f.write(row([x['node'],*x['force_n']]))
