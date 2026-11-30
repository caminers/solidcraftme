#!/usr/bin/env python3
"""Compare service node distances with the retained independent polygon audit."""
import argparse,hashlib,json,math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks'
SERVICE=BASE/'bracket-support-footprint-service-strict-20261027.json';REFERENCE=BASE/'bracket-index-voxel-support-footprint-20261027.json';FIXTURE=BASE/'bracket-index-voxel-partial-overlap-20261027/support-input.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 s=json.loads(SERVICE.read_bytes());r=json.loads(REFERENCE.read_bytes());v=s['result']['footprint']
 if s['fixture_sha256']!=sha(FIXTURE) or r['input_sha256']!=sha(FIXTURE) or s['result']['analysis_admitted'] is not False or not s['node_policy_refused']:raise ValueError('IDENTITY_INVALID')
 actual={x['node']:x['distance_m'] for x in v['nodes']};reference={x['node']:x['distance_m'] for x in r['rows']}
 if len(actual)!=len(v['nodes']) or len(reference)!=len(r['rows']) or actual.keys()!=reference.keys() or len(actual)!=v['summary']['nodes_checked']:raise ValueError('NODE_IDENTITIES_INVALID')
 differences=[abs(actual[k]-reference[k]) for k in actual]
 if any(not math.isfinite(x) for x in differences) or max(differences,default=0)>1e-12:raise ValueError('DISTANCE_MISMATCH')
 worst=max(actual,key=actual.get)
 if actual[worst]!=v['summary']['max_distance_m'] or worst!=v['summary']['worst_node']:raise ValueError('SUMMARY_MISMATCH')
 report={'status':'passed','nodes':len(actual),'maximum_distance_difference_m':max(differences,default=0),'maximum_distance_m':actual[worst],'worst_node':worst,'threshold_m':1e-12,'service_sha256':sha(SERVICE),'reference_sha256':sha(REFERENCE),'fixture_sha256':sha(FIXTURE),'script_sha256':sha(Path(__file__)),'limitations':['reference uses floating Shapely geometry over the same source triangulation','threshold is a computational comparison, not support qualification','no independent CAD, physical calibration, socket or desktop evidence']}
 with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
