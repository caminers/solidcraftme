#!/usr/bin/env python3
"""Verify the descriptive screen refuses changes to either retained source path."""
import hashlib, importlib.util, json, shutil, tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];SCRIPT=ROOT/'scripts/audit-onyx-force-extension.py';OUT=ROOT/'outputs/stage2-benchmarks/onyx-force-extension-refusal-20261027.json'
def sha(b):return hashlib.sha256(b).hexdigest()
if OUT.exists():raise ValueError('DESTINATION_EXISTS')
spec=importlib.util.spec_from_file_location('onyx_screen',SCRIPT);screen=importlib.util.module_from_spec(spec);spec.loader.exec_module(screen)
with tempfile.TemporaryDirectory(prefix='gendesign-onyx-check-') as td:
 root=Path(td);source=root/'source';derived=root/'derived';shutil.copytree(screen.SOURCE,source);shutil.copytree(screen.DERIVED,derived)
 screen.SOURCE=source;screen.DERIVED=derived;screen.OUT=root/'result.json'
 changed=derived/'0_1.csv';saved=changed.read_bytes();changed.write_bytes(saved+b'\n')
 try:screen.main()
 except ValueError as e:
  if str(e)!='INPUT_HASH_MISMATCH':raise
 else:raise ValueError('CHANGED_DERIVATIVE_ACCEPTED')
 if screen.OUT.exists():raise ValueError('OUTPUT_ON_FAILURE')
 changed.write_bytes(saved);changed=source/'0_1.xlsx';saved=changed.read_bytes();changed.write_bytes(saved+b'\n')
 try:screen.main()
 except ValueError as e:
  if str(e)!='INPUT_HASH_MISMATCH':raise
 else:raise ValueError('CHANGED_SOURCE_ACCEPTED')
 if screen.OUT.exists():raise ValueError('OUTPUT_ON_FAILURE')
report={'status':'passed','changed_converted_series_refused':True,'changed_original_workbook_refused':True,'no_output_on_failure':True,'screen_sha256':sha(SCRIPT.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['file integrity test only; does not authenticate publisher or validate physical interpretation']}
OUT.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
