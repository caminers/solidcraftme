#!/usr/bin/env python3
"""Pair normalized tensile channels on force timestamps with bounded interpolation."""
import argparse,csv,hashlib,importlib.util,io,json
from decimal import Decimal,DecimalException,localcontext
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'scripts/pair-timed-tensile-series.py'
spec=importlib.util.spec_from_file_location('exact_tensile_pair',BASE);module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module)
def sha(b):return hashlib.sha256(b).hexdigest()
def interpolate(times,values,max_gap):
    result=[];index=0;interpolated=0;largest=Decimal(0)
    for t,_ in times:
        while index+1<len(values) and values[index+1][0]<t:index+=1
        if values[index][0]==t:result.append(values[index][1]);continue
        if index+1<len(values) and values[index+1][0]==t:result.append(values[index+1][1]);continue
        if t<values[index][0] or index+1>=len(values):raise ValueError('EXTRAPOLATION_REQUIRED')
        t0,v0=values[index];t1,v1=values[index+1];gap=t1-t0
        if gap>max_gap:raise ValueError('INTERPOLATION_GAP_EXCEEDED')
        value=v0+(v1-v0)*(t-t0)/gap
        if not value.is_finite():raise ValueError('INTERPOLATION_NONFINITE')
        result.append(value);interpolated+=1;largest=max(largest,gap)
    return result,{'interpolated_count':interpolated,'maximum_used_gap_s':str(largest)}
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--force',type=Path,required=True);p.add_argument('--axial-strain',type=Path,required=True);p.add_argument('--lateral-strain',type=Path);p.add_argument('--same-clock-evidence',required=True);p.add_argument('--maximum-gap-s',required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    if a.output.exists():raise ValueError('DESTINATION_EXISTS')
    claim=a.same_clock_evidence
    if not claim.strip() or len(claim.encode())>1024 or any(ord(c)<32 for c in claim):raise ValueError('CLOCK_EVIDENCE_REQUIRED')
    limit=Decimal(a.maximum_gap_s)
    if not limit.is_finite() or limit<=0:raise ValueError('MAXIMUM_GAP_INVALID')
    channels=[('force.csv',a.force,'force_n'),('axial-strain.csv',a.axial_strain,'axial_strain')]
    if a.lateral_strain is not None:channels.append(('lateral-strain.csv',a.lateral_strain,'lateral_strain'))
    data={name:module.read(path) for name,path,_ in channels};parsed={column:module.parse(data[name],column) for name,_,column in channels};force=parsed['force_n']
    with localcontext() as context:
        context.prec=50
        sampled={};stats={}
        for _,_,column in channels[1:]:sampled[column],stats[column]=interpolate(force,parsed[column],limit)
        output=io.StringIO(newline='');writer=csv.writer(output,lineterminator='\n');writer.writerow(['time_s']+[column for _,_,column in channels])
        for i,(t,f) in enumerate(force):writer.writerow([str(t),str(f)]+[str(sampled[column][i]) for _,_,column in channels[1:]])
    paired=output.getvalue().encode()
    if len(paired)>module.MAX_BYTES:raise ValueError('PAIRED_SIZE_INVALID')
    manifest={'schema_version':1,'status':'paired_unverified','pairing':'linear_decimal_on_force_timestamps_v1','row_count':len(force),'channels':{column:{'file':name,'sha256':sha(data[name]),'source_rows':len(parsed[column])} for name,_,column in channels},'paired_sha256':sha(paired),'same_clock_evidence_claim':claim,'maximum_gap_s':str(limit),'interpolation_precision_decimal_digits':50,'interpolation_stats':stats,'script_sha256':sha(Path(__file__).read_bytes()),'parser_sha256':sha(BASE.read_bytes()),'limitations':['common clock and specimen association are caller claims','linear interpolation can introduce bias and correlation; maximum gap is caller supplied','no extrapolation or dropped force samples; unused strain samples remain in source files','input units, conversion and local strain interpretation are unverified','not a calibrated material or physical validation']}
    a.output.mkdir()
    for name,blob in [*data.items(),('paired.csv',paired),('manifest.json',(json.dumps(manifest,indent=2,allow_nan=False)+'\n').encode())]:
        with (a.output/name).open('xb') as f:f.write(blob)
    print(json.dumps({'status':manifest['status'],'row_count':len(force),'paired_sha256':manifest['paired_sha256']}))
if __name__=='__main__':
    try:main()
    except (OSError,ValueError,DecimalException,UnicodeError,csv.Error) as e:raise SystemExit(f'Interpolation refused: {e}')
