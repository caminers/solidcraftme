#!/usr/bin/env python3
"""Record published group-specific Onyx process differences as unverified provenance."""
import csv,hashlib,json
from pathlib import Path
root=Path(__file__).resolve().parents[1];data=root/'data/measurements/onyx-reference';sha=lambda b:hashlib.sha256(b).hexdigest();source=(data/'source-manifest.json').read_bytes();manifest=json.loads(source);properties=(data/'Properties.csv').read_bytes();record=next(x for x in manifest['publisher_files'] if x['filename']=='Properties.csv')
if sha(properties)!=record['sha256']:raise ValueError('properties digest mismatch')
rows=list(csv.DictReader(properties.decode('utf-8-sig').splitlines(),delimiter=';'));labels=[r['Sample'] for r in rows]
expected={f'{g}_{i}' for g in ['0','45','90'] for i in range(1,6)}
if set(labels)!=expected or len(labels)!=15:raise ValueError('unexpected labels')
groups={'0':{'publisher_orientation':'0 degrees','publisher_build':'flat','reported_wall_layers':15,'reported_wall_pattern':'concentric','additional_recipe_details':'unverified'},
        '45':{'publisher_orientation':'plus/minus 45 degrees','publisher_build':'flat','reported_wall_layers':1,'reported_infill_pattern':'standard software orientation','additional_recipe_details':'unverified'},
        '90':{'publisher_orientation':'90 degrees','publisher_build':'vertical, rotated 90 degrees about x','reported_wall_layers':None,'additional_recipe_details':'unverified'}}
report={'schema_version':1,'status':'publisher_reported_unverified','dataset_doi':manifest['dataset_doi'],'article_doi':'10.1016/j.dib.2024.111149','article_url':'https://pmc.ncbi.nlm.nih.gov/articles/PMC11647152/','source_manifest_sha256':sha(source),'properties_sha256':sha(properties),'script_sha256':sha(Path(__file__).read_bytes()),'groups':groups,'specimens':[{'label':label,'group':label.split('_')[0]} for label in labels],
        'common_conditions_reported':{'test_temperature_c':20,'test_crosshead_speed_mm_per_min':5,'filament':'Onyx','printer':'Markforged Mark 2'},
        'confounding':'orientation groups have different reported wall settings and build placements; differences cannot be attributed to orientation alone',
        'limitations':['publisher-reported descriptions are not effective slicer profiles or authenticated acquisition records','90-degree specimen batch assignment and wall count not identified','reported material axes and local strain not verified','not an orthotropic material card, applicability decision or physical validation']}
path=data/'orientation-process-provenance.json'
if path.exists():raise ValueError('output already exists')
path.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({'specimens':len(labels),'groups':list(groups),'status':report['status']},indent=2))
