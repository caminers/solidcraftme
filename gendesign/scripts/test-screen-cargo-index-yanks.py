#!/usr/bin/env python3
"""Check cache-screen handling of yanks, absence and checksum mismatches."""
import importlib.util,json,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];spec=importlib.util.spec_from_file_location('screen',ROOT/'scripts/screen-cargo-index-yanks.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
with tempfile.TemporaryDirectory() as d:
 cache=Path(d);path=cache/m.index_path('sample');path.parent.mkdir(parents=True)
 def put(yanked,checksum='a'*64):
  record={'name':'sample','vers':'1.0.0','cksum':checksum,'yanked':yanked};path.write_bytes(b'\x03\x02\x00\x00\x00etag: test\x001.0.0\x00'+json.dumps(record).encode()+b'\x00')
 put(False);assert m.lookup(cache,'sample','1.0.0','a'*64)['status']=='not_yanked'
 put(True);assert m.lookup(cache,'sample','1.0.0','a'*64)['status']=='yanked'
 assert m.lookup(cache,'sample','1.0.0','b'*64)['status']=='unknown'
 assert m.lookup(cache,'sample','2.0.0','a'*64)['status']=='unknown'
 assert m.lookup(cache,'missing','1.0.0','a'*64)['status']=='unknown'
 path.write_bytes(b'bad');assert m.lookup(cache,'sample','1.0.0','a'*64)['status']=='unknown'
 print('Yank cache screen checks passed.')
