#!/usr/bin/env python3
"""Convert a research case to a simple independent MFEM fixture input."""
import json,sys
from pathlib import Path
c=json.loads(Path(sys.argv[1]).read_text())['case'];m=c['mesh'];constraints=c['constraints'];forces=c['forces']
with Path(sys.argv[2]).open('w') as f:
 f.write(f"{len(m['nodes_m'])} {len(m['cells'])} {len(constraints)} {len(forces)}\n")
 for p in m['nodes_m']:f.write(' '.join(map(str,p))+'\n')
 for t in m['cells']:f.write(' '.join(map(str,t))+'\n')
 for x in constraints:f.write(f"{x['node']} {x['axis']} {x['displacement_m']}\n")
 for x in forces:f.write(f"{x['node']} "+' '.join(map(str,x['force_n']))+'\n')
